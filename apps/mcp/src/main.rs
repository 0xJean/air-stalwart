// SPDX-License-Identifier: AGPL-3.0-only
mod apply;
mod credentials;
mod input;
mod jmap;
mod journal;
#[cfg(target_os = "macos")]
mod macos;
mod plan;
mod policy;

use crate::{
    input::{Create, Disable, List, Quota, Reset},
    policy::{Action, Policy},
};
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use serde_json::{Value, json};
use std::{env, path::Path, process::ExitCode, sync::Arc};

type Result<T, E = &'static str> = std::result::Result<T, E>;

#[derive(Clone)]
struct Air {
    policy: Arc<Policy>,
    tool_router: ToolRouter<Self>,
}

fn reply(result: Result<Value>) -> CallToolResult {
    match result {
        Err(code) => CallToolResult::structured_error(json!({"error":code})),
        Ok(v)
            if v["pending"] == true
                || v["interruption"].is_string()
                || v["totals"]["failed"].as_u64().unwrap_or(0) > 0 =>
        {
            CallToolResult::structured_error(v)
        }
        Ok(v) => CallToolResult::structured(v),
    }
}

#[tool_router]
impl Air {
    #[tool(
        description = "List ordinary, manageable mailboxes on one allowed domain. No messages or credentials are returned.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn list_mailboxes(&self, Parameters(input): Parameters<List>) -> CallToolResult {
        reply(
            async {
                self.policy.domain(&input.domain)?;
                let client = jmap::Jmap::connect(&self.policy).await?;
                let dir = plan::Directory::read(&client, &input.domain).await?;
                dir.list(&self.policy, &client.owner, &input)
            }
            .await,
        )
    }

    #[tool(
        description = "Preview the creation of ordinary mailboxes. Supply names OR a numbered series. Existing users are skipped. Only repeat with confirm after approval. Passwords go to the configured age recipient.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn create_mailboxes(&self, Parameters(input): Parameters<Create>) -> CallToolResult {
        match input.expand(&self.policy) {
            Ok(change) => reply(apply::run(&self.policy, change).await),
            Err(code) => reply(Err(code)),
        }
    }

    #[tool(
        description = "Preview per-mailbox disk quota in MiB. Never reduce below current usage. Repeat with confirm only after approval.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn update_quota(&self, Parameters(input): Parameters<Quota>) -> CallToolResult {
        reply(apply::run(&self.policy, input.into()).await)
    }

    #[tool(
        description = "Preview rotation of one local password. OAuth sessions will be invalidated. Repeat with confirm only after approval. Secret delivered as encrypted file.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn reset_password(&self, Parameters(input): Parameters<Reset>) -> CallToolResult {
        reply(apply::run(&self.policy, input.into()).await)
    }

    #[tool(
        description = "Preview suspension without deletion. Blocks sign-in, sending and receipt. Inbound mail will bounce. Repeat with confirm only after approval.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn disable_mailboxes(&self, Parameters(input): Parameters<Disable>) -> CallToolResult {
        reply(apply::run(&self.policy, input.into()).await)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Air {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")))
            .with_instructions("Preview each write first. Show targets and consequences and obtain operator approval before confirming. Never retry an uncertain operation. Do not request passwords or private keys.")
    }
}

async fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (config, check) = match args.as_slice() {
        [flag, path] if flag == "--config" => (path, false),
        [flag, path, arg] if flag == "--config" && arg == "--check" => (path, true),
        #[cfg(target_os = "macos")]
        [flag, path, arg] if flag == "--config" && arg == "--import-keychain" => {
            return credentials::import(&Policy::load(Path::new(path))?);
        }
        [arg] if arg == "--version" => {
            println!("air-mail-mcp {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [arg] if arg == "--help" => {
            println!("air-mail-mcp --config <file> [--check]");
            #[cfg(target_os = "macos")]
            println!("air-mail-mcp --config <file> --import-keychain  (read key from a pipe)");
            return Ok(());
        }
        _ => return Err("usage: air-mail-mcp --config <file> [--check]"),
    };
    let p = Policy::load(Path::new(config))?;
    if check {
        let client = jmap::Jmap::connect(&p).await?;
        for name in &p.allowed_domains {
            plan::Directory::read(&client, name).await?;
        }
        println!(
            "{}",
            json!({"connected":true,"domains_checked":p.allowed_domains.len(),"write_tools":p.allowed_actions,"max_set":client.max_set,"writes_tested":false})
        );
        return Ok(());
    }
    let mut router = Air::tool_router();
    for a in Action::ALL {
        if !p.allowed_actions.contains(&a) {
            router.remove_route(a.tool());
        }
    }
    let service = Air {
        policy: Arc::new(p),
        tool_router: router,
    }
    .serve(rmcp::transport::stdio())
    .await
    .map_err(|_| "mcp_startup")?;
    service.waiting().await.map_err(|_| "mcp_transport")?;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => {
            eprintln!("air-mail-mcp: {code}");
            ExitCode::FAILURE
        }
    }
}
