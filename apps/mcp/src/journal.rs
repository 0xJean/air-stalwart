// SPDX-License-Identifier: AGPL-3.0-only
//! One writer per state directory, even across separate stdio processes.
//! A durable pending marker prevents replay after cancellation or an ambiguous outcome.
use crate::{Result, plan::Plan, policy::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub const TTL: u64 = 300;
const IO: &str = "journal_io_check_pending_before_retry";

pub fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "clock")?
        .as_secs())
}
fn new_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| "randomness_unavailable")?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}
fn sync(path: &Path) -> Result<()> {
    File::open(path).and_then(|f| f.sync_all()).map_err(|_| IO)
}
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or(IO)?;
    let tmp = parent.join(format!(".{}.part", new_id()?));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|_| IO)?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .and_then(|_| fs::rename(&tmp, path))
        .map_err(|_| IO)?;
    sync(parent)
}

#[derive(Serialize, Deserialize)]
struct Ticket {
    issued: u64,
    digest: String,
}
pub struct Journal<'a> {
    dir: &'a Path,
    _lock: File,
    epoch: String,
}

impl<'a> Journal<'a> {
    pub fn lock(policy: &'a Policy) -> Result<Self> {
        let dir = policy.home()?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(0o600)
            .open(dir.join("writer.lock"))
            .map_err(|_| IO)?;
        file.try_lock().map_err(|_| "writer_busy")?;
        if dir.join("PENDING").try_exists().map_err(|_| IO)? {
            return Err("reconcile_pending_operation_first");
        }
        let epoch = match fs::read_to_string(dir.join("epoch")) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(_) => return Err(IO),
        };
        Ok(Self {
            dir,
            _lock: file,
            epoch,
        })
    }

    pub fn fingerprint(&self, policy: &Policy, plan: &Plan) -> Result<String> {
        let bytes =
            serde_json::to_vec(&(&self.epoch, policy, plan)).map_err(|_| "plan_encoding")?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    pub fn preview(&self, digest: String) -> Result<String> {
        let issued = now()?;
        let pending = self.dir.join("previews");
        if !pending.try_exists().map_err(|_| IO)? {
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&pending)
                .map_err(|_| IO)?;
            sync(self.dir)?;
        }
        if !pending.symlink_metadata().map_err(|_| IO)?.is_dir() {
            return Err(IO);
        }
        let mut count = 0;
        for entry in fs::read_dir(&pending).map_err(|_| IO)? {
            let e = entry.map_err(|_| IO)?;
            let name = e.file_name();
            let id = name.to_string_lossy();
            if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            if e.metadata()
                .map_err(|_| IO)?
                .modified()
                .map_err(|_| IO)?
                .elapsed()
                .is_ok_and(|t| t.as_secs() > TTL)
            {
                fs::remove_file(e.path()).map_err(|_| IO)?;
            } else {
                count += 1;
            }
        }
        if count >= 128 {
            return Err("too_many_live_previews");
        }
        let id = new_id()?;
        save(
            &pending.join(&id),
            &serde_json::to_vec(&Ticket { issued, digest }).map_err(|_| IO)?,
        )?;
        Ok(id)
    }

    pub fn verify(&self, id: &str, digest: &str) -> Result<()> {
        let path = self.dir.join("previews").join(id);
        let ticket: Ticket =
            serde_json::from_slice(&fs::read(&path).map_err(|_| "unknown_or_used_confirmation")?)
                .map_err(|_| "bad_confirmation")?;
        if !now()?
            .checked_sub(ticket.issued)
            .is_some_and(|age| age < TTL)
            || ticket.digest != digest
        {
            return Err("stale_confirmation_preview_again");
        }
        Ok(())
    }

    pub fn claim(&self, id: &str, digest: &str) -> Result<Operation> {
        self.verify(id, digest)?;
        let path = self.dir.join("previews").join(id);
        let home = self.dir.join(id);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&home)
            .map_err(|_| IO)?;
        fs::remove_file(path).map_err(|_| IO)?;
        save(&self.dir.join("epoch"), id.as_bytes())?;
        Ok(Operation {
            home,
            id: id.to_owned(),
        })
    }
}

pub struct Operation {
    home: PathBuf,
    pub id: String,
}
impl Operation {
    pub fn mark_pending(&self) -> Result<()> {
        save(
            &self.home.parent().ok_or(IO)?.join("PENDING"),
            self.id.as_bytes(),
        )
    }
    pub fn record(&self, report: &impl Serialize) -> Result<()> {
        save(
            &self.home.join("report.json"),
            &serde_json::to_vec_pretty(report).map_err(|_| IO)?,
        )
    }
    pub fn sealed(&self, name: &str, data: &[u8]) -> Result<()> {
        save(&self.home.join(name), data)
    }
    pub fn finish(&self) -> Result<()> {
        if self
            .home
            .join("recovery.age")
            .try_exists()
            .map_err(|_| IO)?
        {
            fs::remove_file(self.home.join("recovery.age")).map_err(|_| IO)?;
            sync(&self.home)?;
        }
        let parent = self.home.parent().ok_or(IO)?;
        fs::remove_file(parent.join("PENDING")).map_err(|_| IO)?;
        sync(parent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn setup() -> (tempfile::TempDir, Policy) {
        let tmp = tempfile::tempdir().unwrap();
        let policy = serde_json::from_value(
            json!({"origin":"https://mail.example.test","allowed_domains":["example.test"],
            "api_key_file":"/run/secrets/api","data_dir":tmp.path()}),
        )
        .unwrap();
        (tmp, policy)
    }

    #[test]
    fn lock_and_pending_survive_client_reconnection() {
        let (_tmp, p) = setup();
        let journal = Journal::lock(&p).unwrap();
        assert!(matches!(Journal::lock(&p), Err("writer_busy")));
        let key = journal.preview("first".into()).unwrap();
        assert!(matches!(
            journal.claim(&key, "different"),
            Err("stale_confirmation_preview_again")
        ));
        let op = journal.claim(&key, "first").unwrap();
        assert!(matches!(
            journal.claim(&key, "first"),
            Err("unknown_or_used_confirmation")
        ));
        op.mark_pending().unwrap();
        drop(journal);
        assert!(matches!(
            Journal::lock(&p),
            Err("reconcile_pending_operation_first")
        ));
    }

    #[test]
    fn expired_confirmation_and_second_confirmation_cannot_execute() {
        let (_tmp, p) = setup();
        let journal = Journal::lock(&p).unwrap();
        let id = journal.preview("first".into()).unwrap();
        let path = journal.dir.join("previews").join(&id);
        save(
            &path,
            &serde_json::to_vec(&Ticket {
                issued: now().unwrap() - TTL,
                digest: "first".into(),
            })
            .unwrap(),
        )
        .unwrap();
        assert!(matches!(
            journal.claim(&id, "first"),
            Err("stale_confirmation_preview_again")
        ));
        let ok = journal.preview("other".into()).unwrap();
        let op = journal.claim(&ok, "other").unwrap();
        op.mark_pending().unwrap();
        op.finish().unwrap();
        drop(journal);
        assert_eq!(Journal::lock(&p).unwrap().epoch, ok);
    }
}
