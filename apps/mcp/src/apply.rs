// SPDX-License-Identifier: AGPL-3.0-only
use crate::{
    Result,
    input::Change,
    jmap::Jmap,
    journal::{Journal, Operation},
    plan::{Directory, Plan},
    policy::{Action, Policy},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

type Passwords = BTreeMap<usize, Zeroizing<String>>;

fn password() -> Result<Zeroizing<String>> {
    let mut raw = Zeroizing::new([0u8; 24]);
    getrandom::fill(&mut *raw).map_err(|_| "randomness_unavailable")?;
    let mut s = Zeroizing::new(String::from("Am9!"));
    URL_SAFE_NO_PAD.encode_string(*raw, &mut s);
    Ok(s)
}

#[derive(Serialize)]
struct Outcome {
    email: String,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

#[derive(Serialize)]
struct Report {
    operation_id: String,
    action: Action,
    started_at_unix: u64,
    quota_bytes: Option<u64>,
    items: Vec<Outcome>,
    credentials_file: Option<String>,
    archive_review: Vec<String>,
    pending: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    interruption: Option<&'static str>,
}

fn save_credentials(
    op: &Operation,
    p: &Policy,
    file: &str,
    passwords: &Passwords,
    items: &[Outcome],
    only_ack: bool,
) -> Result<()> {
    let mut rows = BTreeMap::new();
    for (i, pw) in passwords {
        if !only_ack || matches!(items[*i].status, "created" | "password_reset") {
            rows.insert(&items[*i].email, pw.as_str());
        }
    }
    let clear =
        Zeroizing::new(serde_json::to_vec_pretty(&rows).map_err(|_| "credential_encoding")?);
    let cipher = age::encrypt(&p.recipient()?, &clear).map_err(|_| "credential_encryption")?;
    op.sealed(file, &cipher)
}

fn classify(reply: &Value, action: Action, key: &str) -> (&'static str, Option<&'static str>) {
    let created = action == Action::CreateMailboxes;
    let (ok, err) = if created {
        ("created", "notCreated")
    } else {
        ("updated", "notUpdated")
    };
    match (reply[ok].get(key), reply[err].get(key)) {
        (Some(row), None)
            if (created && row["id"].as_str().is_some_and(|s| !s.is_empty()))
                || (!created && (row.is_null() || row.is_object())) =>
        {
            (
                match action {
                    Action::CreateMailboxes => "created",
                    Action::UpdateQuota => "quota_updated",
                    Action::ResetPassword => "password_reset",
                    Action::DisableMailboxes => "disabled",
                },
                None,
            )
        }
        (None, Some(error)) if error["type"].is_string() => (
            "failed",
            Some(match error["type"].as_str() {
                Some("forbidden") => "forbidden",
                Some("invalidProperties") => "invalid_properties",
                Some("overQuota") => "over_quota",
                Some("alreadyExists") => "conflict",
                Some("notFound") => "not_found",
                Some("invalidPatch") => "invalid_patch",
                _ => "server_rejected",
            }),
        ),
        _ => ("unknown", Some("missing_or_inconsistent_acknowledgement")),
    }
}

pub async fn run(p: &Policy, c: Change) -> Result<Value> {
    c.validate(p)?;
    let journal = Journal::lock(p)?;
    let client = Jmap::connect(p).await?;
    let dir = Directory::read(&client, &c.domain).await?;
    let plan = dir.plan(p, &client, &c).await?;
    let ready: Vec<_> = plan
        .items
        .iter()
        .enumerate()
        .filter(|(_, v)| v.decision == "ready")
        .map(|(i, _)| i)
        .collect();
    let digest = journal.fingerprint(p, &plan)?;
    let Some(id) = &c.confirm else {
        let token = if ready.is_empty() {
            None
        } else {
            Some(journal.preview(digest)?)
        };
        let mut preview = plan.preview(token.as_deref());
        preview["local_approval_required"] = json!(p.api_key_keychain.is_some());
        return Ok(preview);
    };
    #[cfg(target_os = "macos")]
    if p.api_key_keychain.is_some() {
        journal.verify(id, &digest)?;
        let reason = plan.approval_reason(id);
        tokio::task::spawn_blocking(move || crate::macos::approve(&reason))
            .await
            .map_err(|_| "local_approval_unavailable")??;
        // While the system dialog was open, other administrators could have
        // changed the target or its permissions. Check again under the lock.
        let fresh = Directory::read(&client, &c.domain)
            .await?
            .plan(p, &client, &c)
            .await?;
        if journal.fingerprint(p, &fresh)? != digest {
            return Err("stale_confirmation_preview_again");
        }
    }
    let op = journal.claim(id, &digest)?;
    let result = execute(p, &client, &op, &plan, &ready).await;
    drop(journal);
    result
}

async fn execute(
    p: &Policy,
    client: &Jmap,
    op: &Operation,
    plan: &Plan,
    ready: &[usize],
) -> Result<Value> {
    let mut report = Report {
        operation_id: op.id.clone(),
        action: plan.action,
        started_at_unix: crate::journal::now()?,
        quota_bytes: plan.quota_bytes,
        items: plan
            .items
            .iter()
            .map(|e| Outcome {
                email: format!("{}@{}", e.name, plan.domain),
                status: if e.decision == "ready" {
                    "not_sent"
                } else {
                    e.decision
                },
                error: None,
            })
            .collect(),
        credentials_file: None,
        archive_review: vec![],
        pending: true,
        interruption: None,
    };
    let mut passwords = Passwords::new();
    if plan.action.needs_password() {
        for i in ready {
            passwords.insert(*i, password()?);
        }
        save_credentials(op, p, "recovery.age", &passwords, &report.items, false)?;
    }
    op.record(&report)?;
    op.mark_pending()?;
    for (batch, chunk) in ready.chunks(client.max_set.min(25)).enumerate() {
        if batch > 0
            && let Err(reason) = plan.revalidate(client, chunk).await
        {
            report.interruption = Some(reason);
            break;
        }
        let mut records = Map::new();
        let mut keys = vec![];
        for i in chunk {
            let (key, patch) = plan.mutation(*i, passwords.get(i).map(|s| s.as_str()))?;
            keys.push((*i, key.clone()));
            records.insert(key, patch);
            // This is the last durable state before dispatch. Treat interruption as unknown.
            report.items[*i].status = "unknown";
        }
        op.record(&report)?;
        let field = if plan.action == Action::CreateMailboxes {
            "create"
        } else {
            "update"
        };
        let args = Value::Object(Map::from_iter([(
            field.to_string(),
            Value::Object(records),
        )]));
        match client.set(args).await {
            Ok(reply) => {
                for (idx, key) in keys {
                    let row = &mut report.items[idx];
                    (row.status, row.error) = classify(&reply, plan.action, &key);
                    if row.status == "created" {
                        report.archive_review.push(row.email.clone());
                    }
                    if row.status == "unknown" {
                        report.interruption = Some("missing_acknowledgement");
                    }
                }
            }
            Err(code) => report.interruption = Some(code),
        }
        op.record(&report)?;
        if report.interruption.is_some() {
            break;
        }
    }
    let count = |status: &str| report.items.iter().filter(|i| i.status == status).count();
    let failed = count("failed");
    let unknown = count("unknown");
    let not_sent = count("not_sent");
    let succeeded = ready.len() - failed - unknown - not_sent;
    if !passwords.is_empty() && succeeded > 0 {
        save_credentials(op, p, "credentials.age", &passwords, &report.items, true)?;
        report.credentials_file = Some(format!("{}/credentials.age", op.id));
    }
    report.pending = unknown != 0;
    op.record(&report)?;
    if !report.pending {
        op.finish()?;
    }
    let mut result = json!(&report);
    result["preview"] = json!(false);
    result["totals"] = json!({"succeeded":succeeded,"failed":failed,"unknown":unknown,"not_sent":not_sent,
        "skipped":report.items.len()-ready.len()});
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_responses_never_infer_success() {
        let data = json!({
            "created": {"a": {"id": "c"}, "c": {"id": "d"}},
            "notCreated": {
                "b": {"type": "forbidden", "description": "untrusted text"},
                "c": {"type": "serverFail"}
            }
        });
        let classify = |k| classify(&data, Action::CreateMailboxes, k);
        assert_eq!(classify("a").0, "created");
        assert_eq!(classify("b"), ("failed", Some("forbidden")));
        assert_eq!(classify("c").0, "unknown");
        assert_eq!(classify("d").0, "unknown");
    }
    #[test]
    fn null_updated_value_is_success() {
        let data = json!({"updated":{"c":null}});
        assert_eq!(classify(&data, Action::UpdateQuota, "c").0, "quota_updated");
        assert_eq!(classify(&data, Action::UpdateQuota, "d").0, "unknown");
    }
}
