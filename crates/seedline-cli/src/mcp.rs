use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::str::FromStr;

use seedline_core::{
    ensure_gh_ready, CommandRunner, CreateProjectInput, EventType, ImportProjectInput,
    NewEventInput, ProjectStatus, SeedLineError, SeedLineService, SystemCommandRunner,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";

const JSONRPC_PARSE_ERROR: i64 = -32700;
const JSONRPC_INVALID_REQUEST: i64 = -32600;
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
const JSONRPC_INVALID_PARAMS: i64 = -32602;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

pub struct McpServer<R: CommandRunner = SystemCommandRunner> {
    service: SeedLineService,
    runner: R,
}

impl McpServer<SystemCommandRunner> {
    pub fn new(service: SeedLineService) -> Self {
        Self {
            service,
            runner: SystemCommandRunner,
        }
    }
}

impl<R: CommandRunner> McpServer<R> {
    #[cfg(test)]
    pub fn with_runner(service: SeedLineService, runner: R) -> Self {
        Self { service, runner }
    }

    pub fn serve_stdio<I: BufRead, O: Write>(
        &self,
        mut reader: I,
        mut writer: O,
    ) -> std::io::Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            let bytes = reader.read_line(&mut line)?;
            if bytes == 0 {
                break;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(response) = self.handle_line(trimmed) {
                serde_json::to_writer(&mut writer, &response)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                writer.write_all(b"\n")?;
                writer.flush()?;
            }
        }
        Ok(())
    }

    pub fn handle_line(&self, line: &str) -> Option<Value> {
        let req: JsonRpcRequest = match serde_json::from_str(line) {
            Ok(req) => req,
            Err(err) => {
                return Some(jsonrpc_error(
                    Value::Null,
                    JSONRPC_PARSE_ERROR,
                    format!("parse error: {err}"),
                ));
            }
        };

        self.handle_request(req)
    }

    fn handle_request(&self, req: JsonRpcRequest) -> Option<Value> {
        if req.jsonrpc != "2.0" {
            return Some(jsonrpc_error(
                req.id.unwrap_or(Value::Null),
                JSONRPC_INVALID_REQUEST,
                "invalid jsonrpc version; expected \"2.0\"",
            ));
        }

        // JSON-RPC notifications have no `id` and MUST NOT produce a response.
        let Some(id) = req.id else {
            return None;
        };

        match req.method.as_str() {
            "initialize" => Some(jsonrpc_result(id, self.handle_initialize(req.params))),
            "ping" => Some(jsonrpc_result(id, json!({}))),
            "tools/list" => Some(jsonrpc_result(id, json!({ "tools": tool_definitions() }))),
            "tools/call" => Some(self.handle_tools_call(id, req.params)),
            other => Some(jsonrpc_error(
                id,
                JSONRPC_METHOD_NOT_FOUND,
                format!("method not found: {other}"),
            )),
        }
    }

    fn handle_initialize(&self, params: Option<Value>) -> Value {
        let protocol_version = params
            .as_ref()
            .and_then(|p| p.get("protocolVersion"))
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(DEFAULT_PROTOCOL_VERSION);

        json!({
            "protocolVersion": protocol_version,
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "seedline",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "SeedLine MCP server for local-first project tracking, immutable .project-log/events.jsonl timelines, README/AGENT_MAP scaffolding, and user-confirmed private GitHub repo creation."
        })
    }

    fn handle_tools_call(&self, id: Value, params: Option<Value>) -> Value {
        let Some(params_val) = params else {
            return jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                "missing params for tools/call",
            );
        };

        let Some(name) = params_val.get("name").and_then(Value::as_str) else {
            return jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                "missing string field 'name' in tools/call params",
            );
        };

        let arguments = params_val
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        if !arguments.is_object() {
            return jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                "field 'arguments' must be a JSON object",
            );
        }

        if !is_known_tool(name) {
            return jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                format!("unknown tool: {name}"),
            );
        }

        match self.dispatch_tool(name, arguments) {
            Ok(payload) => {
                let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into());
                jsonrpc_result(
                    id,
                    json!({
                        "content": [{
                            "type": "text",
                            "text": text
                        }],
                        "isError": false
                    }),
                )
            }
            Err(err) => jsonrpc_result(
                id,
                json!({
                    "content": [{
                        "type": "text",
                        "text": err.to_string()
                    }],
                    "isError": true
                }),
            ),
        }
    }

    fn dispatch_tool(&self, name: &str, args: Value) -> seedline_core::Result<Value> {
        match name {
            "project_create" => self.tool_project_create(args),
            "project_import" => self.tool_project_import(args),
            "project_list" => self.tool_project_list(args),
            "project_get" => self.tool_project_get(args),
            "project_update_path" => self.tool_project_update_path(args),
            "project_set_status" => self.tool_project_set_status(args),
            "event_add" => self.tool_event_add(args),
            "github_create_repo" => self.tool_github_create_repo(args),
            other => Err(SeedLineError::InvalidInput(format!(
                "unknown tool '{other}'"
            ))),
        }
    }

    fn tool_project_create(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            name: String,
            description: String,
            path: PathBuf,
            #[serde(default)]
            github_url: Option<String>,
            #[serde(default)]
            harness: Option<String>,
            #[serde(default)]
            session: Option<String>,
            #[serde(default)]
            session_id: Option<String>,
            #[serde(default)]
            create_github: bool,
            #[serde(default = "default_true")]
            private: bool,
            #[serde(default)]
            confirmed: bool,
            #[serde(default)]
            repo_name: Option<String>,
        }

        let parsed: Args = parse_args(args)?;

        if parsed.create_github {
            if !parsed.confirmed {
                return Err(SeedLineError::ConfirmationRequired(
                    "set confirmed=true only after the user explicitly confirms creating a GitHub repository".into(),
                ));
            }
            ensure_gh_ready(&self.runner)?;
        }

        let mut created = self.service.create_project(CreateProjectInput {
            id: parsed.id,
            name: parsed.name,
            description: parsed.description,
            path: parsed.path,
            github_url: parsed.github_url,
            harness: parsed.harness,
            session: parsed.session,
            session_id: parsed.session_id,
        })?;

        let mut github_result = None;
        if parsed.create_github {
            let (updated_meta, gh_out) = self.service.create_github_repo_for_project(
                &self.runner,
                &created.project.id,
                parsed.repo_name,
                Some(created.project.description.clone()),
                parsed.private,
                false,
            )?;
            created.project = updated_meta;
            github_result = Some(gh_out);
        }

        Ok(json!({
            "project": created.project,
            "init_event": created.init_event,
            "readme_created": created.readme_created,
            "agent_map_created": created.agent_map_created,
            "github": github_result
        }))
    }

    fn tool_project_import(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            path: PathBuf,
            #[serde(default)]
            id: Option<String>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            description: Option<String>,
            #[serde(default)]
            github_url: Option<String>,
            #[serde(default)]
            harness: Option<String>,
            #[serde(default)]
            session: Option<String>,
            #[serde(default)]
            session_id: Option<String>,
        }

        let parsed: Args = parse_args(args)?;
        let out = self.service.import_project(ImportProjectInput {
            path: parsed.path,
            id: parsed.id,
            name: parsed.name,
            description: parsed.description,
            github_url: parsed.github_url,
            harness: parsed.harness,
            session: parsed.session,
            session_id: parsed.session_id,
        })?;

        Ok(serde_json::to_value(out).unwrap())
    }

    fn tool_project_list(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            status: Option<String>,
        }

        let parsed: Args = parse_args(args)?;
        let status = match parsed.status {
            Some(s) if !s.trim().is_empty() => Some(ProjectStatus::from_str(&s)?),
            _ => None,
        };
        let projects = self.service.list_projects(status)?;
        Ok(json!({ "projects": projects }))
    }

    fn tool_project_get(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
        }

        let parsed: Args = parse_args(args)?;
        let detail = self.service.show_project(&parsed.id)?;
        Ok(serde_json::to_value(detail).unwrap())
    }

    fn tool_project_update_path(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            path: PathBuf,
        }

        let parsed: Args = parse_args(args)?;
        let meta = self.service.update_project_path(&parsed.id, &parsed.path)?;
        Ok(json!({ "project": meta }))
    }

    fn tool_project_set_status(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            status: String,
        }

        let parsed: Args = parse_args(args)?;
        let status = ProjectStatus::from_str(&parsed.status)?;
        let meta = self.service.set_project_status(&parsed.id, status)?;
        Ok(json!({ "project": meta }))
    }

    fn tool_event_add(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            #[serde(rename = "type")]
            event_type: String,
            summary: String,
            harness: String,
            session: String,
            #[serde(default)]
            branch: Option<String>,
            #[serde(default)]
            parent_ids: Option<Vec<String>>,
            #[serde(default)]
            session_id: Option<String>,
            #[serde(default)]
            commit_hash: Option<String>,
            #[serde(default)]
            remote_url: Option<String>,
            #[serde(default)]
            tag: Option<String>,
            #[serde(default)]
            ref_node_id: Option<String>,
        }

        let parsed: Args = parse_args(args)?;
        let event_type = EventType::from_str(&parsed.event_type)?;
        let (project, event) = self.service.add_event(
            &parsed.id,
            NewEventInput {
                event_type,
                summary: parsed.summary,
                branch: parsed.branch,
                parent_ids: parsed.parent_ids,
                harness: parsed.harness,
                session: parsed.session,
                session_id: parsed.session_id,
                commit_hash: parsed.commit_hash,
                remote_url: parsed.remote_url,
                tag: parsed.tag,
                ref_node_id: parsed.ref_node_id,
            },
        )?;

        Ok(json!({
            "project": project,
            "event": event
        }))
    }

    fn tool_github_create_repo(&self, args: Value) -> seedline_core::Result<Value> {
        #[derive(Deserialize)]
        struct Args {
            project_id: String,
            #[serde(default)]
            repo_name: Option<String>,
            #[serde(default)]
            description: Option<String>,
            #[serde(default = "default_true")]
            private: bool,
            #[serde(default)]
            push: bool,
            #[serde(default)]
            confirmed: bool,
        }

        let parsed: Args = parse_args(args)?;
        if !parsed.confirmed {
            return Err(SeedLineError::ConfirmationRequired(
                "github_create_repo requires confirmed=true after explicit user confirmation".into(),
            ));
        }

        let (project, github) = self.service.create_github_repo_for_project(
            &self.runner,
            &parsed.project_id,
            parsed.repo_name,
            parsed.description,
            parsed.private,
            parsed.push,
        )?;

        Ok(json!({
            "project": project,
            "github": github
        }))
    }
}

