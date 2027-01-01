// SPDX-License-Identifier: AGPL-3.0-only
//! Offline recipient utility. This binary has no MCP tools or server credentials.
use age::{pq::Identity, secrecy::ExposeSecret};
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    process::ExitCode,
};
use zeroize::Zeroizing;

fn create(path: &str, content: &[u8]) -> Result<(), &'static str> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "choose a new, private output path")?;
    f.write_all(content)
        .and_then(|_| f.sync_all())
        .map_err(|_| "cannot persist private output")
}

fn identity(path: &str) -> Result<Identity, &'static str> {
    let s = Zeroizing::new(fs::read_to_string(path).map_err(|_| "unreadable identity")?);
    s.lines()
        .find(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .ok_or("missing identity")?
        .trim()
        .parse()
        .map_err(|_| "invalid age identity")
}

fn run() -> Result<(), &'static str> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path] if cmd == "keygen" => {
            let k = Identity::generate();
            let text = Zeroizing::new(format!("{}\n", k.to_string().expose_secret()));
            create(path, text.as_bytes())?;
            println!("{}", k.to_public());
        }
        [cmd, path] if cmd == "public" => println!("{}", identity(path)?.to_public()),
        [cmd, path, cipher, out] if cmd == "open" => {
            let data = fs::read(cipher).map_err(|_| "unreadable delivery")?;
            let clear = Zeroizing::new(
                age::decrypt(&identity(path)?, &data).map_err(|_| "cannot decrypt delivery")?,
            );
            create(out, &clear)?;
        }
        _ => {
            return Err(
                "usage: air-mail-delivery keygen IDENTITY | public IDENTITY | open IDENTITY FILE.age NEW.json",
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("air-mail-delivery: {e}");
            ExitCode::FAILURE
        }
    }
}
