use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{Result, SeedLineError};

pub const DEFAULT_REMOTE_NAME: &str = "origin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status_code == Some(0)
    }
}

pub trait CommandRunner: Send + Sync {
    fn run(
        &self,
        program: &str,
        args: &[String],
        cwd: Option<&Path>,
    ) -> std::io::Result<CommandOutput>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(
        &self,
        program: &str,
        args: &[String],
        cwd: Option<&Path>,
    ) -> std::io::Result<CommandOutput> {
        let mut cmd = Command::new(program);
        cmd.args(args);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let output = cmd.output()?;
        Ok(CommandOutput {
            status_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhStatus {
    pub installed: bool,
    pub authenticated: bool,
    pub version: Option<String>,
    pub auth_details: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreateGitHubRepoInput {
    pub repo_name: String,
    pub project_path: PathBuf,
    pub description: Option<String>,
    pub private: bool,
    pub push: bool,
    pub remote_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateGitHubRepoOutput {
    pub repo_name: String,
    pub github_url: String,
    pub private: bool,
    pub linked_local_git: bool,
    pub pushed: bool,
    pub raw_stdout: String,
}

pub fn check_gh_status(runner: &dyn CommandRunner) -> Result<GhStatus> {
    let version_args = vec!["--version".to_string()];
    let version_out = match runner.run("gh", &version_args, None) {
        Ok(out) => out,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(GhStatus {
                installed: false,
                authenticated: false,
                version: None,
                auth_details: None,
            });
        }
        Err(err) => return Err(SeedLineError::io("gh", err)),
    };

    if !version_out.success() {
        return Ok(GhStatus {
            installed: false,
            authenticated: false,
            version: None,
            auth_details: non_empty(&version_out.stderr),
        });
    }

    let version = version_out
        .stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToString::to_string);

    let auth_args = vec!["auth".to_string(), "status".to_string()];
    let auth_out = runner
        .run("gh", &auth_args, None)
        .map_err(|e| SeedLineError::io("gh", e))?;

    let details = combined_output(&auth_out.stdout, &auth_out.stderr);
    Ok(GhStatus {
        installed: true,
        authenticated: auth_out.success(),
        version,
        auth_details: non_empty(&details),
    })
}

pub fn ensure_gh_ready(runner: &dyn CommandRunner) -> Result<GhStatus> {
    let status = check_gh_status(runner)?;
    if !status.installed {
        return Err(SeedLineError::GhNotInstalled);
    }
    if !status.authenticated {
        return Err(SeedLineError::GhNotAuthenticated(
            status
                .auth_details
                .unwrap_or_else(|| "no active GitHub login session".to_string()),
        ));
    }
    Ok(status)
}

pub fn create_github_repo(
    runner: &dyn CommandRunner,
    input: CreateGitHubRepoInput,
) -> Result<CreateGitHubRepoOutput> {
    let repo_name = input.repo_name.trim().to_string();
    if repo_name.is_empty() || repo_name.chars().any(char::is_whitespace) {
        return Err(SeedLineError::InvalidInput(
            "GitHub repository name must be non-empty and contain no whitespace".into(),
        ));
    }

    if !input.project_path.exists() {
        return Err(SeedLineError::PathNotFound(input.project_path));
    }
    if !input.project_path.is_dir() {
        return Err(SeedLineError::PathNotDirectory(input.project_path));
    }

    let has_local_git = input.project_path.join(".git").exists();
    if input.push && !has_local_git {
        return Err(SeedLineError::InvalidInput(format!(
            "cannot push during GitHub repo creation because '{}' is not a Git repository (missing .git)",
            input.project_path.display()
        )));
    }

    ensure_gh_ready(runner)?;

    let mut args = vec![
        "repo".to_string(),
        "create".to_string(),
        repo_name.clone(),
        if input.private {
            "--private".to_string()
        } else {
            "--public".to_string()
        },
    ];

    if let Some(desc) = input.description.as_deref().and_then(non_empty) {
        args.push("--description".to_string());
        args.push(desc);
    }

    if has_local_git {
        let remote = input
            .remote_name
            .as_deref()
            .and_then(non_empty)
            .unwrap_or_else(|| DEFAULT_REMOTE_NAME.to_string());
        args.push("--source".to_string());
        args.push(input.project_path.to_string_lossy().to_string());
        args.push("--remote".to_string());
        args.push(remote);
        if input.push {
            args.push("--push".to_string());
        }
    }

    let output = runner
        .run("gh", &args, Some(&input.project_path))
        .map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                SeedLineError::GhNotInstalled
            } else {
                SeedLineError::io("gh", e)
            }
        })?;

    if !output.success() {
        let details = combined_output(&output.stderr, &output.stdout);
        return Err(SeedLineError::GhCommandFailed {
            command: format!("gh {}", args.join(" ")),
            details: if details.is_empty() {
                format!("exited with code {:?}", output.status_code)
            } else {
                details
            },
        });
    }

    let github_url = extract_github_url(&output.stdout)
        .or_else(|| extract_github_url(&output.stderr))
        .ok_or_else(|| SeedLineError::GhCommandFailed {
            command: format!("gh {}", args.join(" ")),
            details: format!(
                "repository creation succeeded but no GitHub URL was found in output: {}",
                combined_output(&output.stdout, &output.stderr)
            ),
        })?;

    Ok(CreateGitHubRepoOutput {
        repo_name,
        github_url,
        private: input.private,
        linked_local_git: has_local_git,
        pushed: has_local_git && input.push,
        raw_stdout: output.stdout.trim().to_string(),
    })
}

fn extract_github_url(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| matches!(c, '\'' | '"' | ',' | ';' | ')' | '('));
        if trimmed.starts_with("https://github.com/") || trimmed.starts_with("http://github.com/") {
            return Some(trimmed.trim_end_matches(".git").to_string());
        }
    }
    None
}

fn combined_output(primary: &str, secondary: &str) -> String {
    let p = primary.trim();
    let s = secondary.trim();
    match (p.is_empty(), s.is_empty()) {
        (true, true) => String::new(),
        (false, true) => p.to_string(),
        (true, false) => s.to_string(),
        (false, false) => format!("{p}\n{s}"),
    }
}

fn non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
