use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;

use crate::error::SeedLineError;
use crate::event_store::{append_event, events_file_path, lock_file_path, read_events, NewEventInput};
use crate::lock::FileLock;
use crate::models::{DockEdge, EventType, ProjectStatus, ThemeMode, UiPreferences};
use crate::registry::RegistryStore;
use crate::service::{
    slugify_id, validate_project_id, CreateProjectInput, ImportProjectInput, SeedLineService,
};
use crate::templates::{AGENT_MAP_FILE, README_FILE};

fn test_service(dir: &TempDir) -> SeedLineService {
    let reg_path = dir.path().join("appdata").join("registry.json");
    SeedLineService::new(RegistryStore::new(reg_path))
}

#[test]
fn create_project_generates_docs_init_event_and_registry() {
    let tmp = TempDir::new().unwrap();
    let svc = test_service(&tmp);
    let proj_dir = tmp.path().join("lumen-skip");

    let out = svc
        .create_project(CreateProjectInput {
            id: "lumen-skip".into(),
            name: "Lumen Skip".into(),
            description: "Lightweight Rust dialogue auto-skipper".into(),
            path: proj_dir.clone(),
            github_url: Some("https://github.com/example/lumen-skip".into()),
            harness: Some("Antigravity".into()),
            session: Some("Initial Architecture".into()),
            session_id: Some("sess-01".into()),
        })
        .unwrap();

    assert_eq!(out.project.id, "lumen-skip");
    assert_eq!(out.project.status, ProjectStatus::Active);
    assert_eq!(out.project.last_harness, "Antigravity");
    assert_eq!(out.project.last_session, "Initial Architecture");
    assert_eq!(out.project.last_session_id.as_deref(), Some("sess-01"));
    assert_eq!(out.init_event.id, "ev_0001");
    assert_eq!(out.init_event.seq, 1);
    assert_eq!(out.init_event.event_type, EventType::Init);
    assert_eq!(out.init_event.branch, "main");
    assert!(out.init_event.parent_ids.is_empty());
    assert!(out.readme_created);
    assert!(out.agent_map_created);

    // Check README.md & AGENT_MAP.md contents
    let readme = fs::read_to_string(proj_dir.join(README_FILE)).unwrap();
    assert!(readme.contains("# Lumen Skip"));
    assert!(readme.contains("Lightweight Rust dialogue auto-skipper"));

    let agent_map = fs::read_to_string(proj_dir.join(AGENT_MAP_FILE)).unwrap();
    assert!(agent_map.contains("## Quick Lookup Table"));
    assert!(agent_map.contains("| Feature / Module | File Path | Key Function / Entry | One-Line Summary |"));
    let table_pos = agent_map.find("## Quick Lookup Table").unwrap();
    let deps_pos = agent_map.find("## Module Dependencies").unwrap();
    assert!(table_pos < deps_pos, "Quick Lookup Table must appear at the top");

    // Check registry persistence
    let listed = svc.list_projects(None).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].event_count, 1);
    assert!(listed[0].path_exists);
}

#[test]
fn import_project_preserves_existing_docs_and_derives_id() {
    let tmp = TempDir::new().unwrap();
    let svc = test_service(&tmp);
    let proj_dir = tmp.path().join("My Legacy App");
    fs::create_dir_all(&proj_dir).unwrap();
    fs::write(proj_dir.join(README_FILE), "# Existing README\nDo not overwrite.\n").unwrap();

    let out = svc
        .import_project(ImportProjectInput {
            path: proj_dir.clone(),
            id: None,
            name: None,
            description: None,
            github_url: None,
            harness: Some("Claude Code".into()),
            session: Some("Onboard Repo".into()),
            session_id: None,
        })
        .unwrap();

    assert_eq!(out.project.id, "my-legacy-app");
    assert_eq!(out.project.name, "My Legacy App");
    assert!(!out.readme_created, "existing README.md must be preserved");
    assert!(out.agent_map_created, "missing AGENT_MAP.md should be generated");
    assert_eq!(out.import_event.event_type, EventType::Import);
    assert!(out.import_event.parent_ids.is_empty());

    let readme = fs::read_to_string(proj_dir.join(README_FILE)).unwrap();
    assert_eq!(readme, "# Existing README\nDo not overwrite.\n");
}

