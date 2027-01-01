// SPDX-License-Identifier: AGPL-3.0-only
use crate::{
    Result,
    policy::{Policy, private_bytes},
};
use zeroize::Zeroizing;

pub fn certificate(p: &Policy) -> Result<Option<Vec<u8>>> {
    p.ca_certificate
        .as_ref()
        .map(|path| std::fs::read(path).map_err(|_| "ca_unavailable"))
        .transpose()
}

pub fn validate(bytes: &[u8]) -> Result<&str> {
    let key = std::str::from_utf8(bytes)
        .map_err(|_| "invalid_api_key_file")?
        .trim();
    if !key.starts_with("API_") || key.len() < 16 || key.bytes().any(|b| !b.is_ascii_graphic()) {
        return Err("require_stalwart_api_key");
    }
    Ok(key)
}

// The caller cannot redirect a stored token by editing the host, CA bytes,
// allowed tools, recipient or any other policy field.
#[cfg(target_os = "macos")]
fn binding(p: &Policy, ca: Option<&[u8]>) -> Result<(String, String)> {
    use sha2::{Digest, Sha256};
    let label = p
        .api_key_keychain
        .as_ref()
        .ok_or("keychain_configuration_required")?;
    let conf = serde_json::to_vec(p).map_err(|_| "policy_encoding")?;
    let mut digest = Sha256::new();
    digest.update(conf);
    digest.update([0]);
    digest.update(ca.unwrap_or_default());
    Ok((
        format!("Air Mail MCP - {label}"),
        format!("{:x}", digest.finalize()),
    ))
}

pub fn load(p: &Policy, _ca: Option<&[u8]>) -> Result<Zeroizing<Vec<u8>>> {
    if let Some(path) = &p.api_key_file {
        return private_bytes(path).map(Zeroizing::new);
    }
    #[cfg(target_os = "macos")]
    {
        let (service, account) = binding(p, _ca)?;
        crate::macos::read(&service, &account)
    }
    #[cfg(not(target_os = "macos"))]
    Err("keychain_requires_macos")
}

#[cfg(target_os = "macos")]
pub fn import(p: &Policy) -> Result<()> {
    use std::io::{self, IsTerminal, Read};
    let (service, account) = binding(p, certificate(p)?.as_deref())?;
    let input = io::stdin();
    if input.is_terminal() {
        return Err("pipe_required");
    }
    let mut bytes = Zeroizing::new(Vec::new());
    input
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| "key_input_unavailable")?;
    if bytes.len() > 65536 {
        return Err("api_key_too_large");
    }
    let key = validate(&bytes)?.as_bytes();
    crate::macos::add(&service, &account, key)?;
    let check = crate::macos::read(&service, &account)?;
    if check.as_slice() != key {
        return Err("keychain_readback_failed");
    }
    println!("API key stored for this policy");
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn keychain_policy_and_ca_are_bound() {
        let mut p: Policy = serde_json::from_str(include_str!("../policy.example.json")).unwrap();
        p.api_key_keychain = Some("lab".into());
        p.api_key_file = None;
        let a = binding(&p, Some(b"ca1")).unwrap();
        assert_ne!(a, binding(&p, Some(b"ca2")).unwrap());
        p.max_quota_mib += 1;
        assert_ne!(a, binding(&p, Some(b"ca1")).unwrap());
        p.max_quota_mib -= 1;
        p.origin = "https://other.example.test".into();
        assert_ne!(a, binding(&p, Some(b"ca1")).unwrap());
    }
}
