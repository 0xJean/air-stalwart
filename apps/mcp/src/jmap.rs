// SPDX-License-Identifier: AGPL-3.0-only
//! Only the JMAP methods used by the mailbox tools. Request targets never come from tool input.
use crate::{Result, credentials, policy::Policy};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};
use zeroize::Zeroizing;

const CORE: &str = "urn:ietf:params:jmap:core";
const MANAGEMENT: &str = "urn:stalwart:jmap";
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

// Stalwart 1.4 may omit unset optional properties in JMAP projections.
// Require a positive enabled flag and reject any non-null directory or tenant.
fn enabled_internal_domain(row: &Value) -> bool {
    row["enable"] == true && row["directoryId"].is_null() && row["memberTenantId"].is_null()
}

pub struct Jmap {
    client: Client,
    api: String,
    pub owner: String,
    pub max_get: usize,
    pub max_set: usize,
    max_bytes: usize,
}

pub fn string<'a>(data: &'a Value, key: &str) -> Result<&'a str> {
    data.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("invalid_jmap_response")
}

async fn read(mut response: reqwest::Response) -> Result<Value> {
    match response.status() {
        StatusCode::OK => (),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err("authorization_denied"),
        StatusCode::TOO_MANY_REQUESTS => return Err("rate_limited"),
        _ => return Err("unexpected_http_status"),
    }
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = response.chunk().await.map_err(|_| "incomplete_response")? {
        if chunk.len() > RESPONSE_LIMIT - bytes.len() {
            return Err("response_too_large");
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "invalid_jmap_json")
}

impl Jmap {
    pub async fn connect(p: &Policy) -> Result<Self> {
        let ca = credentials::certificate(p)?;
        let key = credentials::load(p, ca.as_deref())?;
        let key = credentials::validate(&key)?;
        let bearer = Zeroizing::new(format!("Bearer {key}"));
        let mut auth =
            header::HeaderValue::from_str(&bearer).map_err(|_| "invalid_api_key_file")?;
        auth.set_sensitive(true);
        let mut headers = header::HeaderMap::new();
        headers.insert(header::AUTHORIZATION, auth);
        let mut builder = Client::builder()
            .https_only(true)
            .no_proxy()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120));
        if let Some(ca) = ca {
            let cert = reqwest::Certificate::from_pem(&ca).map_err(|_| "invalid_ca")?;
            builder = builder.add_root_certificate(cert);
        }
        let client = builder.build().map_err(|_| "client_configuration")?;
        let resp = client
            .get(format!("{}/jmap/session", p.origin))
            .send()
            .await
            .map_err(|_| "session_unreachable")?;
        let session = read(resp).await?;
        let api = format!("{}/jmap/", p.origin);
        if session["apiUrl"] != api {
            return Err("unexpected_api_url");
        }
        let owner = string(&session["primaryAccounts"], MANAGEMENT)
            .map_err(|_| "management_access_required")?
            .to_owned();
        let limit = |key: &str| {
            session["capabilities"][CORE][key]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .filter(|v| *v > 0)
                .ok_or("missing_jmap_limits")
        };
        Ok(Self {
            client,
            api,
            owner,
            max_get: limit("maxObjectsInGet")?.min(100),
            max_set: limit("maxObjectsInSet")?.min(500),
            max_bytes: limit("maxSizeRequest")?,
        })
    }

    async fn call(&self, method: &'static str, args: Value) -> Result<Value> {
        let body = json!({"using":[CORE,MANAGEMENT],"methodCalls":[[method,args,"m"]]});
        let buf = serde_json::to_vec(&body).map_err(|_| "encoding")?;
        if buf.len() > self.max_bytes {
            return Err("request_too_large");
        }
        let res = self
            .client
            .post(&self.api)
            .header(header::CONTENT_TYPE, "application/json")
            .body(buf)
            .send()
            .await
            .map_err(|_| "jmap_transport")?;
        let mut data = read(res).await?;
        let rows = data
            .get_mut("methodResponses")
            .and_then(Value::as_array_mut)
            .filter(|v| v.len() == 1)
            .ok_or("invalid_jmap_envelope")?;
        let row = &mut rows[0];
        if row[2] != "m" {
            return Err("unexpected_call_id");
        }
        if row[0] == "error" {
            return Err(match row[1]["type"].as_str() {
                Some("forbidden" | "accountNotFound") => "missing_jmap_permissions",
                Some("rateLimit") => "rate_limited",
                Some("requestTooLarge") => "request_too_large",
                _ => "jmap_method_error",
            });
        }
        if row[0] != method || row[1]["accountId"] != self.owner {
            return Err("unexpected_jmap_response");
        }
        Ok(row[1].take())
    }

    async fn query(&self, method: &'static str, filter: Value) -> Result<Vec<String>> {
        let mut ids = BTreeSet::new();
        let mut expected = None;
        loop {
            let pos = ids.len();
            let args = json!({
                "filter": filter, "position": pos, "limit": self.max_get, "calculateTotal": true
            });
            let data = self.call(method, args).await?;
            let total = data["total"]
                .as_u64()
                .filter(|v| *v <= 100_000)
                .ok_or("invalid_directory_size")?;
            if expected.replace(total).is_some_and(|old| old != total) || data["position"] != pos {
                return Err("directory_changed");
            }
            let page = data["ids"].as_array().ok_or("missing_ids")?;
            for id in page {
                let id = id
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("invalid_directory_id")?;
                if !ids.insert(id.to_owned()) {
                    return Err("directory_changed");
                }
            }
            if ids.len() as u64 == total {
                break;
            }
            if page.is_empty() || ids.len() as u64 > total {
                return Err("incomplete_directory");
            }
        }
        Ok(ids.into_iter().collect())
    }

    async fn get(
        &self,
        method: &'static str,
        ids: &[String],
        props: &[&str],
    ) -> Result<Vec<Value>> {
        let mut all = vec![];
        for chunk in ids.chunks(self.max_get) {
            let mut requested: BTreeSet<&str> = chunk.iter().map(String::as_str).collect();
            let data = self
                .call(method, json!({"ids":chunk,"properties":props}))
                .await?;
            for item in data["list"].as_array().ok_or("missing_objects")? {
                if !requested.remove(string(item, "id")?) {
                    return Err("unexpected_object");
                }
                all.push(item.clone());
            }
            if !requested.is_empty() {
                return Err("directory_changed");
            }
        }
        Ok(all)
    }

    pub async fn domain(&self, name: &str) -> Result<String> {
        let ids = self.query("x:Domain/query", json!({"name":name})).await?;
        let domains = self
            .get(
                "x:Domain/get",
                &ids,
                &["id", "name", "enable", "directoryId", "memberTenantId"],
            )
            .await?;
        let mut matches = domains.iter().filter(|d| d["name"] == name);
        let d = matches.next().ok_or("domain_not_found")?;
        if matches.next().is_some() || !enabled_internal_domain(d) {
            return Err("require_enabled_internal_domain");
        }
        Ok(string(d, "id")?.to_owned())
    }
    pub async fn accounts(&self, domain_id: &str) -> Result<Vec<Value>> {
        let ids = self
            .query("x:Account/query", json!({"domainId":domain_id}))
            .await?;
        self.read_accounts(domain_id, &ids).await
    }

    pub async fn read_accounts(&self, domain_id: &str, ids: &[String]) -> Result<Vec<Value>> {
        let rows = self
            .get(
                "x:Account/get",
                ids,
                &[
                    "id",
                    "@type",
                    "name",
                    "domainId",
                    "roles",
                    "permissions",
                    "quotas",
                    "memberGroupIds",
                    "memberTenantId",
                    "externalId",
                    "createdAt",
                    "usedDiskQuota",
                ],
            )
            .await?;
        if rows.iter().any(|a| a["domainId"] != domain_id) {
            return Err("wrong_domain");
        }
        Ok(rows)
    }

    // Read the credential slot of exactly the user whose ordinary role we already checked.
    // Never serialize credential material into the plan, result or any diagnostic.
    pub async fn password_slot(&self, id: &str) -> Result<(String, Value)> {
        let rows = self
            .get("x:Account/get", &[id.to_owned()], &["id", "credentials"])
            .await?;
        let mut slots = rows[0]["credentials"]
            .as_object()
            .ok_or("unavailable_credentials")?
            .iter()
            .filter(|(_, v)| v["@type"] == "Password");
        let (slot, row) = slots.next().ok_or("no_local_password")?;
        if slots.next().is_some() || slot.is_empty() || !slot.bytes().all(|c| c.is_ascii_digit()) {
            return Err("ambiguous_password_slot");
        }
        Ok((slot.clone(), row["credentialId"].clone()))
    }

    pub async fn set(&self, args: Value) -> Result<Value> {
        self.call("x:Account/set", args).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unset_directory_and_tenant_are_internal() {
        assert!(enabled_internal_domain(&json!({"enable":true})));
        assert!(enabled_internal_domain(
            &json!({"enable":true, "directoryId": null, "memberTenantId": null})
        ));
        for d in [
            json!({}),
            json!({"enable":false}),
            json!({"enable":true, "directoryId":"x"}),
            json!({"enable":true, "memberTenantId":"x"}),
            json!({"enable":true, "directoryId":false}),
        ] {
            assert!(!enabled_internal_domain(&d));
        }
    }
}
