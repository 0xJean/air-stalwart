// SPDX-License-Identifier: AGPL-3.0-only
use crate::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Copy, Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    CreateMailboxes,
    UpdateQuota,
    ResetPassword,
    DisableMailboxes,
}

impl Action {
    pub const ALL: [Self; 4] = [
        Self::CreateMailboxes,
        Self::UpdateQuota,
        Self::ResetPassword,
        Self::DisableMailboxes,
    ];

    pub fn tool(self) -> &'static str {
        match self {
            Self::CreateMailboxes => "create_mailboxes",
            Self::UpdateQuota => "update_quota",
            Self::ResetPassword => "reset_password",
            Self::DisableMailboxes => "disable_mailboxes",
        }
    }
    pub fn needs_password(self) -> bool {
        matches!(self, Self::CreateMailboxes | Self::ResetPassword)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_file: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_keychain: Option<String>,
    pub allowed_domains: BTreeSet<String>,
    #[serde(default)]
    pub allowed_actions: BTreeSet<Action>,
    #[serde(default)]
    pub allowed_prefixes: BTreeSet<String>,
    #[serde(default)]
    pub protected_addresses: BTreeSet<String>,
    #[serde(default = "default_batch")]
    pub max_batch: usize,
    #[serde(default = "default_quota")]
    pub max_quota_mib: u32,
    pub data_dir: Option<PathBuf>,
    pub age_recipient: Option<String>,
    pub ca_certificate: Option<PathBuf>,
}

fn default_batch() -> usize {
    100
}
fn default_quota() -> u32 {
    3072
}

pub fn valid_local(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && !s.starts_with(['.', '-'])
        && !s.ends_with('.')
        && !s.contains("..")
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}

fn valid_domain(d: &str) -> bool {
    d.len() <= 253
        && d.contains('.')
        && d.split('.').all(|s| {
            (1..=63).contains(&s.len())
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
}

fn private(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid has no preconditions. Allow root-managed, read-only mounts too.
    let uid = unsafe { libc::geteuid() };
    (meta.uid() == uid || meta.uid() == 0) && meta.mode() & 0o077 == 0
}

pub fn private_bytes(path: &Path) -> Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "cannot_open_private_file")?;
    let m = f.metadata().map_err(|_| "private_file_stat")?;
    if !m.is_file() || !private(&m) || m.nlink() != 1 {
        return Err("require_private_regular_file_0600");
    }
    let mut v = vec![];
    f.take(65537)
        .read_to_end(&mut v)
        .map_err(|_| "private_file_read")?;
    if v.len() > 65536 {
        return Err("private_file_too_large");
    }
    Ok(v)
}

impl Policy {
    pub fn load(path: &Path) -> Result<Self> {
        let conf: Self =
            serde_json::from_slice(&private_bytes(path)?).map_err(|_| "invalid_config")?;
        conf.validate()?;
        Ok(conf)
    }

    fn validate(&self) -> Result<()> {
        let origin = reqwest::Url::parse(&self.origin).map_err(|_| "invalid_origin")?;
        if origin.scheme() != "https" || origin.origin().ascii_serialization() != self.origin {
            return Err("require_https_origin_without_path_or_userinfo");
        }
        if self.allowed_domains.is_empty()
            || !self.allowed_domains.iter().all(|d| valid_domain(d))
            || self
                .allowed_prefixes
                .iter()
                .any(|p| !valid_local(p.trim_end_matches('.')) || p.contains(".."))
            || self.protected_addresses.iter().any(|s| {
                !s.split_once('@')
                    .is_some_and(|(l, d)| valid_local(l) && valid_domain(d))
            })
        {
            return Err("invalid_mailbox_scope");
        }
        if !(1..=500).contains(&self.max_batch) || self.max_quota_mib == 0 {
            return Err("invalid_limits");
        }
        match (&self.api_key_file, &self.api_key_keychain) {
            (Some(p), None) if p.is_absolute() => (),
            #[cfg(target_os = "macos")]
            (None, Some(label)) if crate::macos::valid_label(label) => (),
            #[cfg(not(target_os = "macos"))]
            (None, Some(_)) => return Err("keychain_requires_macos"),
            _ => return Err("choose_one_valid_api_key_source"),
        }
        if self
            .ca_certificate
            .as_ref()
            .is_some_and(|p| !p.is_absolute())
        {
            return Err("require_absolute_paths");
        }
        if !self.allowed_actions.is_empty() {
            let path = self.home()?;
            let m = fs::symlink_metadata(path).map_err(|_| "missing_data_directory")?;
            if !path.is_absolute() || !m.is_dir() || !private(&m) || File::open(path).is_err() {
                return Err("require_private_data_directory_0700");
            }
        }
        if self.allowed_actions.iter().any(|a| a.needs_password()) {
            self.recipient()?;
        }
        Ok(())
    }

