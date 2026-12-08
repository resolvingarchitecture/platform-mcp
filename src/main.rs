//! `vitruvai-mcp` (the `platform-mcp` crate): one MCP connector for the whole product line. Stdio toward the agent; authenticated HTTPS toward each app.

mod host;
mod platform_tools;

use anyhow::Result;
use clap::{Parser, Subcommand};
use meridian_mcp::{backend::Backend, config::Config, contexts::Choices, install, store::Store, tools::MeridianTools};
use rickover_mcp::RickoverTools;
use rmcp::{ServiceExt, transport::stdio};

/// The name the agents' configuration files list this connector under.
const SERVER_NAME: &str = "vitruvai-mcp";

#[derive(Parser)]
#[command(name = "vitruvai-mcp", version, about = "One connector for the platform, Meridian and Rickover (MCP server and CLI)")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the MCP server on stdio (the default).
    Serve,
    /// Add this connector to the MCP configuration of the coding agents found on this machine (Claude Code, Claude Desktop,
    /// Cursor, VS Code). Only the `vitruvai-mcp` entry is changed; the original file is saved once.
    Install {
        /// Set up only this agent: claude-code, claude-desktop, cursor or vscode.
        #[arg(long)]
        agent: Option<String>,
        /// Say what would change and change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Take the connector out of the agents' configuration instead.
        #[arg(long)]
        remove: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cli::parse().command.unwrap_or(Command::Serve) {
        Command::Serve => serve().await,
        Command::Install { agent, dry_run, remove } => {
            let command = std::env::current_exe()?.canonicalize()?;
            let reports = install::run_as(SERVER_NAME, &install::Env::current()?, &command, agent.as_deref(), remove, dry_run)?;
            print!("{}", install::describe_as("VitruvAI", &reports, remove, dry_run));
            Ok(())
        }
    }
}

/// The key file `meridian-mcp-prod.sh` reads (`MERIDIAN_API_KEY_FILE` overrides it), so the key need not sit in an agent's config.
fn key_from_file() -> Option<String> {
    let path = std::env::var_os("MERIDIAN_API_KEY_FILE")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config/meridian/api-key")))?;
    std::fs::read_to_string(path).ok().map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
}

/// The key the user's account issued: the platform's own variable, else Meridian's (or its key file), else the one `meridian_setup` saved.
fn api_key(config: &Config, store: &Store) -> Option<String> {
    ["PLATFORM_API_KEY", "MERIDIAN_API_KEY"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|k| !k.trim().is_empty()))
        .or_else(|| config.api_key.clone())
        .or_else(|| store.load().ok().and_then(|account| account.api_key))
}

async fn serve() -> Result<()> {
    let mut config = Config::from_env()?;
    if config.api_key.is_none() {
        config.api_key = key_from_file();
    }
    let store = Store::open(&config.api_url);
    let key = api_key(&config, &store);
    let platform_url = std::env::var("PLATFORM_API_URL").unwrap_or_else(|_| platform_tools::DEFAULT_API_URL.to_string());
    let rickover_url = std::env::var("RICKOVER_API_URL").unwrap_or_else(|_| rickover_mcp::DEFAULT_API_URL.to_string());

    let host = host::Host {
        platform: platform_tools::PlatformTools::new(platform_url, key.clone(), Choices::open()),
        rickover: RickoverTools::new(rickover_url, key),
        meridian: MeridianTools::new(Backend::new(config)?, store),
    };
    host.serve(stdio()).await?.waiting().await?;
    Ok(())
}