#[test]
fn branching_merge_and_correction_events_are_strictly_append_only() {
    let tmp = TempDir::new().unwrap();
    let svc = test_service(&tmp);
    let proj_dir = tmp.path().join("seedline-demo");

    svc.create_project(CreateProjectInput {
        id: "seedline-demo".into(),
        name: "SeedLine Demo".into(),
        description: "DAG timeline test".into(),
        path: proj_dir.clone(),
        github_url: None,
        harness: Some("Antigravity".into()),
        session: Some("Kickoff".into()),
        session_id: None,
    })
    .unwrap();

    // Linear feat on main (auto-links to ev_0001)
    let (_, ev2) = svc
        .add_event(
            "seedline-demo",
            NewEventInput {
                event_type: EventType::Feat,
                summary: "Add core JSONL store".into(),
                branch: None,
                parent_ids: None,
                harness: "Codex".into(),
                session: "Core Layer".into(),
                session_id: None,
                commit_hash: None,
                remote_url: None,
                tag: None,
                ref_node_id: None,
            },
        )
        .unwrap();
    assert_eq!(ev2.id, "ev_0002");
    assert_eq!(ev2.seq, 2);
    assert_eq!(ev2.branch, "main");
    assert_eq!(ev2.parent_ids, vec!["ev_0001"]);

    // Fork a branch from ev_0001
    let (_, ev3) = svc
        .add_event(
            "seedline-demo",
            NewEventInput {
                event_type: EventType::Opt,
                summary: "Prototype Direct2D renderer".into(),
                branch: Some("exp-d2d".into()),
                parent_ids: Some(vec!["ev_0001".into()]),
                harness: "Cursor".into(),
                session: "UI Prototype".into(),
                session_id: None,
                commit_hash: None,
                remote_url: None,
                tag: None,
                ref_node_id: None,
            },
        )
        .unwrap();
    assert_eq!(ev3.id, "ev_0003");
    assert_eq!(ev3.branch, "exp-d2d");
    assert_eq!(ev3.parent_ids, vec!["ev_0001"]);

    // Merge ev_0002 and ev_0003 back into main
    let (_, ev4) = svc
        .add_event(
            "seedline-demo",
            NewEventInput {
                event_type: EventType::Push,
                summary: "Merge D2D prototype and push to GitHub".into(),
                branch: Some("main".into()),
                parent_ids: Some(vec!["ev_0002".into(), "ev_0003".into()]),
                harness: "Claude Code".into(),
                session: "Release Push".into(),
                session_id: Some("cc-42".into()),
                commit_hash: Some("a1b2c3d".into()),
                remote_url: Some("https://github.com/example/seedline-demo".into()),
                tag: Some("v0.1.0".into()),
                ref_node_id: None,
            },
        )
        .unwrap();
    assert_eq!(ev4.id, "ev_0004");
    assert_eq!(ev4.parent_ids, vec!["ev_0002", "ev_0003"]);
    assert_eq!(ev4.commit_hash.as_deref(), Some("a1b2c3d"));
    assert_eq!(ev4.tag.as_deref(), Some("v0.1.0"));

    // Snapshot raw prefix before correction to prove strict immutability
    let raw_before = fs::read_to_string(events_file_path(&proj_dir)).unwrap();

    // Correction without ref_node_id must fail
    let missing_ref = svc.add_event(
        "seedline-demo",
        NewEventInput {
            event_type: EventType::Correction,
            summary: "Fix typo in ev_0002 summary".into(),
            branch: None,
            parent_ids: None,
            harness: "Gemini CLI".into(),
            session: "Cleanup".into(),
            session_id: None,
            commit_hash: None,
            remote_url: None,
            tag: None,
            ref_node_id: None,
        },
    );
    assert!(matches!(missing_ref, Err(SeedLineError::MissingRefNodeId)));

    // Valid correction referencing ev_0002
    let (meta, ev5) = svc
        .add_event(
            "seedline-demo",
            NewEventInput {
                event_type: EventType::Correction,
                summary: "Clarify ev_0002: includes file lock and seq validation".into(),
                branch: Some("main".into()),
                parent_ids: None,
                harness: "Gemini CLI".into(),
                session: "Cleanup".into(),
                session_id: None,
                commit_hash: None,
                remote_url: None,
                tag: None,
                ref_node_id: Some("ev_0002".into()),
            },
        )
        .unwrap();

    assert_eq!(ev5.id, "ev_0005");
    assert_eq!(ev5.seq, 5);
    assert_eq!(ev5.ref_node_id.as_deref(), Some("ev_0002"));
    assert_eq!(ev5.parent_ids, vec!["ev_0004"]);
    assert_eq!(meta.last_harness, "Gemini CLI");
    assert_eq!(
        meta.github_url.as_deref(),
        Some("https://github.com/example/seedline-demo")
    );

    // Verify original lines were untouched byte-for-byte
    let raw_after = fs::read_to_string(events_file_path(&proj_dir)).unwrap();
    assert!(raw_after.starts_with(&raw_before));

    let detail = svc.show_project("seedline-demo").unwrap();
    assert_eq!(detail.events.len(), 5);
    assert_eq!(detail.events[1].summary, "Add core JSONL store");
}

