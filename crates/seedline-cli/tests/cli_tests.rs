use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;
use tempfile::TempDir;

fn seedline_cmd(registry: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_seedline"));
    cmd.arg("--registry").arg(registry);
    cmd
}

#[test]
fn cli_full_project_and_event_lifecycle() {
    let tmp = TempDir::new().unwrap();
    let registry = tmp.path().join("SeedLine").join("registry.json");
    let proj_dir = tmp.path().join("demo-app");
    let moved_dir = tmp.path().join("demo-app-moved");

    // 1. project create
    let create_out = seedline_cmd(&registry)
        .args([
            "--json",
            "project",
            "create",
            "--id",
            "demo-app",
            "--name",
            "Demo App",
            "--desc",
            "CLI end-to-end test project",
            "--path",
            proj_dir.to_str().unwrap(),
            "--harness",
            "Antigravity",
            "--session",
            "CLI E2E",
        ])
        .output()
        .unwrap();
    assert!(
        create_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&create_out.stderr)
    );
    let created: Value = serde_json::from_slice(&create_out.stdout).unwrap();
    assert_eq!(created["project"]["id"], "demo-app");
    assert_eq!(created["init_event"]["id"], "ev_0001");

    // 2. event add (linear feat + branch + merge + correction)
    let feat_out = seedline_cmd(&registry)
        .args([
            "--json",
            "event",
            "add",
            "demo-app",
            "--type",
            "feat",
            "--summary",
            "Implement CLI commands",
            "--harness",
            "Codex",
            "--session",
            "M1 Build",
        ])
        .output()
        .unwrap();
    assert!(feat_out.status.success());

    let branch_out = seedline_cmd(&registry)
        .args([
            "--json",
            "event",
            "add",
            "demo-app",
            "--type",
            "opt",
            "--summary",
            "Experiment with branch layout",
            "--harness",
            "Cursor",
            "--session",
            "Branch Test",
            "--branch",
            "exp-ui",
            "--parent",
            "ev_0001",
        ])
        .output()
        .unwrap();
    assert!(branch_out.status.success());

    let merge_out = seedline_cmd(&registry)
        .args([
            "--json",
            "event",
            "add",
            "demo-app",
            "--type",
            "push",
            "--summary",
            "Merge branch and push",
            "--harness",
            "Claude Code",
            "--session",
            "Merge",
            "--branch",
            "main",
            "--parent",
            "ev_0002",
            "--parent",
            "ev_0003",
            "--commit",
            "deadbeef",
            "--tag",
            "v0.1.0",
        ])
        .output()
        .unwrap();
    assert!(merge_out.status.success());

    let corr_out = seedline_cmd(&registry)
        .args([
            "--json",
            "event",
            "add",
            "demo-app",
            "--type",
            "correction",
            "--summary",
            "Clarify ev_0002 scope",
            "--harness",
            "Gemini CLI",
            "--session",
            "Audit",
            "--ref-node",
            "ev_0002",
        ])
        .output()
        .unwrap();
    assert!(corr_out.status.success());

    // 3. project set-status & list --status
    let status_out = seedline_cmd(&registry)
        .args(["project", "set-status", "demo-app", "paused"])
        .output()
        .unwrap();
    assert!(status_out.status.success());

    let list_paused = seedline_cmd(&registry)
        .args(["--json", "project", "list", "--status", "paused"])
        .output()
        .unwrap();
    assert!(list_paused.status.success());
    let paused_json: Value = serde_json::from_slice(&list_paused.stdout).unwrap();
    assert_eq!(paused_json.as_array().unwrap().len(), 1);
    assert_eq!(paused_json[0]["event_count"], 5);

    // 4. project update-path
    fs::rename(&proj_dir, &moved_dir).unwrap();
    let move_out = seedline_cmd(&registry)
        .args([
            "project",
            "update-path",
            "demo-app",
            "--path",
            moved_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(move_out.status.success());

    // 5. project show
    let show_out = seedline_cmd(&registry)
        .args(["--json", "project", "show", "demo-app"])
        .output()
        .unwrap();
    assert!(show_out.status.success());
    let detail: Value = serde_json::from_slice(&show_out.stdout).unwrap();
    assert_eq!(detail["events"].as_array().unwrap().len(), 5);
    assert_eq!(detail["events"][3]["parent_ids"], serde_json::json!(["ev_0002", "ev_0003"]));
    assert_eq!(detail["events"][4]["ref_node_id"], "ev_0002");

    // 6. project import
    let import_dir = tmp.path().join("legacy-repo");
    fs::create_dir_all(&import_dir).unwrap();
    let import_out = seedline_cmd(&registry)
        .args([
            "--json",
            "project",
            "import",
            "--path",
            import_dir.to_str().unwrap(),
            "--name",
            "Legacy Repo",
        ])
        .output()
        .unwrap();
    assert!(import_out.status.success());
    let imported: Value = serde_json::from_slice(&import_out.stdout).unwrap();
    assert_eq!(imported["project"]["id"], "legacy-repo");
    assert_eq!(imported["import_event"]["type"], "import");

    // 7. ui subcommand is wired and exposes --expanded in help
    let ui_help = seedline_cmd(&registry).args(["ui", "--help"]).output().unwrap();
    assert!(ui_help.status.success());
    let help_text = String::from_utf8_lossy(&ui_help.stdout);
    assert!(help_text.contains("--expanded"));
}

#[test]
fn cli_mcp_stdio_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let registry = tmp.path().join("SeedLine").join("registry.json");
    let proj_dir = tmp.path().join("stdio-proj");

    let mut child = seedline_cmd(&registry)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    {
        let stdin = child.stdin.as_mut().unwrap();
        let messages = [
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": "2024-11-05" }
            }),
            serde_json::json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }),
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list"
            }),
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "project_create",
                    "arguments": {
                        "id": "stdio-proj",
                        "name": "Stdio Proj",
                        "description": "Created over real stdio pipe",
                        "path": proj_dir,
                        "harness": "Antigravity",
                        "session": "Stdio E2E"
                    }
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "project_get",
                    "arguments": { "id": "stdio-proj" }
                }
            }),
        ];

        for msg in messages {
            writeln!(stdin, "{msg}").unwrap();
        }
    }

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 4);
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "seedline");
    assert_eq!(responses[1]["result"]["tools"].as_array().unwrap().len(), 8);
    assert_eq!(responses[2]["result"]["isError"], false);

    let detail: Value =
        serde_json::from_str(responses[3]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap();
    assert_eq!(detail["project"]["id"], "stdio-proj");
    assert_eq!(detail["events"].as_array().unwrap().len(), 1);
}
