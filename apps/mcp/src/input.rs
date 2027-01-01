// SPDX-License-Identifier: AGPL-3.0-only
use crate::{
    Result,
    policy::{Action, Policy},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List {
    /// One exact configured domain, in lowercase.
    pub domain: String,
    /// Optional local-part prefix, in addition to the server policy.
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub offset: usize,
    /// Page size, 1 to 100. Defaults to 50.
    pub limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Series {
    /// Lowercase local-part prefix, e.g. user.
    prefix: String,
    /// First number, e.g. 1.
    start: u32,
    /// Number of accounts, at most the configured batch size.
    count: usize,
    /// Minimum number of digits, e.g. 3 for user001.
    width: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    pub domain: String,
    /// Explicit local parts without @. Supply either names or series.
    names: Option<Vec<String>>,
    /// Generate consecutive names. Example {"prefix":"user","start":1,"count":100,"width":3}.
    series: Option<Series>,
    /// Per-user storage in MiB. 3072 = 3 GiB.
    quota_mib: u32,
    /// Omit to preview. Re-submit unchanged with the preview token after approval.
    confirm: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Quota {
    pub domain: String,
    /// Exact local parts without @.
    names: Vec<String>,
    /// Per-user storage in MiB. Zero is not allowed.
    quota_mib: u32,
    /// Omit to preview. Re-submit unchanged with the preview token after approval.
    confirm: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reset {
    pub domain: String,
    /// Exactly one local part without @. Never supply a password.
    name: String,
    /// Omit to preview. Re-submit unchanged with the preview token after approval.
    confirm: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Disable {
    pub domain: String,
    /// Exact local parts without @. Disables sign-in, sending and receipt of mail.
    names: Vec<String>,
    /// Omit to preview. Re-submit unchanged with the preview token after approval.
    confirm: Option<String>,
}

pub struct Change {
    pub action: Action,
    pub domain: String,
    pub names: Vec<String>,
    pub quota_mib: Option<u32>,
    pub confirm: Option<String>,
}

impl Create {
    pub fn expand(self, policy: &Policy) -> Result<Change> {
        let names = match (self.names, self.series) {
            (Some(n), None) => n,
            (
                None,
                Some(Series {
                    prefix,
                    start,
                    count,
                    width,
                }),
            ) => {
                if count == 0
                    || count > policy.max_batch
                    || !(1..=10).contains(&width)
                    || start.checked_add((count - 1) as u32).is_none()
                    || prefix.is_empty()
                    || prefix.len() > 63
                {
                    return Err("invalid_series_or_too_many_names");
                }
                (0..count)
                    .map(|i| format!("{prefix}{:0width$}", start + i as u32))
                    .collect()
            }
            _ => return Err("provide_names_or_series"),
        };
        Ok(Change {
            action: Action::CreateMailboxes,
            domain: self.domain,
            names,
            quota_mib: Some(self.quota_mib),
            confirm: self.confirm,
        })
    }
}

impl From<Quota> for Change {
    fn from(q: Quota) -> Self {
        Self {
            action: Action::UpdateQuota,
            domain: q.domain,
            names: q.names,
            quota_mib: Some(q.quota_mib),
            confirm: q.confirm,
        }
    }
}
impl From<Reset> for Change {
    fn from(r: Reset) -> Self {
        Self {
            action: Action::ResetPassword,
            domain: r.domain,
            names: vec![r.name],
            quota_mib: None,
            confirm: r.confirm,
        }
    }
}
impl From<Disable> for Change {
    fn from(d: Disable) -> Self {
        Self {
            action: Action::DisableMailboxes,
            domain: d.domain,
            names: d.names,
            quota_mib: None,
            confirm: d.confirm,
        }
    }
}

impl Change {
    pub fn validate(&self, policy: &Policy) -> Result<()> {
        policy.domain(&self.domain)?;
        if !policy.allowed_actions.contains(&self.action) {
            return Err("tool_disabled");
        }
        if self.names.is_empty() || self.names.len() > policy.max_batch {
            return Err("invalid_batch_size");
        }
        if self
            .quota_mib
            .is_some_and(|q| q == 0 || q > policy.max_quota_mib)
        {
            return Err("quota_out_of_policy");
        }
        let mut seen = BTreeSet::new();
        for name in &self.names {
            if !policy.matches(name) {
                return Err("invalid_or_denied_local_part");
            }
            if !seen.insert(name) {
                return Err("duplicate_local_part");
            }
        }
        if let Some(id) = &self.confirm
            && (id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err("invalid_confirmation");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn policy() -> Policy {
        serde_json::from_value(json!({
            "origin": "https://mail.example.test",
            "api_key_file": "/run/secrets/api",
            "allowed_domains": ["example.test"],
            "allowed_actions": ["create_mailboxes"],
            "allowed_prefixes": ["dev"]
        }))
        .unwrap()
    }

    #[test]
    fn numbered_batches_are_bounded_and_do_not_wrap() {
        let p = policy();
        for (start, count, width, ok) in [
            (1, 100, 3, true),
            (0, 0, 1, false),
            (u32::MAX, 2, 1, false),
            (0, 101, 3, false),
            (1, 5, 1000000, false),
        ] {
            let req: Create = serde_json::from_value(json!({
                "domain": "example.test",
                "quota_mib": 12,
                "series": {"prefix": "dev", "start": start, "count": count, "width": width}
            }))
            .unwrap();
            let change = req.expand(&p);
            assert_eq!(change.is_ok(), ok);
            if let Ok(c) = change {
                assert_eq!(c.names.first().unwrap(), "dev001");
                assert_eq!(c.names.last().unwrap(), "dev100");
                c.validate(&p).unwrap();
            }
        }
    }

    #[test]
    fn scoped_input_cannot_supply_credentials_or_override_policy() {
        let p = policy();
        let mut req = json!({"domain":"example.test","names":["dev1"],"quota_mib":1024});
        for prop in [
            "password",
            "api_key",
            "url",
            "roles",
            "age_recipient",
            "output_dir",
            "raw",
        ] {
            req[prop] = json!("ignored");
            assert!(serde_json::from_value::<Create>(req.clone()).is_err());
            req.as_object_mut().unwrap().remove(prop);
        }
        let mut change = serde_json::from_value::<Create>(req)
            .unwrap()
            .expand(&p)
            .unwrap();
        for s in [
            "user1",
            "Dev1",
            "dev@external.test",
            "dev../t",
            "dev..abc",
            "dev\nabc",
            "dev.",
            "dev+tag",
        ] {
            change.names = vec![s.into()];
            assert_eq!(change.validate(&p), Err("invalid_or_denied_local_part"));
        }
        change.names = vec!["dev1".into()];
        change.confirm = Some("../previews/entry".into());
        assert_eq!(change.validate(&p), Err("invalid_confirmation"));
        change.confirm = None;
        change.action = Action::ResetPassword;
        assert_eq!(change.validate(&p), Err("tool_disabled"));
    }
}