#[test]
fn invalid_parent_or_ref_node_is_rejected() {
    let tmp = TempDir::new().unwrap();
    let proj_dir = tmp.path().join("p1");
    fs::create_dir_all(&proj_dir).unwrap();

    append_event(
        &proj_dir,
        NewEventInput {
            event_type: EventType::Init,
            summary: "Seed".into(),
            branch: None,
            parent_ids: Some(vec![]),
            harness: "CLI".into(),
            session: "Init".into(),
            session_id: None,
            commit_hash: None,
            remote_url: None,
            tag: None,
            ref_node_id: None,
        },
    )
    .unwrap();

    let bad_parent = append_event(
        &proj_dir,
        NewEventInput {
            event_type: EventType::Feat,
            summary: "Bad parent".into(),
            branch: None,
            parent_ids: Some(vec!["ev_9999".into()]),
            harness: "CLI".into(),
            session: "Test".into(),
            session_id: None,
            commit_hash: None,
            remote_url: None,
            tag: None,
            ref_node_id: None,
        },
    );
    assert!(matches!(bad_parent, Err(SeedLineError::InvalidParentId(_))));

    let bad_ref = append_event(
        &proj_dir,
        NewEventInput {
            event_type: EventType::Correction,
            summary: "Bad ref".into(),
            branch: None,
            parent_ids: None,
            harness: "CLI".into(),
            session: "Test".into(),
            session_id: None,
            commit_hash: None,
            remote_url: None,
            tag: None,
            ref_node_id: Some("ev_9999".into()),
        },
    );
    assert!(matches!(bad_ref, Err(SeedLineError::InvalidRefNodeId(_))));
}

#[test]
fn update_path_set_status_and_filter_list() {
    let tmp = TempDir::new().unwrap();
    let svc = test_service(&tmp);
    let dir_a = tmp.path().join("proj-a");
    let dir_b = tmp.path().join("proj-b");
    let moved_a = tmp.path().join("moved-proj-a");

    svc.create_project(CreateProjectInput {
        id: "proj-a".into(),
        name: "Project A".into(),
        description: "First project".into(),
        path: dir_a.clone(),
        github_url: None,
        harness: None,
        session: None,
        session_id: None,
    })
    .unwrap();

    svc.create_project(CreateProjectInput {
        id: "proj-b".into(),
        name: "Project B".into(),
        description: "Second project".into(),
        path: dir_b.clone(),
        github_url: None,
        harness: None,
        session: None,
        session_id: None,
    })
    .unwrap();

    svc.set_project_status("proj-b", ProjectStatus::Paused).unwrap();
    assert_eq!(svc.list_projects(Some(ProjectStatus::Active)).unwrap().len(), 1);
    assert_eq!(svc.list_projects(Some(ProjectStatus::Paused)).unwrap().len(), 1);
    assert_eq!(svc.list_projects(Some(ProjectStatus::Archived)).unwrap().len(), 0);

    // Move directory on disk and update path
    fs::rename(&dir_a, &moved_a).unwrap();
    let updated = svc.update_project_path("proj-a", &moved_a).unwrap();
    assert!(updated.path.ends_with("moved-proj-a"));

    let detail = svc.show_project("proj-a").unwrap();
    assert!(detail.path_exists);
    assert_eq!(detail.events.len(), 1);
}