    pub fn recipient(&self) -> Result<age::pq::Recipient> {
        self.age_recipient
            .as_deref()
            .ok_or("missing_age_recipient")?
            .parse()
            .map_err(|_| "invalid_age_recipient")
    }
    pub fn home(&self) -> Result<&Path> {
        self.data_dir.as_deref().ok_or("missing_data_directory")
    }
    pub fn domain(&self, d: &str) -> Result<()> {
        if !self.allowed_domains.contains(d) {
            return Err("domain_denied");
        }
        Ok(())
    }
    pub fn matches(&self, local: &str) -> bool {
        valid_local(local)
            && (self.allowed_prefixes.is_empty()
                || self.allowed_prefixes.iter().any(|p| local.starts_with(p)))
    }
    pub fn protected(&self, local: &str, domain: &str) -> bool {
        matches!(
            local,
            "root"
                | "admin"
                | "administrator"
                | "postmaster"
                | "abuse"
                | "hostmaster"
                | "webmaster"
                | "security"
                | "mailer-daemon"
        ) || self
            .protected_addresses
            .contains(&format!("{local}@{domain}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn denies_unsafe_origins_and_defaults_to_listing() {
        for origin in [
            "http://mail.example.test",
            "https://user:pw@mail.example.test",
            "https://abc/path",
            "https://abc?x=1",
        ] {
            let p: Policy = serde_json::from_value(json!({
                "origin": origin,
                "api_key_file": "/run/secret",
                "allowed_domains": ["example.test"]
            }))
            .unwrap();
            assert!(p.validate().is_err());
        }
        let p: Policy = serde_json::from_value(json!({
            "origin": "https://mail.example.test",
            "api_key_file": "/run/secret",
            "allowed_domains": ["example.test"]
        }))
        .unwrap();
        assert!(p.allowed_actions.is_empty());
        assert!(p.validate().is_ok());
        assert!(p.domain("sub.example.test").is_err());
        assert!(p.protected("postmaster", "example.test"));
    }

    #[test]
    fn example_is_read_only_and_scoped_to_demo_users() {
        let p: Policy = serde_json::from_str(include_str!("../policy.example.json")).unwrap();
        p.validate().unwrap();
        assert!(p.allowed_actions.is_empty());
        assert!(p.matches("user001"));
        assert!(!p.matches("finance"));
        assert_eq!(p.max_batch, 100);
        assert_eq!(p.max_quota_mib, 3072);
        let example: serde_json::Value =
            serde_json::from_str(include_str!("../client.example.json")).unwrap();
        let server = &example["mcpServers"]["air-mail"];
        assert_eq!(
            server["args"],
            json!(["--config", "/etc/air-mail/policy.json"])
        );
        assert!(server.get("env").is_none());
    }

    #[test]
    fn token_file_must_be_private_and_regular() {
        let dir = tempfile::tempdir().unwrap();
        let name = dir.path().join("key");
        fs::write(&name, b"example").unwrap();
        fs::set_permissions(&name, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(private_bytes(&name).is_err());
        fs::set_permissions(&name, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(private_bytes(&name).unwrap(), b"example");
        let link = dir.path().join("link");
        symlink(&name, &link).unwrap();
        assert!(private_bytes(&link).is_err());
    }
}
