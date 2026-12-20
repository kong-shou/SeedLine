mod mcp;

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use seedline_core::{
    ensure_gh_ready, CreateProjectInput, EventType, ImportProjectInput, NewEventInput,
    ProjectStatus, RegistryStore, SeedLineError, SeedLineService, SystemCommandRunner,
};

use crate::mcp::McpServer;

#[derive(Debug, Parser)]
#[command(
    name = "seedline",
    version,
    about = "SeedLine — ultra-lightweight project timeline & multi-harness agent tracker"
)]
struct Cli {
    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    json: bool,

    /// Override registry.json path (defaults to %APPDATA%\\SeedLine\\registry.json)
    #[arg(long, global = true, value_name = "FILE")]
    registry: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Manage registered SeedLine projects
    Project {
        #[command(subcommand)]
        command: ProjectCommands,
    },
    /// Append and manage immutable timeline events
    Event {
        #[command(subcommand)]
        command: EventCommands,
    },
    /// Run the built-in stdio MCP server (JSON-RPC 2.0)
    Mcp,
    /// Launch the native Win32 + Direct2D edge pill bar desktop app
    Ui {
        /// Start with the drawer expanded instead of collapsed to the edge pill bar
        #[arg(long)]
        expanded: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ProjectCommands {
    /// Create a new project, generate README.md & AGENT_MAP.md, and log the init node
    Create(CreateProjectArgs),
    /// Import an existing local project directory into SeedLine
    Import(ImportProjectArgs),
    /// List registered projects
    List(ListProjectsArgs),
    /// Show project metadata and immutable timeline events
    Show {
        /// Unique project ID
        id: String,
    },
    /// Update the local folder path of a registered project
    UpdatePath {
        /// Unique project ID
        id: String,
        /// New local project directory path
        #[arg(long, value_name = "DIR")]
        path: PathBuf,
    },
    /// Update a project's status (active | paused | archived)
    SetStatus {
        /// Unique project ID
        id: String,
        /// New status: active, paused, or archived
        status: ProjectStatus,
    },
}

#[derive(Debug, Args)]
struct CreateProjectArgs {
    /// Immutable unique project slug (e.g. lumen-skip)
    #[arg(long)]
    id: String,

    /// Display name
    #[arg(long)]
    name: String,

    /// Short one-line project summary
    #[arg(long = "desc")]
    description: String,

    /// Target local project directory
    #[arg(long, value_name = "DIR")]
    path: PathBuf,

    /// Linked GitHub repository URL (optional)
    #[arg(long)]
    github_url: Option<String>,

    /// Maintaining harness name (default: CLI)
    #[arg(long)]
    harness: Option<String>,

    /// Human-readable session label (default: "Project Init")
    #[arg(long)]
    session: Option<String>,

    /// Optional raw session ID
    #[arg(long)]
    session_id: Option<String>,

    /// Create a GitHub repository via local `gh` CLI (private by default)
    #[arg(long)]
    create_github: bool,

    /// Create GitHub repository as private (default when --create-github is set)
    #[arg(long, conflicts_with = "public")]
    private: bool,

    /// Create GitHub repository as public instead of private
    #[arg(long, conflicts_with = "private")]
    public: bool,
}

#[derive(Debug, Args)]
struct ImportProjectArgs {
    /// Existing local project directory
    #[arg(long, value_name = "DIR")]
    path: PathBuf,

    /// Optional explicit project ID (defaults to existing meta.json or slugified folder name)
    #[arg(long)]
    id: Option<String>,

    /// Optional display name (defaults to existing meta.json or folder name)
    #[arg(long)]
    name: Option<String>,

    /// Optional one-line project summary
    #[arg(long = "desc")]
    description: Option<String>,

    /// Optional GitHub repository URL
    #[arg(long)]
    github_url: Option<String>,

    /// Maintaining harness name (default: CLI)
    #[arg(long)]
    harness: Option<String>,

    /// Human-readable session label (default: "Project Import")
    #[arg(long)]
    session: Option<String>,

    /// Optional raw session ID
    #[arg(long)]
    session_id: Option<String>,
}

#[derive(Debug, Args)]
struct ListProjectsArgs {
    /// Filter projects by status (active | paused | archived)
    #[arg(long)]
    status: Option<ProjectStatus>,
}

#[derive(Debug, Subcommand)]
enum EventCommands {
    /// Append one immutable node to a project's .project-log/events.jsonl
    Add(AddEventArgs),
}

#[derive(Debug, Args)]
struct AddEventArgs {
    /// Registered project ID
    id: String,

    /// Event type: init | feat | fix | opt | doc | push | release | import | correction
    #[arg(long = "type")]
    event_type: EventType,

    /// Concise one-sentence summary of the change
    #[arg(long)]
    summary: String,

    /// Maintaining harness name (e.g. Antigravity, Claude Code, Codex)
    #[arg(long)]
    harness: String,

    /// Human-readable session label
    #[arg(long)]
    session: String,

    /// Optional raw session ID
    #[arg(long)]
    session_id: Option<String>,

    /// Branch label (default: main)
    #[arg(long)]
    branch: Option<String>,

    /// Explicit parent node ID(s); repeat --parent for merge nodes
    #[arg(long = "parent", value_name = "EVENT_ID")]
    parents: Vec<String>,

    /// Git commit hash (typically for push / release)
    #[arg(long = "commit")]
    commit_hash: Option<String>,

    /// Remote repository URL (typically for push / release)
    #[arg(long)]
    remote_url: Option<String>,

    /// Optional release / version tag
    #[arg(long)]
    tag: Option<String>,

    /// Referenced node ID (required for --type correction)
    #[arg(long = "ref-node", alias = "ref", value_name = "EVENT_ID")]
    ref_node_id: Option<String>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn build_service(registry: Option<PathBuf>) -> seedline_core::Result<SeedLineService> {
    match registry {
        Some(path) => Ok(SeedLineService::new(RegistryStore::new(path))),
        None => SeedLineService::open_default(),
    }
}

fn run(cli: Cli) -> seedline_core::Result<ExitCode> {
    match cli.command {
        None => {
            let service = build_service(cli.registry)?;
            seedline_ui::run_ui(service, false)?;
            Ok(ExitCode::SUCCESS)
        }
        Some(Commands::Mcp) => {
            let service = build_service(cli.registry)?;
            let server = McpServer::new(service);
            let stdin = io::stdin();
            let stdout = io::stdout();
            server
                .serve_stdio(stdin.lock(), stdout.lock())
                .map_err(|e| SeedLineError::io("stdio", e))?;
            Ok(ExitCode::SUCCESS)
        }
        Some(Commands::Ui { expanded }) => {
            let service = build_service(cli.registry)?;
            seedline_ui::run_ui(service, expanded)?;
            Ok(ExitCode::SUCCESS)
        }
        Some(Commands::Project { command }) => {
            let service = build_service(cli.registry)?;
            handle_project(service, command, cli.json)?;
            Ok(ExitCode::SUCCESS)
        }
        Some(Commands::Event { command }) => {
            let service = build_service(cli.registry)?;
            handle_event(service, command, cli.json)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn handle_project(
    service: SeedLineService,
    command: ProjectCommands,
    as_json: bool,
) -> seedline_core::Result<()> {
    match command {
        ProjectCommands::Create(args) => {
            let github_requested = args.create_github;
            let is_private = !args.public;
            let _explicit_private = args.private;
            let runner = SystemCommandRunner;

            if github_requested {
                ensure_gh_ready(&runner)?;
            }

            let mut output = service.create_project(CreateProjectInput {
                id: args.id,
                name: args.name,
                description: args.description,
                path: args.path,
                github_url: args.github_url,
                harness: args.harness,
                session: args.session,
                session_id: args.session_id,
            })?;

            let mut github_result = None;
            if github_requested {
                let (updated_meta, gh_out) = service.create_github_repo_for_project(
                    &runner,
                    &output.project.id,
                    None,
                    Some(output.project.description.clone()),
                    is_private,
                    false,
                )?;
                output.project = updated_meta;
                github_result = Some(gh_out);
            }

            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "project": output.project,
                        "init_event": output.init_event,
                        "readme_created": output.readme_created,
                        "agent_map_created": output.agent_map_created,
                        "github": github_result,
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Created project '{}' ({}) at {}",
                    output.project.id, output.project.name, output.project.path
                );
                println!(
                    "  Seed event: {} [{}] {}",
                    output.init_event.id, output.init_event.event_type, output.init_event.summary
                );
                println!(
                    "  Docs: README.md ({}), AGENT_MAP.md ({})",
                    if output.readme_created { "created" } else { "preserved" },
                    if output.agent_map_created { "created" } else { "preserved" }
                );
                if let Some(ref gh) = github_result {
                    println!(
                        "  GitHub: {} ({})",
                        gh.github_url,
                        if gh.private { "private" } else { "public" }
                    );
                }
            }
        }
        ProjectCommands::Import(args) => {
            let output = service.import_project(ImportProjectInput {
                path: args.path,
                id: args.id,
                name: args.name,
                description: args.description,
                github_url: args.github_url,
                harness: args.harness,
                session: args.session,
                session_id: args.session_id,
            })?;

            if as_json {
                println!("{}", serde_json::to_string_pretty(&output).unwrap());
            } else {
                println!(
                    "Imported project '{}' ({}) from {}",
                    output.project.id, output.project.name, output.project.path
                );
                println!(
                    "  Event: {} [{}] (existing events: {})",
                    output.import_event.id, output.import_event.event_type, output.existing_event_count
                );
                println!(
                    "  Docs: README.md ({}), AGENT_MAP.md ({})",
                    if output.readme_created { "created" } else { "preserved" },
                    if output.agent_map_created { "created" } else { "preserved" }
                );
            }
        }
        ProjectCommands::List(args) => {
            let projects = service.list_projects(args.status)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&projects).unwrap());
            } else if projects.is_empty() {
                println!("No projects registered.");
            } else {
                for item in projects {
                    let missing = if item.path_exists { "" } else { " [PATH MISSING]" };
                    println!(
                        "{} | {} | {} | nodes={} | {} ({}) | {}{}",
                        item.project.id,
                        item.project.status,
                        item.project.name,
                        item.event_count,
                        item.project.last_harness,
                        item.project.last_session,
                        item.project.path,
                        missing
                    );
                }
            }
        }
        ProjectCommands::Show { id } => {
            let detail = service.show_project(&id)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&detail).unwrap());
            } else {
                let p = &detail.project;
                println!("Project: {} ({})", p.name, p.id);
                println!("  Status:      {}", p.status);
                println!("  Description: {}", p.description);
                println!(
                    "  Path:        {}{}",
                    p.path,
                    if detail.path_exists { "" } else { " [MISSING]" }
                );
                if let Some(ref url) = p.github_url {
                    println!("  GitHub:      {url}");
                }
                println!("  Created:     {}", p.created_at);
                println!("  Updated:     {}", p.updated_at);
                println!("  Maintainer:  {} / {}", p.last_harness, p.last_session);
                println!("  Timeline ({} nodes):", detail.events.len());
                for ev in &detail.events {
                    let parents = if ev.parent_ids.is_empty() {
                        "root".to_string()
                    } else {
                        ev.parent_ids.join(",")
                    };
                    let extra = match &ev.ref_node_id {
                        Some(ref_id) => format!(" ref={ref_id}"),
                        None => String::new(),
                    };
                    println!(
                        "    #{} {} [{}] ({} <- {}){} — {} ({} / {})",
                        ev.seq,
                        ev.id,
                        ev.event_type,
                        ev.branch,
                        parents,
                        extra,
                        ev.summary,
                        ev.harness,
                        ev.session
                    );
                }
            }
        }
        ProjectCommands::UpdatePath { id, path } => {
            let meta = service.update_project_path(&id, &path)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&meta).unwrap());
            } else {
                println!("Updated path for '{}': {}", meta.id, meta.path);
            }
        }
        ProjectCommands::SetStatus { id, status } => {
            let meta = service.set_project_status(&id, status)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&meta).unwrap());
            } else {
                println!("Updated status for '{}': {}", meta.id, meta.status);
            }
        }
    }
    Ok(())
}