#[test]
fn registry_preferences_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let svc = test_service(&tmp);

    let default_prefs = svc.get_preferences().unwrap();
    assert_eq!(default_prefs.dock_edge, DockEdge::Right);
    assert_eq!(default_prefs.theme_mode, ThemeMode::Light);
    assert!((default_prefs.window_opacity - crate::models::DEFAULT_WINDOW_OPACITY).abs() < 1e-6);
    assert!((default_prefs.backdrop_blur - crate::models::DEFAULT_BACKDROP_BLUR).abs() < 1e-6);
    assert!(default_prefs.auto_collapse_on_outside_click);
    assert_eq!(
        default_prefs.readme_preview_delay_ms,
        crate::models::DEFAULT_README_PREVIEW_DELAY_MS
    );
    assert_eq!(
        default_prefs.readme_preview_lines,
        crate::models::DEFAULT_README_PREVIEW_LINES
    );
    assert_eq!(default_prefs.project_sort_mode, crate::models::ProjectSortMode::UpdatedAt);
    assert!(default_prefs.project_sort_desc);
    assert!(default_prefs.custom_project_order.is_empty());

    let custom = UiPreferences {
        dock_edge: DockEdge::Left,
        vertical_position: 0.35,
        theme_mode: ThemeMode::Dark,
        reduced_motion: true,
        autostart: true,
        window_opacity: 0.78,
        backdrop_blur: 0.65,
        auto_collapse_on_outside_click: false,
        readme_preview_delay_ms: 1500,
        readme_preview_lines: 80,
        project_sort_mode: crate::models::ProjectSortMode::Custom,
        project_sort_desc: false,
        custom_project_order: vec!["beta".into(), "alpha".into()],
    };
    svc.set_preferences(custom.clone()).unwrap();
    assert_eq!(svc.get_preferences().unwrap(), custom);

    // Zero-ms instant README preview delay persists cleanly without clamping up
    let instant_prefs = svc
        .set_preferences(UiPreferences {
            readme_preview_delay_ms: 0,
            ..custom.clone()
        })
        .unwrap();
    assert_eq!(instant_prefs.readme_preview_delay_ms, 0);
    assert_eq!(svc.get_preferences().unwrap().readme_preview_delay_ms, 0);

    // Out-of-range values are clamped cleanly & duplicate/blank order entries sanitized on save
    let clamped = svc
        .set_preferences(UiPreferences {
            window_opacity: 0.10,
            backdrop_blur: 2.50,
            readme_preview_delay_ms: 12000,
            readme_preview_lines: 999,
            custom_project_order: vec!["beta".into(), "  ".into(), "beta".into(), "gamma".into()],
            ..custom
        })
        .unwrap();
    assert_eq!(clamped.window_opacity, crate::models::MIN_WINDOW_OPACITY);
    assert_eq!(clamped.backdrop_blur, crate::models::MAX_BACKDROP_BLUR);
    assert_eq!(
        clamped.readme_preview_delay_ms,
        crate::models::MAX_README_PREVIEW_DELAY_MS
    );
    assert_eq!(
        clamped.readme_preview_lines,
        crate::models::MAX_README_PREVIEW_LINES
    );
    assert_eq!(clamped.custom_project_order, vec!["beta", "gamma"]);
}

