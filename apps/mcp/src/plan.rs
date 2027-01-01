// SPDX-License-Identifier: AGPL-3.0-only
use crate::{
    Result,
    input::{Change, List},
    jmap::{Jmap, string},
    policy::{Action, Policy},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const BLOCKED: [&str; 3] = ["authenticate", "emailReceive", "emailSend"];

pub struct Directory {
    pub domain_id: String,
    users: BTreeMap<String, Value>,
}

fn suspended(a: &Value) -> bool {
    BLOCKED
        .iter()
        .all(|k| a["permissions"]["disabledPermissions"][k] == true)
}

fn ordinary(a: &Value, actor: &str) -> bool {
    let permissions = &a["permissions"];
    let plain = permissions == &json!({"@type":"Inherit"})
        || (permissions["@type"] == "Merge"
            && permissions["enabledPermissions"]
                .as_object()
                .is_some_and(|v| v.is_empty())
            && permissions["disabledPermissions"].is_object());
    a["@type"] == "User"
        && a["id"] != actor
        && a["roles"] == json!({"@type":"User"})
        && a["memberGroupIds"] == json!({})
        && a["memberTenantId"].is_null()
        && a["externalId"].is_null()
        && plain
}

impl Directory {
    pub async fn read(client: &Jmap, domain: &str) -> Result<Self> {
        let domain_id = client.domain(domain).await?;
        let mut users = BTreeMap::new();
        for a in client.accounts(&domain_id).await? {
            let name = string(&a, "name")?.to_ascii_lowercase();
            if users.insert(name, a).is_some() {
                return Err("ambiguous_account_name");
            }
        }
        Ok(Self { domain_id, users })
    }

    pub fn list(&self, policy: &Policy, actor: &str, query: &List) -> Result<Value> {
        let limit = query.limit.unwrap_or(50);
        if !(1..=100).contains(&limit) {
            return Err("invalid_page_size");
        }
        let rows: Vec<_> = self
            .users
            .iter()
            .filter(|(name, a)| {
                policy.matches(name)
                    && name.starts_with(&query.prefix)
                    && !policy.protected(name, &query.domain)
                    && ordinary(a, actor)
            })
            .collect();
        let page: Vec<_> = rows
            .iter()
            .skip(query.offset)
            .take(limit)
            .map(|(name, a)| {
                json!({
                    "email": format!("{name}@{}",query.domain), "suspended":suspended(a),
                    "quota_bytes":a["quotas"]["maxDiskQuota"],"used_bytes":a["usedDiskQuota"]
                })
            })
            .collect();
        let next = query.offset.saturating_add(page.len());
        Ok(
            json!({"domain":query.domain,"mailboxes":page,"total":rows.len(),
            "next_offset":(next<rows.len()).then_some(next)}),
        )
    }

    pub async fn plan(&self, policy: &Policy, client: &Jmap, change: &Change) -> Result<Plan> {
        use Action::*;
        let mut items = vec![];
        let quota = change.quota_mib.map(|v| u64::from(v) * 1024 * 1024);
        if matches!(change.action, UpdateQuota | CreateMailboxes) && quota.is_none() {
            return Err("missing_quota");
        }
        for name in &change.names {
            let a = self.users.get(name);
            let mut item = Entry {
                name: name.clone(),
                decision: "ready",
                account: Value::Null,
                slot: None,
            };
            item.decision = match (change.action, a) {
                _ if policy.protected(name, &change.domain) => "protected",
                (CreateMailboxes, None) => "ready",
                (CreateMailboxes, Some(_)) => "already_exists",
                (_, None) => "not_found",
                (_, Some(row)) if !ordinary(row, &client.owner) => "protected",
                (UpdateQuota, Some(row)) if row["quotas"]["maxDiskQuota"].as_u64() == quota => {
                    "unchanged"
                }
                (UpdateQuota, Some(row))
                    if row["usedDiskQuota"]
                        .as_u64()
                        .is_none_or(|used| Some(used) > quota) =>
                {
                    "usage_check_failed"
                }
                (DisableMailboxes, Some(row)) if suspended(row) => "already_disabled",
                (ResetPassword, Some(row))
                    if row["permissions"]["disabledPermissions"]["authenticate"] == true =>
                {
                    "login_disabled"
                }
                (_, Some(row)) => {
                    item.account = row.clone();
                    if change.action == ResetPassword {
                        item.slot = Some(client.password_slot(string(row, "id")?).await?);
                    }
                    "ready"
                }
            };
            items.push(item);
        }
        Ok(Plan {
            actor: client.owner.clone(),
            domain_id: self.domain_id.clone(),
            domain: change.domain.clone(),
            action: change.action,
            quota_bytes: quota,
            items,
        })
    }
}

// Serialized for a local fingerprint only. The agent receives the reduced preview below.
#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    pub decision: &'static str,
    pub account: Value,
    pub slot: Option<(String, Value)>,
}
#[derive(Serialize)]
pub struct Plan {
    actor: String,
    domain_id: String,
    pub domain: String,
    pub action: Action,
    pub quota_bytes: Option<u64>,
    pub items: Vec<Entry>,
}