fn handle_event(
    service: SeedLineService,
    command: EventCommands,
    as_json: bool,
) -> seedline_core::Result<()> {
    match command {
        EventCommands::Add(args) => {
            let parent_ids = if args.parents.is_empty() {
                None
            } else {
                Some(args.parents)
            };

            let (meta, event) = service.add_event(
                &args.id,
                NewEventInput {
                    event_type: args.event_type,
                    summary: args.summary,
                    branch: args.branch,
                    parent_ids,
                    harness: args.harness,
                    session: args.session,
                    session_id: args.session_id,
                    commit_hash: args.commit_hash,
                    remote_url: args.remote_url,
                    tag: args.tag,
                    ref_node_id: args.ref_node_id,
                },
            )?;

            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "project": meta,
                        "event": event,
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Appended {} (#{}) [{}] on '{}' to '{}': {}",
                    event.id, event.seq, event.event_type, event.branch, meta.id, event.summary
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_without_subcommand_defaults_to_none_for_ui_launch() {
        let cli = Cli::try_parse_from(["seedline"]).unwrap();
        assert!(cli.command.is_none());

        let cli_reg = Cli::try_parse_from(["seedline", "--registry", "custom.json"]).unwrap();
        assert!(cli_reg.command.is_none());
        assert_eq!(cli_reg.registry, Some(PathBuf::from("custom.json")));
    }

    #[test]
    fn cli_explicit_subcommands_and_help_parse_unchanged() {
        let ui = Cli::try_parse_from(["seedline", "ui", "--expanded"]).unwrap();
        assert!(matches!(ui.command, Some(Commands::Ui { expanded: true })));

        let mcp = Cli::try_parse_from(["seedline", "mcp"]).unwrap();
        assert!(matches!(mcp.command, Some(Commands::Mcp)));

        let list = Cli::try_parse_from(["seedline", "project", "list"]).unwrap();
        assert!(matches!(
            list.command,
            Some(Commands::Project {
                command: ProjectCommands::List(_)
            })
        ));

        let help_err = Cli::try_parse_from(["seedline", "--help"]).unwrap_err();
        assert_eq!(help_err.kind(), clap::error::ErrorKind::DisplayHelp);
    }
}