#[test]
fn registry_preferences_backward_compatible_without_opacity_or_blur_fields() {
    let tmp = TempDir::new().unwrap();
    let reg_path = tmp.path().join("legacy_registry.json");
    fs::write(
        &reg_path,
        r#"{
            "version": 1,
            "preferences": {
                "dock_edge": "left",
                "vertical_position": 0.4,
                "theme_mode": "dark",
                "reduced_motion": true,
                "autostart": false
            },
            "projects": []
        }"#,
    )
    .unwrap();

    let svc = SeedLineService::new(RegistryStore::new(reg_path));
    let prefs = svc.get_preferences().unwrap();
    assert_eq!(prefs.dock_edge, DockEdge::Left);
    assert_eq!(prefs.theme_mode, ThemeMode::Dark);
    assert!(prefs.reduced_motion);
    assert!((prefs.window_opacity - crate::models::DEFAULT_WINDOW_OPACITY).abs() < 1e-6);
    assert!((prefs.backdrop_blur - crate::models::DEFAULT_BACKDROP_BLUR).abs() < 1e-6);
    assert_eq!(
        prefs.auto_collapse_on_outside_click,
        crate::models::DEFAULT_AUTO_COLLAPSE_ON_OUTSIDE_CLICK
    );
    assert_eq!(
        prefs.readme_preview_delay_ms,
        crate::models::DEFAULT_README_PREVIEW_DELAY_MS
    );
    assert_eq!(
        prefs.readme_preview_lines,
        crate::models::DEFAULT_README_PREVIEW_LINES
    );
    assert_eq!(prefs.project_sort_mode, crate::models::ProjectSortMode::UpdatedAt);
    assert!(prefs.project_sort_desc);
    assert!(prefs.custom_project_order.is_empty());
}

#[test]
fn file_lock_blocks_and_concurrent_appends_preserve_monotonic_seq() {
    let tmp = TempDir::new().unwrap();
    let proj_dir = tmp.path().join("concurrent-proj");
    fs::create_dir_all(&proj_dir).unwrap();

    // First verify timeout when lock is actively held
    {
        let _held = FileLock::acquire(&lock_file_path(&proj_dir), Duration::from_secs(1)).unwrap();
        let contended = FileLock::acquire(&lock_file_path(&proj_dir), Duration::from_millis(50));
        assert!(matches!(contended, Err(SeedLineError::LockTimeout { .. })));
    }

    // Now hammer append_event across multiple threads
    let thread_count = 6;
    let per_thread = 5;
    let barrier = Arc::new(Barrier::new(thread_count));
    let mut handles = Vec::new();

    for t in 0..thread_count {
        let dir = proj_dir.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            b.wait();
            for i in 0..per_thread {
                append_event(
                    &dir,
                    NewEventInput {
                        event_type: EventType::Feat,
                        summary: format!("Thread {t} event {i}"),
                        branch: Some("main".into()),
                        parent_ids: None,
                        harness: format!("Harness-{t}"),
                        session: format!("Session-{t}"),
                        session_id: None,
                        commit_hash: None,
                        remote_url: None,
                        tag: None,
                        ref_node_id: None,
                    },
                )
                .unwrap();
            }
        }));
    }

    for h in handles {
        h.join().unwrap();
    }

    let events = read_events(&proj_dir).unwrap();
    assert_eq!(events.len(), thread_count * per_thread);
    for (idx, ev) in events.iter().enumerate() {
        let expected_seq = (idx + 1) as u64;
        assert_eq!(ev.seq, expected_seq);
        assert_eq!(ev.id, format!("ev_{expected_seq:04}"));
    }
}

#[test]
fn slugify_and_id_validation() {
    assert_eq!(slugify_id("My Cool_App 2026!"), "my-cool-app-2026");
    assert_eq!(slugify_id("   "), "project");
    assert!(validate_project_id("lumen-skip_2").is_ok());
    assert!(validate_project_id("../escape").is_err());
    assert!(validate_project_id("").is_err());
}

struct MockRunner {
    calls: std::sync::Mutex<Vec<(String, Vec<String>)>>,
    handler: Box<dyn Fn(&str, &[String]) -> std::io::Result<crate::github::CommandOutput> + Send + Sync>,
}

impl MockRunner {
    fn new<F>(handler: F) -> Self
    where
        F: Fn(&str, &[String]) -> std::io::Result<crate::github::CommandOutput> + Send + Sync + 'static,
    {
        Self {
            calls: std::sync::Mutex::new(Vec::new()),
            handler: Box::new(handler),
        }
    }

    fn recorded_calls(&self) -> Vec<(String, Vec<String>)> {
        self.calls.lock().unwrap().clone()
    }
}

impl crate::github::CommandRunner for MockRunner {
    fn run(
        &self,
        program: &str,
        args: &[String],
        _cwd: Option<&std::path::Path>,
    ) -> std::io::Result<crate::github::CommandOutput> {
        self.calls
            .lock()
            .unwrap()
            .push((program.to_string(), args.to_vec()));
        (self.handler)(program, args)
    }
}

