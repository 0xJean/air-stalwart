// SPDX-License-Identifier: AGPL-3.0-only
//! Native macOS adapters shared by two separately signed executables.
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAPolicy};
use security_framework::os::macos::keychain::SecKeychain;
use std::{sync::mpsc, time::Duration};
use zeroize::Zeroizing;

pub fn valid_label(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn add(service: &str, account: &str, bytes: &[u8]) -> Result<(), &'static str> {
    SecKeychain::default()
        .map_err(|_| "keychain_unavailable")?
        .add_generic_password(service, account, bytes)
        .map_err(|_| "keychain_add_failed_or_already_exists")
}

pub fn read(service: &str, account: &str) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    let (value, _) = SecKeychain::default()
        .map_err(|_| "keychain_unavailable")?
        .find_generic_password(service, account)
        .map_err(|_| "keychain_item_unavailable")?;
    Ok(Zeroizing::new(value.to_vec()))
}

pub fn approve(reason: &str) -> Result<(), &'static str> {
    // SAFETY: a new context is local to this invocation. The reply captures only
    // a thread-safe sender, and never dereferences the optional NSError.
    unsafe {
        let ctx = LAContext::new();
        let policy = LAPolicy::DeviceOwnerAuthentication;
        ctx.canEvaluatePolicy_error(policy)
            .map_err(|_| "local_authentication_unavailable")?;
        let (tx, rx) = mpsc::channel();
        let reply = RcBlock::new(move |ok: Bool, _: *mut NSError| {
            let _ = tx.send(ok.as_bool());
        });
        ctx.evaluatePolicy_localizedReason_reply(policy, &NSString::from_str(reason), &reply);
        let accepted = rx.recv_timeout(Duration::from_secs(75));
        ctx.invalidate();
        if accepted == Ok(true) {
            Ok(())
        } else {
            Err("local_approval_denied_or_expired")
        }
    }
}