fn default_true() -> bool {
    true
}

fn parse_args<T: for<'de> Deserialize<'de>>(args: Value) -> seedline_core::Result<T> {
    serde_json::from_value(args)
        .map_err(|err| SeedLineError::InvalidInput(format!("invalid tool arguments: {err}")))
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into()
        }
    })
}

fn is_known_tool(name: &str) -> bool {
    matches!(
        name,
        "project_create"
            | "project_import"
            | "project_list"
            | "project_get"
            | "project_update_path"
            | "project_set_status"
            | "event_add"
            | "github_create_repo"
    )
}

pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "project_create",
            "description": "Create a new SeedLine project, generate README.md and AGENT_MAP.md (with Quick Lookup Table), append the immutable init node, and register it in registry.json. Optionally creates a GitHub repo via `gh` (private by default) when create_github=true and confirmed=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Immutable unique project slug (ASCII letters, digits, '-' or '_')." },
                    "name": { "type": "string", "description": "Human-readable display name." },
                    "description": { "type": "string", "description": "Short one-line project summary." },
                    "path": { "type": "string", "description": "Absolute local project directory path." },
                    "github_url": { "type": "string", "description": "Optional existing GitHub repository URL." },
                    "harness": { "type": "string", "description": "Maintaining AI harness name (e.g. Antigravity, Claude Code, Codex, Cursor, Gemini CLI)." },
                    "session": { "type": "string", "description": "Human-readable session label." },
                    "session_id": { "type": "string", "description": "Optional raw session ID." },
                    "create_github": { "type": "boolean", "default": false, "description": "Whether to create a GitHub repository via local `gh` CLI." },
                    "private": { "type": "boolean", "default": true, "description": "Whether the created GitHub repo should be private (defaults to true)." },
                    "confirmed": { "type": "boolean", "default": false, "description": "Must be true when create_github=true, confirming explicit user approval." },
                    "repo_name": { "type": "string", "description": "Optional GitHub repository name (defaults to project id)." }
                },
                "required": ["id", "name", "description", "path"]
            }
        }),
        json!({
            "name": "project_import",
            "description": "Import an existing local project directory into SeedLine, preserving existing README.md/AGENT_MAP.md and appending an immutable import event.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Existing local project folder path." },
                    "id": { "type": "string", "description": "Optional explicit unique project slug." },
                    "name": { "type": "string", "description": "Optional display name." },
                    "description": { "type": "string", "description": "Optional short one-line summary." },
                    "github_url": { "type": "string", "description": "Optional linked GitHub repository URL." },
                    "harness": { "type": "string", "description": "Maintaining harness name." },
                    "session": { "type": "string", "description": "Human-readable session label." },
                    "session_id": { "type": "string", "description": "Optional raw session ID." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "project_list",
            "description": "List all registered SeedLine projects with status, event counts, and path existence check.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": {
                        "type": "string",
                        "enum": ["active", "paused", "archived"],
                        "description": "Optional filter by project status."
                    }
                }
            }
        }),
        json!({
            "name": "project_get",
            "description": "Fetch full metadata and all immutable timeline events for a registered project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Registered project ID." }
                },
                "required": ["id"]
            }
        }),
        json!({
            "name": "project_update_path",
            "description": "Update the local directory path of a registered SeedLine project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Registered project ID." },
                    "path": { "type": "string", "description": "New existing absolute local project folder path." }
                },
                "required": ["id", "path"]
            }
        }),
        json!({
            "name": "project_set_status",
            "description": "Update a project's status in registry.json and .project-log/meta.json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Registered project ID." },
                    "status": {
                        "type": "string",
                        "enum": ["active", "paused", "archived"],
                        "description": "Target project status."
                    }
                },
                "required": ["id", "status"]
            }
        }),
        json!({
            "name": "event_add",
            "description": "Append ONE concise immutable timeline node to .project-log/events.jsonl with file-lock safety. Supports branching/merging via branch and parent_ids, and corrections via type='correction' + ref_node_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Registered project ID." },
                    "type": {
                        "type": "string",
                        "enum": ["init", "feat", "fix", "opt", "doc", "push", "release", "import", "correction"],
                        "description": "Immutable event node type."
                    },
                    "summary": { "type": "string", "description": "One concise sentence describing the iteration." },
                    "harness": { "type": "string", "description": "Current AI harness name (e.g. Antigravity, Claude Code, Codex)." },
                    "session": { "type": "string", "description": "Human-readable current session label." },
                    "branch": { "type": "string", "description": "Branch label (defaults to main)." },
                    "parent_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional explicit parent event IDs (use multiple IDs for merge nodes)."
                    },
                    "session_id": { "type": "string", "description": "Optional raw session ID." },
                    "commit_hash": { "type": "string", "description": "Git commit hash (for push/release nodes)." },
                    "remote_url": { "type": "string", "description": "GitHub remote URL (for push/release nodes)." },
                    "tag": { "type": "string", "description": "Optional release/version tag." },
                    "ref_node_id": { "type": "string", "description": "Target event ID (required when type is 'correction')." }
                },
                "required": ["id", "type", "summary", "harness", "session"]
            }
        }),
        json!({
            "name": "github_create_repo",
            "description": "Create a GitHub repository for a registered SeedLine project via local `gh repo create` (defaults to --private). Requires confirmed=true after explicit user confirmation. Automatically saves github_url to registry.json and .project-log/meta.json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string", "description": "Registered project ID." },
                    "repo_name": { "type": "string", "description": "Optional repository name (defaults to project_id)." },
                    "description": { "type": "string", "description": "Optional repository description (defaults to project description)." },
                    "private": { "type": "boolean", "default": true, "description": "Create as private repository (defaults to true)." },
                    "push": { "type": "boolean", "default": false, "description": "Push existing local Git commits immediately (requires local .git and explicit user confirmation)." },
                    "confirmed": { "type": "boolean", "description": "MUST be true only after the user has explicitly confirmed creating the GitHub repository." }
                },
                "required": ["project_id", "confirmed"]
            }
        }),
    ]
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;
    use std::path::Path;
    use std::sync::Mutex;

    use seedline_core::{CommandOutput, CommandRunner, RegistryStore, SeedLineService};
    use serde_json::{json, Value};
    use tempfile::TempDir;

    use super::McpServer;

    struct MockGhRunner {
        calls: Mutex<Vec<Vec<String>>>,
        authenticated: bool,
    }

    impl MockGhRunner {
        fn ok() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                authenticated: true,
            }
        }

        fn unauthenticated() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                authenticated: false,
            }
        }
    }

    impl CommandRunner for MockGhRunner {
        fn run(
            &self,
            program: &str,
            args: &[String],
            _cwd: Option<&Path>,
        ) -> std::io::Result<CommandOutput> {
            assert_eq!(program, "gh");
            self.calls.lock().unwrap().push(args.to_vec());

            if args == ["--version"] {
                Ok(CommandOutput {
                    status_code: Some(0),
                    stdout: "gh version 2.65.0".into(),
                    stderr: String::new(),
                })
            } else if args == ["auth", "status"] {
                if self.authenticated {
                    Ok(CommandOutput {
                        status_code: Some(0),
                        stdout: "Logged in to github.com".into(),
                        stderr: String::new(),
                    })
                } else {
                    Ok(CommandOutput {
                        status_code: Some(1),
                        stdout: String::new(),
                        stderr: "not logged in".into(),
                    })
                }
            } else if args.first().map(String::as_str) == Some("repo") {
                let repo_name = args.get(2).cloned().unwrap_or_else(|| "repo".into());
                Ok(CommandOutput {
                    status_code: Some(0),
                    stdout: format!("https://github.com/mock-owner/{repo_name}\n"),
                    stderr: String::new(),
                })
            } else {
                panic!("unexpected gh command: {args:?}");
            }
        }
    }

    fn make_server(tmp: &TempDir, runner: MockGhRunner) -> McpServer<MockGhRunner> {
        let reg = tmp.path().join("appdata").join("registry.json");
        let svc = SeedLineService::new(RegistryStore::new(reg));
        McpServer::with_runner(svc, runner)
    }

    fn call_tool(server: &McpServer<MockGhRunner>, id: u64, name: &str, args: Value) -> Value {
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": args
            }
        });
        server.handle_line(&req.to_string()).unwrap()
    }

    fn parse_tool_payload(resp: &Value) -> Value {
        assert_eq!(resp["result"]["isError"], false, "unexpected tool error: {resp}");
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn mcp_protocol_handshake_errors_and_tool_listing() {
        let tmp = TempDir::new().unwrap();
        let server = make_server(&tmp, MockGhRunner::ok());

        // initialize
        let init_resp = server
            .handle_line(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": { "protocolVersion": "2024-11-05" }
                })
                .to_string(),
            )
            .unwrap();
        assert_eq!(init_resp["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "seedline");

        // notification produces no response
        assert!(server
            .handle_line(
                &json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/initialized"
                })
                .to_string()
            )
            .is_none());

        // ping
        let ping = server
            .handle_line(&json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }).to_string())
            .unwrap();
        assert_eq!(ping["result"], json!({}));

        // tools/list returns all 8 tools
        let list = server
            .handle_line(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }).to_string())
            .unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "project_create",
                "project_import",
                "project_list",
                "project_get",
                "project_update_path",
                "project_set_status",
                "event_add",
                "github_create_repo"
            ]
        );

        // parse error & unknown method & unknown tool
        let bad_json = server.handle_line("{not valid json").unwrap();
        assert_eq!(bad_json["error"]["code"], -32700);

        let unknown_method = server
            .handle_line(&json!({ "jsonrpc": "2.0", "id": 4, "method": "nope" }).to_string())
            .unwrap();
        assert_eq!(unknown_method["error"]["code"], -32601);

        let unknown_tool = call_tool(&server, 5, "missing_tool", json!({}));
        assert_eq!(unknown_tool["error"]["code"], -32602);
    }

    #[test]
    fn mcp_all_eight_tools_and_confirmation_guard() {
        let tmp = TempDir::new().unwrap();
        let server = make_server(&tmp, MockGhRunner::ok());

        let proj_dir = tmp.path().join("mcp-demo");
        let moved_dir = tmp.path().join("mcp-demo-moved");
        let import_dir = tmp.path().join("legacy-mcp");
        fs::create_dir_all(&import_dir).unwrap();

        // 1. project_create
        let created = parse_tool_payload(&call_tool(
            &server,
            1,
            "project_create",
            json!({
                "id": "mcp-demo",
                "name": "MCP Demo",
                "description": "Created via MCP",
                "path": proj_dir,
                "harness": "Claude Code",
                "session": "M2 Test"
            }),
        ));
        assert_eq!(created["project"]["id"], "mcp-demo");
        assert_eq!(created["init_event"]["id"], "ev_0001");

        // 2. event_add (branch + correction)
        let ev2 = parse_tool_payload(&call_tool(
            &server,
            2,
            "event_add",
            json!({
                "id": "mcp-demo",
                "type": "feat",
                "summary": "Wire stdio MCP server",
                "harness": "Codex",
                "session": "M2 Build",
                "branch": "main"
            }),
        ));
        assert_eq!(ev2["event"]["id"], "ev_0002");

        let ev3 = parse_tool_payload(&call_tool(
            &server,
            3,
            "event_add",
            json!({
                "id": "mcp-demo",
                "type": "correction",
                "summary": "Clarify ev_0002 includes 8 tools",
                "harness": "Codex",
                "session": "M2 Build",
                "ref_node_id": "ev_0002"
            }),
        ));
        assert_eq!(ev3["event"]["ref_node_id"], "ev_0002");

        // 3. project_set_status
        let paused = parse_tool_payload(&call_tool(
            &server,
            4,
            "project_set_status",
            json!({ "id": "mcp-demo", "status": "paused" }),
        ));
        assert_eq!(paused["project"]["status"], "paused");

        // 4. project_update_path
        fs::rename(&proj_dir, &moved_dir).unwrap();
        let moved = parse_tool_payload(&call_tool(
            &server,
            5,
            "project_update_path",
            json!({ "id": "mcp-demo", "path": moved_dir }),
        ));
        assert!(moved["project"]["path"]
            .as_str()
            .unwrap()
            .ends_with("mcp-demo-moved"));

        // 5. github_create_repo requires confirmed=true
        let unconfirmed = call_tool(
            &server,
            6,
            "github_create_repo",
            json!({ "project_id": "mcp-demo", "confirmed": false }),
        );
        assert_eq!(unconfirmed["result"]["isError"], true);
        assert!(unconfirmed["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("confirmed=true"));

        // 6. github_create_repo succeeds with mock runner and defaults to --private
        let gh_res = parse_tool_payload(&call_tool(
            &server,
            7,
            "github_create_repo",
            json!({ "project_id": "mcp-demo", "confirmed": true }),
        ));
        assert_eq!(gh_res["github"]["private"], true);
        assert_eq!(
            gh_res["project"]["github_url"],
            "https://github.com/mock-owner/mcp-demo"
        );

        // 7. project_import
        let imported = parse_tool_payload(&call_tool(
            &server,
            8,
            "project_import",
            json!({ "path": import_dir, "harness": "Cursor", "session": "Import" }),
        ));
        assert_eq!(imported["project"]["id"], "legacy-mcp");

        // 8. project_list & project_get
        let listed = parse_tool_payload(&call_tool(&server, 9, "project_list", json!({})));
        assert_eq!(listed["projects"].as_array().unwrap().len(), 2);

        let detail = parse_tool_payload(&call_tool(
            &server,
            10,
            "project_get",
            json!({ "id": "mcp-demo" }),
        ));
        assert_eq!(detail["events"].as_array().unwrap().len(), 3);
        assert_eq!(
            detail["project"]["github_url"],
            "https://github.com/mock-owner/mcp-demo"
        );
    }

    #[test]
    fn mcp_stdio_stream_and_unauthenticated_gh_guard() {
        let tmp = TempDir::new().unwrap();
        let server = make_server(&tmp, MockGhRunner::unauthenticated());
        let proj_dir = tmp.path().join("unauth-proj");

        let input = format!(
            "{}\n{}\n{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "project_create",
                    "arguments": {
                        "id": "unauth-proj",
                        "name": "Unauth Proj",
                        "description": "Should fail before creating when gh unauthenticated",
                        "path": proj_dir,
                        "create_github": true,
                        "confirmed": true
                    }
                }
            })
        );

        let mut out = Vec::new();
        server
            .serve_stdio(Cursor::new(input.as_bytes()), &mut out)
            .unwrap();

        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        // Notification must not produce an output line -> exactly 2 responses
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[1]["id"], 2);
        assert_eq!(lines[1]["result"]["isError"], true);
        assert!(lines[1]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("gh auth login"));
    }
}