#[test]
fn gh_not_installed_and_not_authenticated_report_clear_errors() {
    let missing_runner = MockRunner::new(|_prog, _args| {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "gh not found",
        ))
    });

    let status = crate::github::check_gh_status(&missing_runner).unwrap();
    assert!(!status.installed);
    assert!(!status.authenticated);

    let err = crate::github::ensure_gh_ready(&missing_runner).unwrap_err();
    assert!(matches!(err, SeedLineError::GhNotInstalled));
    assert!(err.to_string().contains("gh auth login"));

    let unauth_runner = MockRunner::new(|_prog, args| {
        if args == ["--version"] {
            Ok(crate::github::CommandOutput {
                status_code: Some(0),
                stdout: "gh version 2.65.0".into(),
                stderr: String::new(),
            })
        } else {
            Ok(crate::github::CommandOutput {
                status_code: Some(1),
                stdout: String::new(),
                stderr: "You are not logged into any GitHub hosts.".into(),
            })
        }
    });

    let status = crate::github::check_gh_status(&unauth_runner).unwrap();
    assert!(status.installed);
    assert!(!status.authenticated);
    assert_eq!(status.version.as_deref(), Some("gh version 2.65.0"));

    let err = crate::github::ensure_gh_ready(&unauth_runner).unwrap_err();
    assert!(matches!(err, SeedLineError::GhNotAuthenticated(_)));
    assert!(err.to_string().contains("gh auth login"));
}

#[test]
fn gh_create_private_repo_mock_updates_registry_and_meta() {
    let tmp = TempDir::new().unwrap();
    let svc = test_service(&tmp);
    let proj_dir = tmp.path().join("seedline-gh");

    svc.create_project(CreateProjectInput {
        id: "seedline-gh".into(),
        name: "SeedLine GH".into(),
        description: "Mock GitHub repo creation test".into(),
        path: proj_dir.clone(),
        github_url: None,
        harness: Some("Antigravity".into()),
        session: Some("GH Test".into()),
        session_id: None,
    })
    .unwrap();

    // Simulate an initialized local git repo so --source and --remote are attached
    fs::create_dir_all(proj_dir.join(".git")).unwrap();

    let runner = MockRunner::new(|prog, args| {
        assert_eq!(prog, "gh");
        if args == ["--version"] {
            Ok(crate::github::CommandOutput {
                status_code: Some(0),
                stdout: "gh version 2.65.0".into(),
                stderr: String::new(),
            })
        } else if args == ["auth", "status"] {
            Ok(crate::github::CommandOutput {
                status_code: Some(0),
                stdout: "Logged in to github.com as demo-user".into(),
                stderr: String::new(),
            })
        } else if args.first().map(String::as_str) == Some("repo") {
            Ok(crate::github::CommandOutput {
                status_code: Some(0),
                stdout: "https://github.com/demo-user/seedline-gh\n".into(),
                stderr: String::new(),
            })
        } else {
            panic!("unexpected gh args: {args:?}");
        }
    });

    let (updated_meta, gh_out) = svc
        .create_github_repo_for_project(&runner, "seedline-gh", None, None, true, false)
        .unwrap();

    assert_eq!(
        updated_meta.github_url.as_deref(),
        Some("https://github.com/demo-user/seedline-gh")
    );
    assert!(gh_out.private);
    assert!(gh_out.linked_local_git);
    assert!(!gh_out.pushed);

    let calls = runner.recorded_calls();
    let create_call = &calls.last().unwrap().1;
    assert!(create_call.contains(&"create".to_string()));
    assert!(create_call.contains(&"--private".to_string()));
    assert!(create_call.contains(&"--source".to_string()));
    assert!(create_call.contains(&"--remote".to_string()));
    assert!(!create_call.contains(&"--push".to_string()));

    // Verify persisted in registry and .project-log/meta.json
    let detail = svc.show_project("seedline-gh").unwrap();
    assert_eq!(
        detail.project.github_url.as_deref(),
        Some("https://github.com/demo-user/seedline-gh")
    );
    let snapshot = crate::event_store::read_meta_snapshot(&proj_dir)
        .unwrap()
        .unwrap();
    assert_eq!(
        snapshot.github_url.as_deref(),
        Some("https://github.com/demo-user/seedline-gh")
    );
}