impl Plan {
    #[cfg(target_os = "macos")]
    pub fn approval_reason(&self, id: &str) -> String {
        let action = match self.action {
            Action::CreateMailboxes => "创建邮箱",
            Action::UpdateQuota => "修改配额",
            Action::ResetPassword => "重置密码",
            Action::DisableMailboxes => "停用邮箱并停止收发",
        };
        let names: Vec<_> = self
            .items
            .iter()
            .filter(|e| e.decision == "ready")
            .map(|e| e.name.as_str())
            .collect();
        let sample = if names.len() > 3 {
            format!("{}、{} 等", names[0], names[1])
        } else {
            names.join("、")
        };
        let quota = self
            .quota_bytes
            .map(|q| format!("，每个 {} MiB", q / 1024 / 1024))
            .unwrap_or_default();
        format!(
            "Air Mail · {action} · {} · {} 个（{sample}）{quota}。请核对预览编号 {}。",
            self.domain,
            names.len(),
            &id[..8]
        )
    }

    pub fn preview(&self, confirmation: Option<&str>) -> Value {
        let entries: Vec<_> = self
            .items
            .iter()
            .map(|e| {
                json!({
                    "email":format!("{}@{}",e.name,self.domain),"status":e.decision,
                    "current_quota_bytes":e.account["quotas"]["maxDiskQuota"]
                })
            })
            .collect();
        let consequence = match self.action {
            Action::CreateMailboxes => {
                "Create ordinary users only. Existing accounts are skipped. Review archive membership separately."
            }
            Action::ResetPassword => {
                "Rotate one password and invalidate that user's OAuth sessions. Does not remove other credentials."
            }
            Action::UpdateQuota => "Change only the storage quota.",
            Action::DisableMailboxes => {
                "Block sign-in, delivery and sending. Incoming mail will bounce. Retain stored data."
            }
        };
        json!({"preview":true,"action":self.action,"quota_bytes":self.quota_bytes,
            "ready":self.items.iter().filter(|i|i.decision=="ready").count(),
            "items":entries,"consequence":consequence,"confirm":confirmation,
            "preview_id":confirmation.map(|id| &id[..8]),
            "confirmation_ttl_seconds":crate::journal::TTL})
    }

    // The first batch follows a fresh confirmation read. On long runs, check the
    // domain and subsequent update targets again before dispatching each batch.
    pub async fn revalidate(&self, client: &Jmap, indices: &[usize]) -> Result<()> {
        if client.domain(&self.domain).await? != self.domain_id {
            return Err("domain_changed");
        }
        if self.action == Action::CreateMailboxes {
            return Ok(());
        }
        let mut expected = BTreeMap::new();
        for &i in indices {
            let row = &self.items[i].account;
            expected.insert(string(row, "id")?.to_owned(), row);
        }
        let ids = expected.keys().cloned().collect::<Vec<_>>();
        for row in client.read_accounts(&self.domain_id, &ids).await? {
            if expected.get(string(&row, "id")?).copied() != Some(&row) {
                return Err("account_changed");
            }
        }
        Ok(())
    }

    pub fn mutation(&self, i: usize, secret: Option<&str>) -> Result<(String, Value)> {
        let item = &self.items[i];
        let row = &item.account;
        let key = if self.action == Action::CreateMailboxes {
            format!("new{i}")
        } else {
            string(row, "id")?.to_owned()
        };
        let change = match self.action {
            Action::CreateMailboxes => json!({
                "@type":"User","name":item.name,"domainId":self.domain_id,
                "roles":{"@type":"User"},"permissions":{"@type":"Inherit"},
                "credentials":{"0":{"@type":"Password","secret":secret.ok_or("missing_password")?}},
                "quotas":{"maxDiskQuota":self.quota_bytes}
            }),
            Action::UpdateQuota => json!({"quotas/maxDiskQuota":self.quota_bytes}),
            Action::ResetPassword => {
                let slot = &item.slot.as_ref().ok_or("no_password_slot")?.0;
                json!({(format!("credentials/{slot}/secret")):secret.ok_or("missing_password")?})
            }
            Action::DisableMailboxes if row["permissions"]["@type"] == "Inherit" => {
                let disabled: BTreeMap<_, _> = BLOCKED.map(|k| (k, true)).into();
                json!({"permissions":{"@type":"Merge","disabledPermissions":disabled}})
            }
            Action::DisableMailboxes => {
                let patch: BTreeMap<_, _> = BLOCKED
                    .map(|k| (format!("permissions/disabledPermissions/{k}"), true))
                    .into();
                json!(patch)
            }
        };
        Ok((key, change))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn privileged_accounts_are_not_operable() {
        let mut user = json!({
            "id": "c", "@type": "User", "roles": {"@type": "User"},
            "permissions": {"@type": "Inherit"}, "memberGroupIds": {},
            "externalId": null, "memberTenantId": null
        });
        assert!(ordinary(&user, "d"));
        assert!(!ordinary(&user, "c"));
        for (k, v) in [
            ("roles", json!({"@type":"Admin"})),
            ("memberGroupIds", json!({"d":true})),
            ("memberTenantId", json!("b")),
            ("externalId", json!("b")),
            (
                "permissions",
                json!({"@type":"Merge","enabledPermissions":{"sysAccountGet":true},"disabledPermissions":{}}),
            ),
        ] {
            let before = user[k].take();
            user[k] = v;
            assert!(!ordinary(&user, "d"), "{k}");
            user[k] = before;
        }
        user.as_object_mut().unwrap().remove("externalId");
        user.as_object_mut().unwrap().remove("memberTenantId");
        assert!(ordinary(&user, "d"));
        user["externalId"] = json!(false);
        assert!(!ordinary(&user, "d"));
    }
}
