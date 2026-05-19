use std::path::Path;

use anyhow::Result;
use codex_config::types::McpServerTransportConfig;
use codex_core::config::load_global_mcp_servers;
use predicates::str::contains;
use pretty_assertions::assert_eq;
use tempfile::TempDir;

fn codex_command(codex_home: &Path) -> Result<assert_cmd::Command> {
    let mut cmd = assert_cmd::Command::new(codex_utils_cargo_bin::cargo_bin("codex")?);
    cmd.env("CODEX_HOME", codex_home);
    Ok(cmd)
}

#[tokio::test]
async fn add_and_remove_server_updates_global_config() -> Result<()> {
    let codex_home = TempDir::new()?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .args(["mcp", "add", "docs", "--", "echo", "hello"])
        .assert()
        .success()
        .stdout(contains("Added global MCP server 'docs'."));

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    assert_eq!(servers.len(), 1);
    let docs = servers.get("docs").expect("server should exist");
    match &docs.transport {
        McpServerTransportConfig::Stdio {
            command,
            args,
            env,
            env_vars,
            cwd,
        } => {
            assert_eq!(command, "echo");
            assert_eq!(args, &vec!["hello".to_string()]);
            assert!(env.is_none());
            assert!(env_vars.is_empty());
            assert!(cwd.is_none());
        }
        other => panic!("unexpected transport: {other:?}"),
    }
    assert!(docs.enabled);

    let mut remove_cmd = codex_command(codex_home.path())?;
    remove_cmd
        .args(["mcp", "remove", "docs"])
        .assert()
        .success()
        .stdout(contains("Removed global MCP server 'docs'."));

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(servers.is_empty());

    let mut remove_again_cmd = codex_command(codex_home.path())?;
    remove_again_cmd
        .args(["mcp", "remove", "docs"])
        .assert()
        .success()
        .stdout(contains("No MCP server named 'docs' found."));

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(servers.is_empty());

    Ok(())
}

#[tokio::test]
async fn add_with_env_preserves_key_order_and_values() -> Result<()> {
    let codex_home = TempDir::new()?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .args([
            "mcp",
            "add",
            "envy",
            "--env",
            "FOO=bar",
            "--env",
            "ALPHA=beta",
            "--",
            "python",
            "server.py",
        ])
        .assert()
        .success();

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    let envy = servers.get("envy").expect("server should exist");
    let env = match &envy.transport {
        McpServerTransportConfig::Stdio { env: Some(env), .. } => env,
        other => panic!("unexpected transport: {other:?}"),
    };

    assert_eq!(env.len(), 2);
    assert_eq!(env.get("FOO"), Some(&"bar".to_string()));
    assert_eq!(env.get("ALPHA"), Some(&"beta".to_string()));
    assert!(envy.enabled);

    Ok(())
}

#[tokio::test]
async fn add_streamable_http_without_manual_token() -> Result<()> {
    let codex_home = TempDir::new()?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .args(["mcp", "add", "github", "--url", "https://example.com/mcp"])
        .assert()
        .success();

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    let github = servers.get("github").expect("github server should exist");
    match &github.transport {
        McpServerTransportConfig::StreamableHttp {
            url,
            bearer_token_env_var,
            http_headers,
            env_http_headers,
        } => {
            assert_eq!(url, "https://example.com/mcp");
            assert!(bearer_token_env_var.is_none());
            assert!(http_headers.is_none());
            assert!(env_http_headers.is_none());
        }
        other => panic!("unexpected transport: {other:?}"),
    }
    assert!(github.enabled);

    assert!(!codex_home.path().join(".credentials.json").exists());
    assert!(!codex_home.path().join(".env").exists());

    Ok(())
}

#[tokio::test]
async fn add_streamable_http_with_custom_env_var() -> Result<()> {
    let codex_home = TempDir::new()?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .args([
            "mcp",
            "add",
            "issues",
            "--url",
            "https://example.com/issues",
            "--bearer-token-env-var",
            "GITHUB_TOKEN",
        ])
        .assert()
        .success();

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    let issues = servers.get("issues").expect("issues server should exist");
    match &issues.transport {
        McpServerTransportConfig::StreamableHttp {
            url,
            bearer_token_env_var,
            http_headers,
            env_http_headers,
        } => {
            assert_eq!(url, "https://example.com/issues");
            assert_eq!(bearer_token_env_var.as_deref(), Some("GITHUB_TOKEN"));
            assert!(http_headers.is_none());
            assert!(env_http_headers.is_none());
        }
        other => panic!("unexpected transport: {other:?}"),
    }
    assert!(issues.enabled);
    Ok(())
}

#[tokio::test]
async fn add_streamable_http_rejects_removed_flag() -> Result<()> {
    let codex_home = TempDir::new()?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .args([
            "mcp",
            "add",
            "github",
            "--url",
            "https://example.com/mcp",
            "--with-bearer-token",
        ])
        .assert()
        .failure()
        .stderr(contains("--with-bearer-token"));

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(servers.is_empty());

    Ok(())
}

