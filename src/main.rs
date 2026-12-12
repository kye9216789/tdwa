mod a2ui;
mod db;
mod http;
mod mcp;
mod models;

use clap::{Parser, Subcommand};
use db::TodoStore;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "tdwa",
    version,
    about = "TDWA (ToDo With Agent) — AI-agent collaborative Todo app backed by local SQLite, MCP, and A2UI v1.0"
)]
struct Cli {
    /// Path to local SQLite database file
    #[arg(
        long,
        env = "TODO_DB_PATH",
        default_value = "./data/todo.db",
        global = true
    )]
    db: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run MCP server over stdio (for Claude Desktop, Cursor, Antigravity, etc.)
    Mcp,
    /// Run HTTP server exposing Streamable HTTP MCP (/mcp), A2UI SSE/Actions (/api/a2ui/*), and optional static viewer
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 3100)]
        port: u16,
        /// Directory containing built A2UI viewer assets (e.g. ./viewer/dist)
        #[arg(long, default_value = "./viewer/dist")]
        viewer_dir: PathBuf,
        /// Seed sample projects and tickets if the database is empty
        #[arg(long, default_value_t = false)]
        seed: bool,
    },
    /// Seed sample projects and tickets if the database is empty
    Seed,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    let store = match TodoStore::open(&cli.db) {
        Ok(s) => s,
        Err(err) => {
            eprintln!(
                "[tdwa] Failed to open SQLite database '{}': {err}",
                cli.db.display()
            );
            std::process::exit(1);
        }
    };

    match cli.command {
        Commands::Mcp => {
            if let Err(err) = mcp::run_stdio_mcp(store) {
                eprintln!("[tdwa] MCP stdio error: {err}");
                std::process::exit(1);
            }
        }
        Commands::Serve {
            host,
            port,
            viewer_dir,
            seed,
        } => {
            if seed {
                match store.seed_demo_data() {
                    Ok(true) => eprintln!("[tdwa] Seeded demo projects and tickets."),
                    Ok(false) => eprintln!("[tdwa] Database already has projects; skipping seed."),
                    Err(err) => eprintln!("[tdwa] Seed warning: {err}"),
                }
            }
            if let Err(err) = http::run_http_server(store, host, port, Some(viewer_dir)).await {
                eprintln!("[tdwa] HTTP server error: {err}");
                std::process::exit(1);
            }
        }
        Commands::Seed => match store.seed_demo_data() {
            Ok(true) => println!(
                "Seeded demo projects (APP, OPS) and sample tickets into {}",
                cli.db.display()
            ),
            Ok(false) => println!(
                "Database {} already contains projects; skipped seeding.",
                cli.db.display()
            ),
            Err(err) => {
                eprintln!("Failed to seed database: {err}");
                std::process::exit(1);
            }
        },
    }
}