#[tokio::test]
async fn add_cant_add_command_and_url() -> Result<()> {
    let codex_home = TempDir::new()?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .args([
            "mcp",
            "add",
            "github",
            "--url",
            "https://example.com/mcp",
            "--command",
            "--",
            "echo",
            "hello",
        ])
        .assert()
        .failure()
        .stderr(contains("unexpected argument '--command' found"));

    let servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(servers.is_empty());

    Ok(())
}

// ---------------------------------------------------------------------------
// --scoped / -s tests
// ---------------------------------------------------------------------------

/// Create a minimal git repo (just a `.git` directory) so the scoped-config
/// logic recognises `dir` as a project root.
fn init_git_repo(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir.join(".git"))?;
    Ok(())
}

#[tokio::test]
async fn add_scoped_writes_to_project_dot_codex() -> Result<()> {
    let codex_home = TempDir::new()?;
    let project_root = TempDir::new()?;
    init_git_repo(project_root.path())?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .current_dir(project_root.path())
        .args(["mcp", "add", "--scoped", "docs", "--", "echo", "hello"])
        .assert()
        .success()
        .stdout(contains("Added project-scoped MCP server 'docs'"));

    // Server must appear in the project-local .codex, not global CODEX_HOME.
    let project_dot_codex = project_root.path().join(".codex");
    let project_servers = load_global_mcp_servers(&project_dot_codex).await?;
    assert_eq!(project_servers.len(), 1);
    let docs = project_servers.get("docs").expect("server should exist");
    match &docs.transport {
        McpServerTransportConfig::Stdio {
            command,
            args,
            env,
            env_vars,
            cwd,
        } => {
            assert_eq!(command, "echo");
            assert_eq!(args, &vec!["hello".to_string()]);
            assert!(env.is_none());
            assert!(env_vars.is_empty());
            assert!(cwd.is_none());
        }
        other => panic!("unexpected transport: {other:?}"),
    }
    assert!(docs.enabled);

    // Global config must remain untouched.
    let global_servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(global_servers.is_empty(), "global config should be empty");

    Ok(())
}

#[tokio::test]
async fn add_scoped_short_flag_works() -> Result<()> {
    let codex_home = TempDir::new()?;
    let project_root = TempDir::new()?;
    init_git_repo(project_root.path())?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .current_dir(project_root.path())
        .args(["mcp", "add", "-s", "tool", "--", "my-server"])
        .assert()
        .success()
        .stdout(contains("Added project-scoped MCP server 'tool'"));

    let project_dot_codex = project_root.path().join(".codex");
    let project_servers = load_global_mcp_servers(&project_dot_codex).await?;
    assert_eq!(project_servers.len(), 1);
    assert!(project_servers.contains_key("tool"));

    Ok(())
}

#[tokio::test]
async fn add_scoped_without_git_falls_back_to_cwd() -> Result<()> {
    let codex_home = TempDir::new()?;
    let project_root = TempDir::new()?;
    // No .git directory — should fall back to using project_root as project root.

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .current_dir(project_root.path())
        .args(["mcp", "add", "--scoped", "fallback", "--", "run-server"])
        .assert()
        .success()
        .stdout(contains("Added project-scoped MCP server 'fallback'"));

    let project_dot_codex = project_root.path().join(".codex");
    let project_servers = load_global_mcp_servers(&project_dot_codex).await?;
    assert_eq!(project_servers.len(), 1);

    // Global config still untouched.
    let global_servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(global_servers.is_empty());

    Ok(())
}

#[tokio::test]
async fn add_scoped_http_server_writes_to_project_dot_codex() -> Result<()> {
    let codex_home = TempDir::new()?;
    let project_root = TempDir::new()?;
    init_git_repo(project_root.path())?;

    let mut add_cmd = codex_command(codex_home.path())?;
    add_cmd
        .current_dir(project_root.path())
        .args([
            "mcp",
            "add",
            "--scoped",
            "remote",
            "--url",
            "https://example.com/mcp",
        ])
        .assert()
        .success()
        .stdout(contains("Added project-scoped MCP server 'remote'"));

    let project_dot_codex = project_root.path().join(".codex");
    let project_servers = load_global_mcp_servers(&project_dot_codex).await?;
    let remote = project_servers.get("remote").expect("server should exist");
    match &remote.transport {
        McpServerTransportConfig::StreamableHttp { url, .. } => {
            assert_eq!(url, "https://example.com/mcp");
        }
        other => panic!("unexpected transport: {other:?}"),
    }

    let global_servers = load_global_mcp_servers(codex_home.path()).await?;
    assert!(global_servers.is_empty());

    Ok(())
}
