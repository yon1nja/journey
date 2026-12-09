use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tempfile::TempDir;

fn journey(home: &Path, args: &[&str]) -> String {
    journey_in(home, None, args)
}

fn journey_in(home: &Path, cwd: Option<&Path>, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_journey"));
    command.env("JOURNEY_HOME", home).args(args);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let output = command.output().expect("failed to run journey");

    assert!(
        output.status.success(),
        "journey {:?} failed\nstdout:\n{}\nstderr:\n{}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stdout).expect("stdout was not UTF-8")
}

fn journey_fails(home: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_journey"))
        .env("JOURNEY_HOME", home)
        .args(args)
        .output()
        .expect("failed to run journey");

    assert!(
        !output.status.success(),
        "journey {:?} unexpectedly succeeded\nstdout:\n{}\nstderr:\n{}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stderr).expect("stderr was not UTF-8")
}

fn journey_with_stdin(home: &Path, cwd: Option<&Path>, args: &[&str], stdin: &str) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_journey"));
    command
        .env("JOURNEY_HOME", home)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }

    let mut child = command.spawn().expect("failed to run journey");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .expect("failed to write journey stdin");
    let output = child.wait_with_output().expect("failed to run journey");

    assert!(
        output.status.success(),
        "journey {:?} failed\nstdout:\n{}\nstderr:\n{}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stdout).expect("stdout was not UTF-8")
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("failed to run git");

    assert!(
        output.status.success(),
        "git {:?} failed\nstdout:\n{}\nstderr:\n{}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stdout).expect("stdout was not UTF-8")
}

fn init_repo(root: &Path) {
    fs::create_dir_all(root).unwrap();
    git(root, &["init"]);
    git(root, &["config", "user.email", "journey@example.com"]);
    git(root, &["config", "user.name", "Journey Test"]);
    fs::write(root.join("README.md"), "initial\n").unwrap();
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-m", "initial"]);
}

#[test]
fn full_cli_flow_links_docs_and_worktrees_without_generated_state() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);

    let created = journey(&home, &["new", "Test", "Journey"]);
    assert!(created.contains("`test-journey`"));

    let agents = fs::read_to_string(home.join("journeys/test-journey/AGENTS.md")).unwrap();
    assert!(agents.contains(
        home.join("JOURNEY-AGENTS.md")
            .to_str()
            .expect("path should be UTF-8")
    ));
    assert!(agents.contains("journey.yaml"));
    assert!(!agents.contains("journey capture <text>"));

    let journey_agents = fs::read_to_string(home.join("JOURNEY-AGENTS.md")).unwrap();
    assert!(journey_agents.contains("README.md"));
    assert!(journey_agents.contains("journey readme new"));
    assert!(journey_agents.contains("journey capture <text>"));
    assert!(!journey_agents.contains("interactive"));

    let doc_path = journey(
        &home,
        &["doc", "new", "design", "--journey", "test-journey"],
    );
    assert!(Path::new(doc_path.trim()).exists());

    let linked = journey(
        &home,
        &["link", repo.to_str().unwrap(), "--journey", "test-journey"],
    );
    assert!(linked.contains("linked `repo`"));
    assert!(home
        .join("journeys/test-journey/worktrees/repo")
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());

    fs::write(repo.join("README.md"), "initial\nchanged\n").unwrap();
    fs::write(repo.join("scratch.log"), "scratch\n").unwrap();
    assert!(git(&repo, &["stash", "list"]).trim().is_empty());

    let error = journey_fails(&home, &["checkpoint", "--journey", "test-journey"]);
    assert!(error.contains("unrecognized subcommand 'checkpoint'"));
    assert!(git(&repo, &["stash", "list"]).trim().is_empty());

    let journal = fs::read_to_string(home.join("journeys/test-journey/journal.jsonl")).unwrap();
    assert!(journal.contains("\"type\":\"link_repo\""));
    assert!(!journal.contains("dirty_snapshot_ref"));
    assert!(!journal.contains("scratch.log"));

    let resumed = journey(&home, &["resume", "test-journey"]);
    assert!(resumed.contains("Journey `test-journey` is now active"));

    assert!(!home.join("journeys/test-journey/NOW.md").exists());
}

#[test]
fn removed_structured_context_commands_are_not_available() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Context", "Test"]);
    let journey_dir = home.join("journeys/context-test");

    let output = Command::new(env!("CARGO_BIN_EXE_journey"))
        .env("JOURNEY_HOME", &home)
        .current_dir(&journey_dir)
        .args(["note", "inside", "context"])
        .output()
        .expect("failed to run journey");

    assert!(
        !output.status.success(),
        "journey note unexpectedly succeeded\nstdout:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized subcommand 'note'"));
    assert!(!journey_dir.join("NOW.md").exists());
}

#[test]
fn list_non_interactive_keeps_table_output() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "List", "One"]);
    journey(&home, &["new", "List", "Two"]);

    let listed = journey(&home, &["list", "--non-interactive"]);

    assert!(listed.contains("list-one\tactive\t"));
    assert!(listed.contains("list-two\tactive\t"));
    assert!(listed.contains("no repos"));
}

#[test]
fn bare_journey_prints_overview_and_active_list() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Piped", "Test"]);

    let output = journey(&home, &[]);
    assert!(output.contains("journey --help"));
    assert!(output.contains("piped-test\tactive\t"));
    assert!(!home.join("config.toml").exists());
}

#[test]
fn list_filters_by_status() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Keep", "Active"]);
    journey(&home, &["new", "Now", "Paused"]);
    journey(&home, &["pause", "now-paused"]);

    let active = journey(&home, &["list"]);
    assert!(active.contains("keep-active"));
    assert!(!active.contains("now-paused"));

    let paused = journey(&home, &["list", "--status", "paused"]);
    assert!(paused.contains("now-paused"));
    assert!(!paused.contains("keep-active"));
}

#[test]
fn journey_description_is_stored_and_rendered() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(
        &home,
        &[
            "new",
            "Described",
            "Journey",
            "--description",
            "Why this effort exists",
        ],
    );

    let status = journey(&home, &["status", "described-journey"]);
    assert!(status.contains("description: Why this effort exists"));

    let journey_yaml =
        fs::read_to_string(home.join("journeys/described-journey/journey.yaml")).unwrap();
    assert!(journey_yaml.contains("description: Why this effort exists"));
}

#[test]
fn readme_command_creates_root_readme_without_overwriting() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Readme", "Journey"]);

    let readme_path = journey(&home, &["readme", "new", "--journey", "readme-journey"]);
    let readme_path = PathBuf::from(readme_path.trim());
    assert_eq!(readme_path, home.join("journeys/readme-journey/README.md"));
    assert_eq!(
        fs::read_to_string(&readme_path).unwrap(),
        "# Readme Journey\n\n"
    );

    let printed_path = journey(&home, &["readme", "path", "--journey", "readme-journey"]);
    assert_eq!(printed_path.trim(), readme_path.display().to_string());

    let error = journey_fails(&home, &["readme", "new", "--journey", "readme-journey"]);
    assert!(error.contains("README already exists"));
}

#[test]
fn capture_appends_timestamped_markdown_without_journal_events() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Capture", "Flow"]);

    let captured = journey(
        &home,
        &[
            "capture",
            "--journey",
            "capture-flow",
            "remember",
            "the",
            "race",
        ],
    );
    assert!(captured.contains("journeys/capture-flow/docs/capture.md"));

    let piped = journey_with_stdin(
        &home,
        None,
        &["capture", "--journey", "capture-flow", "--doc", "scratch"],
        "line one\nline two\n",
    );
    assert!(piped.contains("journeys/capture-flow/docs/scratch.md"));

    let capture = fs::read_to_string(home.join("journeys/capture-flow/docs/capture.md")).unwrap();
    assert!(capture.starts_with("# capture\n\n## "));
    assert!(capture.contains("\n\nremember the race\n"));

    let scratch = fs::read_to_string(home.join("journeys/capture-flow/docs/scratch.md")).unwrap();
    assert!(scratch.starts_with("# scratch\n\n## "));
    assert!(scratch.contains("\n\nline one\nline two\n"));

    let docs = journey(&home, &["doc", "list", "--journey", "capture-flow"]);
    assert!(docs.contains("capture.md"));
    assert!(docs.contains("scratch.md"));

    let status = journey(&home, &["status", "capture-flow"]);
    assert!(status.contains("events: 0"));

    let journal = fs::read_to_string(home.join("journeys/capture-flow/journal.jsonl")).unwrap();
    assert!(journal.trim().is_empty());
}

#[test]
fn resume_and_pause_are_lifecycle_status_changes() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Lifecycle", "Only"]);

    let paused = journey(&home, &["pause", "lifecycle-only"]);
    assert!(paused.contains("Journey `lifecycle-only` is now paused"));

    let status = journey(&home, &["status", "lifecycle-only"]);
    assert!(status.contains("status: paused"));

    let resumed = journey(&home, &["resume", "lifecycle-only"]);
    assert!(resumed.contains("Journey `lifecycle-only` is now active"));

    let status = journey(&home, &["status", "lifecycle-only"]);
    assert!(status.contains("status: active"));
    assert!(!status.contains("checkpoint"));
}

#[test]
fn hidden_fzf_helpers_are_not_part_of_the_cli_surface() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Fzf", "Helper"]);

    let error = journey_fails(&home, &["__fzf-candidates", "--query", "active"]);
    assert!(error.contains("unrecognized subcommand '__fzf-candidates'"));
}

#[test]
fn shell_init_is_not_part_of_the_cli_surface() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");

    let error = journey_fails(&home, &["shell-init"]);

    assert!(error.contains("unrecognized subcommand 'shell-init'"));
}

#[test]
fn context_resolves_from_inside_attached_worktree() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);

    journey(&home, &["new", "Repo", "Context"]);
    journey(
        &home,
        &["link", repo.to_str().unwrap(), "--journey", "repo-context"],
    );
    fs::create_dir_all(repo.join("src/nested")).unwrap();

    let doc = journey_in(
        &home,
        Some(&repo.join("src/nested")),
        &["doc", "new", "from-repo"],
    );
    assert!(doc.contains("repo-context/docs/from-repo.md"));

    let listed = journey_in(&home, Some(&repo), &["doc", "list"]);
    assert!(listed.contains("from-repo.md"));
}

#[test]
fn linked_worktree_can_only_belong_to_one_active_journey() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);

    journey(&home, &["new", "First", "Journey"]);
    journey(&home, &["new", "Second", "Journey"]);
    journey(
        &home,
        &["link", repo.to_str().unwrap(), "--journey", "first-journey"],
    );

    let error = journey_fails(
        &home,
        &[
            "link",
            repo.to_str().unwrap(),
            "--journey",
            "second-journey",
        ],
    );
    assert!(error.contains("already attached to Journey `first-journey`"));

    let unlinked = journey(&home, &["unlink", "repo", "--journey", "first-journey"]);
    assert!(unlinked.contains("unlinked `repo`"));

    let linked = journey(
        &home,
        &[
            "link",
            repo.to_str().unwrap(),
            "--journey",
            "second-journey",
        ],
    );
    assert!(linked.contains("Journey `second-journey`"));
}

#[test]
fn archive_detaches_worktree_context() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);

    journey(&home, &["new", "Archive", "Detach"]);
    journey(
        &home,
        &[
            "link",
            repo.to_str().unwrap(),
            "--journey",
            "archive-detach",
        ],
    );

    let archived = journey(&home, &["archive", "archive-detach"]);
    assert!(archived.contains("detached 1 worktrees"));

    let output = Command::new(env!("CARGO_BIN_EXE_journey"))
        .env("JOURNEY_HOME", &home)
        .current_dir(&repo)
        .args(["doc", "list"])
        .output()
        .expect("failed to run journey");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("attached worktree"));
}

#[test]
fn doctor_repair_rebuilds_worktree_index() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);

    journey(&home, &["new", "Repair", "Index"]);
    journey(
        &home,
        &["link", repo.to_str().unwrap(), "--journey", "repair-index"],
    );
    fs::remove_file(home.join("worktree-index.yaml")).unwrap();

    let repaired = journey(&home, &["doctor", "--repair"]);
    assert!(repaired.contains("rebuilt worktree index with 1 attachments"));

    let listed = journey_in(&home, Some(&repo), &["doc", "list"]);
    assert_eq!(listed.trim(), "no docs");
}

#[test]
fn worktree_new_creates_branch_worktree_and_links_it() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);
    journey(&home, &["new", "Worktree", "Flow"]);

    let created = journey_in(
        &home,
        Some(&repo),
        &[
            "worktree",
            "new",
            "--branch",
            "feat/thing",
            "--journey",
            "worktree-flow",
        ],
    );
    let worktree = repo.join(".worktrees/feat-thing");
    assert!(created.contains("created branch `feat/thing`"));
    assert!(worktree.join("README.md").exists());
    assert_eq!(
        git(&worktree, &["branch", "--show-current"]).trim(),
        "feat/thing"
    );

    let journey_yaml =
        fs::read_to_string(home.join("journeys/worktree-flow/journey.yaml")).unwrap();
    assert!(journey_yaml.contains("name: feat-thing"));
    assert!(journey_yaml.contains("branch: feat/thing"));

    let removed = journey(
        &home,
        &[
            "worktree",
            "remove",
            "feat-thing",
            "--journey",
            "worktree-flow",
        ],
    );
    assert!(removed.contains("deleted worktree"));
    assert!(!worktree.exists());
}

#[test]
fn worktree_new_reuses_existing_branches() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);
    git(&repo, &["branch", "existing"]);
    git(&repo, &["branch", "checked-out"]);
    let elsewhere = temp.path().join("elsewhere");
    git(
        &repo,
        &[
            "worktree",
            "add",
            elsewhere.to_str().unwrap(),
            "checked-out",
        ],
    );
    journey(&home, &["new", "Reuse", "Branches"]);

    let checked_out = journey(
        &home,
        &[
            "worktree",
            "new",
            "--branch",
            "existing",
            "--repo",
            repo.to_str().unwrap(),
            "--journey",
            "reuse-branches",
        ],
    );
    assert!(checked_out.contains("checked out branch `existing`"));
    assert!(repo.join(".worktrees/existing").exists());

    let reused = journey(
        &home,
        &[
            "worktree",
            "new",
            "--branch",
            "checked-out",
            "--repo",
            repo.to_str().unwrap(),
            "--journey",
            "reuse-branches",
        ],
    );
    assert!(reused.contains("already checked out"));
    assert!(reused.contains("linked `elsewhere`"));

    let error = journey_fails(
        &home,
        &[
            "worktree",
            "new",
            "--branch",
            "existing",
            "--from",
            "HEAD",
            "--repo",
            repo.to_str().unwrap(),
            "--journey",
            "reuse-branches",
        ],
    );
    assert!(error.contains("--from only applies to new branches"));
}

#[test]
fn close_requires_outcome_and_marks_done() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);
    journey(&home, &["new", "Close", "Flow"]);
    journey(
        &home,
        &["link", repo.to_str().unwrap(), "--journey", "close-flow"],
    );

    let error = journey_fails(&home, &["close", "close-flow"]);
    assert!(error.contains("--outcome"));

    let closed = journey(
        &home,
        &["close", "close-flow", "--outcome", "Fixed the race"],
    );
    assert!(closed.contains("Journey `close-flow` is done (detached 1 worktrees)"));
    assert!(repo.exists());

    let status = journey(&home, &["status", "close-flow"]);
    assert!(status.contains("status: done"));
    let journey_yaml = fs::read_to_string(home.join("journeys/close-flow/journey.yaml")).unwrap();
    assert!(journey_yaml.contains("outcome: Fixed the race"));
    let journal = fs::read_to_string(home.join("journeys/close-flow/journal.jsonl")).unwrap();
    assert!(journal.contains("\"type\":\"close\""));
    assert!(journal.contains("Fixed the race"));

    let error = journey_fails(&home, &["close", "close-flow", "--outcome", "again"]);
    assert!(error.contains("already done"));

    let resumed = journey(&home, &["resume", "close-flow"]);
    assert!(resumed.contains("attached 1 worktrees"));
    let journey_yaml = fs::read_to_string(home.join("journeys/close-flow/journey.yaml")).unwrap();
    assert!(!journey_yaml.contains("outcome:"));
}

#[test]
fn close_can_remove_worktrees() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);
    journey(&home, &["new", "Close", "Remove"]);
    journey_in(
        &home,
        Some(&repo),
        &[
            "worktree",
            "new",
            "--branch",
            "side",
            "--journey",
            "close-remove",
        ],
    );
    let worktree = repo.join(".worktrees/side");
    fs::write(worktree.join("dirty.txt"), "dirty\n").unwrap();

    let error = journey_fails(
        &home,
        &[
            "close",
            "close-remove",
            "--outcome",
            "Done",
            "--remove-worktrees",
        ],
    );
    assert!(error.contains("uncommitted changes"));
    assert!(worktree.exists());

    fs::remove_file(worktree.join("dirty.txt")).unwrap();
    let closed = journey(
        &home,
        &[
            "close",
            "close-remove",
            "--outcome",
            "Done",
            "--remove-worktrees",
        ],
    );
    assert!(closed.contains("removed 1 worktrees"));
    assert!(!worktree.exists());
    assert!(repo.exists());
}

#[test]
fn guide_is_printed_and_mirrored_to_shared_guidance() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");

    let guide = journey(&home, &["guide"]);
    assert!(guide.starts_with("# Journey: guide for agents"));
    assert!(guide.contains("## When to use it"));
    assert!(guide.contains("journey close <id> --outcome"));
    assert!(guide.contains("## Atlas"));
    assert!(guide.contains("journey atlas use <region>/<entry>"));
    assert!(guide.contains("journey-atlas-harvest"));
    assert!(guide.contains("journey atlas scan record"));
    assert!(guide.contains("journey rex install"));

    let help = journey(&home, &["--help"]);
    assert!(help.contains("journey guide"));

    journey(&home, &["new", "Guide", "Sync"]);
    let shared = home.join("JOURNEY-AGENTS.md");
    assert_eq!(
        fs::read_to_string(&shared).unwrap().trim_end(),
        guide.trim_end()
    );

    let per_journey = home.join("journeys/guide-sync/AGENTS.md");
    fs::write(&shared, "# stale guidance from an older version\n").unwrap();
    fs::write(&per_journey, "# my own instructions\n").unwrap();

    journey(&home, &["list"]);
    assert_eq!(
        fs::read_to_string(&shared).unwrap().trim_end(),
        guide.trim_end()
    );
    assert_eq!(
        fs::read_to_string(&per_journey).unwrap(),
        "# my own instructions\n"
    );
}

#[test]
fn version_flag_prints_the_package_version() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let expected = format!("journey {}", env!("CARGO_PKG_VERSION"));

    for flag in ["--version", "-V"] {
        let output = journey(&home, &[flag]);
        assert_eq!(output.trim_end(), expected, "journey {flag}");
    }
}

#[test]
fn json_output_gives_agents_ids_and_paths() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let repo = temp.path().join("repo");
    init_repo(&repo);

    let created: serde_json::Value = serde_json::from_str(&journey(
        &home,
        &["new", "Json", "Flow", "--description", "Why", "--json"],
    ))
    .unwrap();
    assert_eq!(created["id"], "json-flow");
    assert_eq!(created["status"], "active");
    let path = PathBuf::from(created["path"].as_str().unwrap());
    assert!(path.join("journey.yaml").exists());

    journey(
        &home,
        &["link", repo.to_str().unwrap(), "--journey", "json-flow"],
    );
    journey(&home, &["doc", "new", "notes", "--journey", "json-flow"]);
    journey(&home, &["readme", "new", "--journey", "json-flow"]);

    let listed: serde_json::Value =
        serde_json::from_str(&journey(&home, &["list", "--json"])).unwrap();
    assert_eq!(listed[0]["id"], "json-flow");
    assert_eq!(listed[0]["title"], "Json Flow");
    assert_eq!(listed[0]["repos"][0], "repo");
    assert_eq!(listed[0]["path"], path.to_str().unwrap());

    let status: serde_json::Value =
        serde_json::from_str(&journey(&home, &["status", "json-flow", "--json"])).unwrap();
    assert_eq!(status["description"], "Why");
    assert_eq!(status["docs"][0], "notes.md");
    assert_eq!(status["repos"][0]["name"], "repo");
    assert!(status["repos"][0]["branch"].is_string());
    assert!(status["readme"].as_str().unwrap().ends_with("README.md"));
    assert!(status["updated"].is_string());

    let docs: serde_json::Value = serde_json::from_str(&journey(
        &home,
        &["doc", "list", "--journey", "json-flow", "--json"],
    ))
    .unwrap();
    assert_eq!(docs[0]["name"], "notes.md");
    assert!(docs[0]["path"].as_str().unwrap().ends_with("docs/notes.md"));

    let text = journey(&home, &["status", "json-flow"]);
    assert!(text.contains("docs: 1\n  notes.md"));
    assert!(text.contains("repos: 1\n  repo\t"));
}

#[test]
fn list_search_finds_journeys_across_statuses() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(
        &home,
        &["new", "Auth", "Failures", "--description", "Token refresh"],
    );
    journey(&home, &["new", "Billing", "Export"]);
    journey(&home, &["new", "Old", "Auth", "Work"]);
    journey(&home, &["archive", "old-auth-work"]);

    let found = journey(&home, &["list", "--search", "AUTH"]);
    assert!(found.contains("auth-failures"));
    assert!(found.contains("old-auth-work"));
    assert!(!found.contains("billing-export"));

    let by_description = journey(&home, &["list", "--search", "refresh"]);
    assert!(by_description.contains("auth-failures"));

    let active_only = journey(&home, &["list", "--search", "auth", "--status", "active"]);
    assert!(!active_only.contains("old-auth-work"));

    let none = journey(&home, &["list", "--search", "nothing-here"]);
    assert_eq!(none.trim(), "no Journeys match `nothing-here`");

    let all = journey(&home, &["list", "--all"]);
    assert!(all.contains("billing-export"));
    assert!(all.contains("old-auth-work"));
}

#[test]
fn side_quest_closes_with_outcome_in_linked_readme() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Memory", "Work"]);
    journey(&home, &["readme", "new", "--journey", "memory-work"]);

    let created = journey(
        &home,
        &[
            "new",
            "Fix",
            "Leak",
            "--side-quest",
            "--linked-to",
            "memory-work",
        ],
    );
    assert!(created.contains("created side-quest `fix-leak`"));
    assert!(!home.join("journeys/memory-work/fix-leak").exists());
    let side_quest_yaml = fs::read_to_string(home.join("journeys/fix-leak/journey.yaml")).unwrap();
    assert!(side_quest_yaml.contains("kind: side-quest"));
    assert!(side_quest_yaml.contains("- memory-work"));

    let listed = journey(&home, &["list"]);
    assert!(listed.contains("fix-leak\tactive\t"));
    assert!(listed.contains("\tside-quest"));

    let parent: serde_json::Value =
        serde_json::from_str(&journey(&home, &["status", "memory-work", "--json"])).unwrap();
    assert_eq!(parent["kind"], "journey");
    assert_eq!(parent["linked_from"][0], "fix-leak");

    let closed = journey(
        &home,
        &[
            "close",
            "fix-leak",
            "--outcome",
            "Dropped the stale listener",
        ],
    );
    assert!(closed.contains("recorded outcome in the README of Journey `memory-work`"));

    let readme = fs::read_to_string(home.join("journeys/memory-work/README.md")).unwrap();
    assert!(readme.starts_with("# Memory Work\n"));
    assert!(readme.contains("## Side-quests\n\n- `fix-leak` ("));
    assert!(readme.contains("): Dropped the stale listener\n"));

    let error = journey_fails(
        &home,
        &["new", "Orphan", "--side-quest", "--linked-to", "missing"],
    );
    assert!(error.contains("unknown Journey id: missing"));
}

#[test]
fn side_quest_without_link_and_with_missing_readme() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Parent"]);
    journey(&home, &["new", "Loose", "Quest", "--side-quest"]);
    let closed = journey(
        &home,
        &["close", "loose-quest", "--outcome", "Nothing to fix"],
    );
    assert!(!closed.contains("recorded outcome"));

    journey(&home, &["new", "Linked", "Quest", "--side-quest"]);
    journey(&home, &["relate", "parent", "--journey", "linked-quest"]);
    journey(&home, &["close", "linked-quest", "--outcome", "Fixed"]);
    let readme = fs::read_to_string(home.join("journeys/parent/README.md")).unwrap();
    assert!(readme.starts_with("# Parent\n\n## Side-quests\n\n- `linked-quest` ("));
}

#[test]
fn relate_unrelate_and_promote() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Main", "Effort"]);
    journey(&home, &["new", "Quick", "Check", "--side-quest"]);
    let quest_dir = home.join("journeys/quick-check");

    let related = journey_in(&home, Some(&quest_dir), &["relate", "main-effort"]);
    assert!(related.contains("related Journey `quick-check` to `main-effort`"));
    let error = journey_fails(
        &home,
        &["relate", "main-effort", "--journey", "quick-check"],
    );
    assert!(error.contains("already related"));
    let error = journey_fails(
        &home,
        &["relate", "quick-check", "--journey", "quick-check"],
    );
    assert!(error.contains("cannot be related to itself"));

    let status = journey(&home, &["status", "quick-check"]);
    assert!(status.contains("kind: side-quest"));
    assert!(status.contains("related to: main-effort"));

    let unrelated = journey(
        &home,
        &["unrelate", "main-effort", "--journey", "quick-check"],
    );
    assert!(unrelated.contains("unrelated"));
    assert!(!journey(&home, &["status", "quick-check"]).contains("related to"));

    let promoted = journey(&home, &["promote", "quick-check"]);
    assert!(promoted.contains("promoted side-quest `quick-check` to a journey"));
    assert!(quest_dir.join("journey.yaml").exists());
    assert!(journey(&home, &["status", "quick-check"]).contains("kind: journey"));
    let error = journey_fails(&home, &["promote", "quick-check"]);
    assert!(error.contains("is not a side-quest"));

    let journal = fs::read_to_string(quest_dir.join("journal.jsonl")).unwrap();
    assert!(journal.contains("\"type\":\"relate\""));
    assert!(journal.contains("\"type\":\"unrelate\""));
    assert!(journal.contains("\"type\":\"promote\""));
}

#[test]
fn skills_install_update_and_remove() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let dir = temp.path().join("skills");
    let dir_arg = dir.to_str().unwrap();

    let installed = journey(&home, &["skills", "install", "--dir", dir_arg]);
    assert_eq!(installed.matches("installed: ").count(), 4);
    let harvest = fs::read_to_string(dir.join("journey-atlas-harvest/SKILL.md")).unwrap();
    assert!(harvest.starts_with("---\nname: journey-atlas-harvest\n"));
    assert!(harvest.contains("journey atlas scan record"));
    let start = dir.join("journey-start/SKILL.md");
    assert!(fs::read_to_string(&start)
        .unwrap()
        .starts_with("---\nname: journey-start\n"));

    let again = journey(&home, &["skills", "install", "--dir", dir_arg]);
    assert_eq!(again.matches("up to date: ").count(), 4);

    fs::write(&start, "---\nname: journey-start\nold\n").unwrap();
    let updated = journey(&home, &["skills", "install", "--dir", dir_arg]);
    assert!(updated.contains("updated: "));

    fs::create_dir_all(dir.join("other-skill")).unwrap();
    fs::write(
        dir.join("journey-resume/SKILL.md"),
        "---\nname: my-own\n---\n",
    )
    .unwrap();
    let removed = journey(&home, &["skills", "remove", "--dir", dir_arg]);
    assert!(removed.contains("skipped (not a Journey skill)"));
    assert!(!dir.join("journey-start").exists());
    assert!(!dir.join("journey-side-quest").exists());
    assert!(!dir.join("journey-atlas-harvest").exists());
    assert!(dir.join("journey-resume").exists());
    assert!(dir.join("other-skill").exists());
}

fn journey_env(home: &Path, env: &[(&str, &Path)], args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_journey"));
    command
        .env("JOURNEY_HOME", home)
        .env_remove("REX_CONFIG")
        .env_remove("XDG_CONFIG_HOME")
        .args(args);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("failed to run journey");
    assert!(
        output.status.success(),
        "journey {:?} failed\nstderr:\n{}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("stdout was not UTF-8")
}

const REX_REQUIRE_BLOCK: &str = "-- Journey: orchestrator and worker agents (installed by `journey rex install`)\nrequire(\"journey.plugin\")\n";

#[test]
fn rex_install_fresh_again_updated_and_remove() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let dir = temp.path().join("rex");
    let dir_arg = dir.to_str().unwrap();

    let installed = journey(&home, &["rex", "install", "--dir", dir_arg]);
    assert_eq!(installed.matches("installed: ").count(), 4, "{installed}");
    assert!(installed.trim_end().ends_with("restart the Rex server."));
    let plugin = dir.join("journey/plugin.lua");
    assert_eq!(
        fs::read_to_string(&plugin).unwrap(),
        include_str!("../src/rex/plugin.lua")
    );
    assert_eq!(
        fs::read_to_string(dir.join("journey/prompts/orchestrator.md")).unwrap(),
        include_str!("../src/rex/prompts/orchestrator.md")
    );
    assert_eq!(
        fs::read_to_string(dir.join("journey/prompts/worker.md")).unwrap(),
        include_str!("../src/rex/prompts/worker.md")
    );
    let init = dir.join("init.lua");
    assert_eq!(fs::read_to_string(&init).unwrap(), REX_REQUIRE_BLOCK);

    let again = journey(&home, &["rex", "install", "--dir", dir_arg]);
    assert_eq!(again.matches("up to date: ").count(), 4, "{again}");
    assert_eq!(fs::read_to_string(&init).unwrap(), REX_REQUIRE_BLOCK);

    fs::write(&plugin, "-- edited\n").unwrap();
    let updated = journey(&home, &["rex", "install", "--dir", dir_arg]);
    assert!(updated.contains(&format!("updated: {}", plugin.display())));
    assert_eq!(updated.matches("up to date: ").count(), 3, "{updated}");
    assert_eq!(
        fs::read_to_string(&plugin).unwrap(),
        include_str!("../src/rex/plugin.lua")
    );

    let removed = journey(&home, &["rex", "remove", "--dir", dir_arg]);
    assert_eq!(removed.matches("removed: ").count(), 4, "{removed}");
    assert!(!removed.contains("warning"));
    assert!(!dir.join("journey").exists());
    assert!(!init.exists());
    assert!(dir.exists());

    let nothing = journey(&home, &["rex", "remove", "--dir", dir_arg]);
    assert!(nothing.starts_with("no Journey Rex plugin installed"));
}

#[test]
fn rex_install_appends_to_existing_config_and_remove_restores_it() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let dir = temp.path().join("rex");
    let dir_arg = dir.to_str().unwrap();
    let init = dir.join("init.lua");
    let original =
        "rex.bind(\"alt+p\", \"client.palette.toggle\")\n-- require(\"journey.plugin\")\n";
    fs::create_dir_all(&dir).unwrap();
    fs::write(&init, original).unwrap();
    fs::create_dir_all(dir.join("journey/prompts")).unwrap();
    fs::write(dir.join("journey/prompts/mine.md"), "mine\n").unwrap();

    let installed = journey(&home, &["rex", "install", "--dir", dir_arg]);
    assert!(installed.contains("added require"));
    assert_eq!(
        fs::read_to_string(&init).unwrap(),
        format!("{original}\n{REX_REQUIRE_BLOCK}")
    );

    let removed = journey(&home, &["rex", "remove", "--dir", dir_arg]);
    assert!(!removed.contains("warning"));
    assert_eq!(fs::read_to_string(&init).unwrap(), original);
    assert!(!dir.join("journey/plugin.lua").exists());
    assert!(dir.join("journey/prompts/mine.md").exists());
}

#[test]
fn rex_install_leaves_a_user_require_alone_and_remove_warns() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let dir = temp.path().join("rex");
    let dir_arg = dir.to_str().unwrap();
    let init = dir.join("init.lua");
    let original = "-- Journey\nrequire(\"journey.plugin\").setup{\n  harnesses = { claude = { command = { \"claude\", \"--model\", \"opus\" } } },\n}\n";
    fs::create_dir_all(&dir).unwrap();
    fs::write(&init, original).unwrap();

    let installed = journey(&home, &["rex", "install", "--dir", dir_arg]);
    assert!(installed.contains("already requires journey.plugin"));
    assert_eq!(fs::read_to_string(&init).unwrap(), original);
    let again = journey(&home, &["rex", "install", "--dir", dir_arg]);
    assert_eq!(again.matches("up to date: ").count(), 4, "{again}");
    assert_eq!(fs::read_to_string(&init).unwrap(), original);

    let removed = journey(&home, &["rex", "remove", "--dir", dir_arg]);
    assert!(removed.contains(&format!("warning: {}", init.display())));
    assert_eq!(removed.matches("removed: ").count(), 3, "{removed}");
    assert_eq!(fs::read_to_string(&init).unwrap(), original);
    assert!(!dir.join("journey").exists());
}

#[test]
fn rex_install_resolves_rex_config_and_xdg_config_home() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");

    let xdg = temp.path().join("xdg");
    let out = journey_env(&home, &[("XDG_CONFIG_HOME", &xdg)], &["rex", "install"]);
    assert!(out.contains(&xdg.join("rex/journey/plugin.lua").display().to_string()));
    assert!(xdg.join("rex/journey/plugin.lua").exists());
    assert_eq!(
        fs::read_to_string(xdg.join("rex/init.lua")).unwrap(),
        REX_REQUIRE_BLOCK
    );
    journey_env(&home, &[("XDG_CONFIG_HOME", &xdg)], &["rex", "remove"]);
    assert!(!xdg.join("rex/journey").exists());
    assert!(!xdg.join("rex/init.lua").exists());

    // $REX_CONFIG wins over $XDG_CONFIG_HOME and names the config file itself.
    let config = temp.path().join("custom/my-rex.lua");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(
        &config,
        "rex.bind(\"cmd+9\", \"client.tab.goto\", { index = 9 })\n",
    )
    .unwrap();
    let env = [("REX_CONFIG", config.as_path()), ("XDG_CONFIG_HOME", &xdg)];
    journey_env(&home, &env, &["rex", "install"]);
    assert!(temp.path().join("custom/journey/plugin.lua").exists());
    assert!(temp
        .path()
        .join("custom/journey/prompts/worker.md")
        .exists());
    assert!(fs::read_to_string(&config)
        .unwrap()
        .ends_with(REX_REQUIRE_BLOCK));
    assert!(!temp.path().join("custom/init.lua").exists());
    assert!(!xdg.join("rex/journey").exists());
}

#[test]
fn migrate_upgrades_only_unedited_legacy_files() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Pointer"]);
    journey(&home, &["new", "Inline"]);
    journey(&home, &["new", "Edited"]);
    let journeys = home.join("journeys");
    let current = fs::read_to_string(journeys.join("pointer/AGENTS.md")).unwrap();

    let legacy_pointer = format!(
        "# AGENTS.md\n\n@{}\n\nRead the shared Journey guidance first, then read `journey.yaml` in this directory to understand this effort.\n",
        "/old/home/.journey/JOURNEY-AGENTS.md"
    );
    fs::write(journeys.join("pointer/AGENTS.md"), &legacy_pointer).unwrap();
    fs::write(
        journeys.join("inline/AGENTS.md"),
        include_str!("../src/legacy/agents-2.md"),
    )
    .unwrap();
    fs::remove_file(journeys.join("inline/CLAUDE.md")).unwrap();
    let edited = format!("{legacy_pointer}\nMy own notes.\n");
    fs::write(journeys.join("edited/AGENTS.md"), &edited).unwrap();
    fs::write(
        home.join("config.toml"),
        include_str!("../src/legacy/config-5.toml"),
    )
    .unwrap();

    let doctor = journey(&home, &["doctor"]);
    assert!(doctor.contains("4 migration steps pending"));
    assert!(!doctor.contains("--repair"));

    let dry_run = journey(&home, &["migrate", "--dry-run"]);
    assert_eq!(dry_run.matches("would ").count(), 4);
    assert_eq!(
        fs::read_to_string(journeys.join("pointer/AGENTS.md")).unwrap(),
        legacy_pointer
    );
    assert!(home.join("config.toml").exists());

    let migrated = journey(&home, &["migrate"]);
    assert!(migrated.contains("updated: "));
    assert!(migrated.contains("created: "));
    assert!(migrated.contains("removed: "));
    for id in ["pointer", "inline"] {
        assert_eq!(
            fs::read_to_string(journeys.join(id).join("AGENTS.md")).unwrap(),
            current
        );
    }
    assert_eq!(
        fs::read_to_string(journeys.join("inline/CLAUDE.md")).unwrap(),
        "@AGENTS.md\n"
    );
    assert_eq!(
        fs::read_to_string(journeys.join("edited/AGENTS.md")).unwrap(),
        edited
    );
    assert!(!home.join("config.toml").exists());

    assert_eq!(journey(&home, &["migrate"]).trim(), "nothing to migrate");
    assert!(journey(&home, &["doctor"]).starts_with("doctor: ok"));

    fs::write(home.join("config.toml"), "[shortcuts]\npause = \"z\"\n").unwrap();
    let kept = journey(&home, &["migrate"]);
    assert!(kept.contains("nothing to migrate"));
    assert!(kept.contains("note: ") && kept.contains("has your edits and is kept"));
    assert!(home.join("config.toml").exists());
}

#[test]
fn empty_atlas_explains_how_to_add_an_entry() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");

    let overview = journey(&home, &["atlas"]);
    assert!(overview.contains("journey atlas new <region>/<entry>"));
    let list = journey(&home, &["atlas", "list"]);
    assert!(list.contains("journey atlas new <region>/<entry>"));
    let json: serde_json::Value =
        serde_json::from_str(&journey(&home, &["atlas", "list", "--json"])).unwrap();
    assert_eq!(json, serde_json::json!([]));
    assert_eq!(
        journey(&home, &["atlas", "path"]).trim(),
        home.join("atlas").display().to_string()
    );
}

#[test]
fn atlas_new_list_and_path() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    let atlas = home.join("atlas");

    let created = journey(&home, &["atlas", "new", "infra/k8s-clusters"]);
    let k8s = atlas.join("infra/k8s-clusters.md");
    assert_eq!(created.trim(), k8s.display().to_string());
    assert_eq!(fs::read_to_string(&k8s).unwrap(), "# k8s clusters\n\n");
    let err = journey_fails(&home, &["atlas", "new", "infra/k8s-clusters"]);
    assert!(err.contains("already exists"));

    // A trailing .md is accepted.
    journey(&home, &["atlas", "new", "infra/deploys.md"]);
    fs::write(
        atlas.join("infra/deploys.md"),
        "---\ndescription: How deploys roll out\n---\n# Deploys\n",
    )
    .unwrap();
    fs::create_dir_all(atlas.join("tools")).unwrap();
    fs::write(atlas.join("tools/rtk.md"), "no heading here\n").unwrap();

    // Dotfiles, dot-folders and non-Markdown files are not entries.
    fs::write(atlas.join(".harvest.yaml"), "scanned: []\n").unwrap();
    fs::write(atlas.join("infra/.draft.md"), "# draft\n").unwrap();
    fs::write(atlas.join("infra/notes.txt"), "text\n").unwrap();
    fs::create_dir_all(atlas.join(".cache")).unwrap();
    fs::write(atlas.join(".cache/x.md"), "# hidden\n").unwrap();

    let overview = journey(&home, &["atlas"]);
    assert_eq!(overview.trim(), "infra\t2 entries\ntools\t1 entry");

    let list = journey(&home, &["atlas", "list"]);
    let rows = list.lines().collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![
            format!(
                "infra/deploys\tHow deploys roll out\t{}",
                atlas.join("infra/deploys.md").display()
            ),
            format!("infra/k8s-clusters\tk8s clusters\t{}", k8s.display()),
            format!("tools/rtk\trtk\t{}", atlas.join("tools/rtk.md").display()),
        ]
    );

    let json: serde_json::Value =
        serde_json::from_str(&journey(&home, &["atlas", "list", "tools", "--json"])).unwrap();
    assert_eq!(
        json,
        serde_json::json!([{
            "region": "tools",
            "name": "rtk",
            "id": "tools/rtk",
            "summary": "rtk",
            "path": atlas.join("tools/rtk.md"),
        }])
    );
    let infra = journey(&home, &["atlas", "list", "infra"]);
    assert_eq!(infra.lines().count(), 2);
    let err = journey_fails(&home, &["atlas", "list", "nope"]);
    assert!(err.contains("unknown atlas region `nope`"));

    assert_eq!(
        journey(&home, &["atlas", "path", "infra/k8s-clusters"]).trim(),
        k8s.display().to_string()
    );
    let err = journey_fails(&home, &["atlas", "path", "infra/missing"]);
    assert!(err.contains("unknown atlas entry `infra/missing`"));
}

#[test]
fn atlas_rejects_bad_entry_names() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");

    for bad in [
        "infra",
        "infra/a/b",
        "../infra",
        "infra/..",
        "infra/../x",
        "/infra",
        "infra/",
        ".hidden/x",
    ] {
        journey_fails(&home, &["atlas", "new", bad]);
    }
    journey_fails(&home, &["atlas", "list", ".."]);
    assert!(journey(&home, &["atlas"]).contains("the atlas is empty"));
    assert!(!temp.path().join("x.md").exists());
}

#[test]
fn atlas_use_imports_into_agents_md_and_status_shows_it() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Atlas", "User"]);
    let journey_path = home.join("journeys/atlas-user");
    let agents = journey_path.join("AGENTS.md");
    let before = fs::read_to_string(&agents).unwrap();

    journey(&home, &["atlas", "new", "infra/k8s"]);
    journey(&home, &["atlas", "new", "tools/rtk"]);

    let out = journey_in(&home, Some(&journey_path), &["atlas", "use", "infra/k8s"]);
    assert!(out.contains("@../../atlas/infra/k8s.md"));
    let after = fs::read_to_string(&agents).unwrap();
    assert_eq!(after, format!("{before}\n@../../atlas/infra/k8s.md\n"));
    // The import resolves relative to the journey folder.
    assert!(journey_path.join("../../atlas/infra/k8s.md").is_file());

    let again = journey_in(
        &home,
        Some(&journey_path),
        &["atlas", "use", "infra/k8s.md"],
    );
    assert!(again.contains("already imported"));
    assert_eq!(fs::read_to_string(&agents).unwrap(), after);

    journey(
        &home,
        &["atlas", "use", "tools/rtk", "--journey", "atlas-user"],
    );
    assert_eq!(
        fs::read_to_string(&agents).unwrap(),
        format!("{after}@../../atlas/tools/rtk.md\n")
    );

    let err = journey_fails(
        &home,
        &["atlas", "use", "infra/nope", "--journey", "atlas-user"],
    );
    assert!(err.contains("unknown atlas entry `infra/nope`"));

    // A hand-written import of an entry that no longer exists shows as missing.
    fs::remove_file(home.join("atlas/tools/rtk.md")).unwrap();
    let status = journey(&home, &["status", "atlas-user"]);
    assert!(status.contains("atlas: 2\n  infra/k8s\n  tools/rtk (missing)\n"));

    let json: serde_json::Value =
        serde_json::from_str(&journey(&home, &["status", "atlas-user", "--json"])).unwrap();
    assert_eq!(json["atlas"], serde_json::json!(["infra/k8s", "tools/rtk"]));
    assert_eq!(json["atlas_missing"], serde_json::json!(["tools/rtk"]));
}

fn pending_scan(home: &Path) -> Vec<serde_json::Value> {
    let json: serde_json::Value =
        serde_json::from_str(&journey(home, &["atlas", "scan", "--json"])).unwrap();
    json.as_array().unwrap().clone()
}

fn pending_ids(home: &Path) -> Vec<String> {
    pending_scan(home)
        .iter()
        .map(|row| row["id"].as_str().unwrap().to_string())
        .collect()
}

/// Set a file's modification time to `offset_secs` from now.
fn set_mtime(path: &Path, offset_secs: i64) {
    let now = std::time::SystemTime::now();
    let delta = std::time::Duration::from_secs(offset_secs.unsigned_abs());
    let time = if offset_secs >= 0 {
        now + delta
    } else {
        now - delta
    };
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn atlas_scan_lists_journeys_changed_since_their_last_scan() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "First"]);
    journey(&home, &["new", "Second"]);
    let first = home.join("journeys/first");

    // Never scanned: both pending, newest change first.
    set_mtime(&first.join("journey.yaml"), 60);
    let rows = pending_scan(&home);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"], "first");
    assert_eq!(rows[0]["path"], first.display().to_string());
    assert_eq!(rows[0]["last_scanned"], serde_json::Value::Null);
    assert!(rows[0]["last_changed"].as_str().unwrap().contains('T'));
    let text = journey(&home, &["atlas", "scan"]);
    assert!(text.starts_with(&format!("first\t{}\tnever\t", first.display())));

    // Recording makes a journey not pending, and leaves the journey alone.
    set_mtime(&first.join("journey.yaml"), -60);
    let index_before = fs::read_to_string(home.join("index.yaml")).unwrap();
    let journal_before = fs::read_to_string(first.join("journal.jsonl")).unwrap_or_default();
    let out = journey(
        &home,
        &[
            "atlas",
            "scan",
            "record",
            "first",
            "--note",
            "2 proposed, 1 applied",
        ],
    );
    assert!(out.contains("recorded atlas scan of `first`"));
    assert_eq!(pending_ids(&home), vec!["second"]);
    assert_eq!(
        fs::read_to_string(home.join("index.yaml")).unwrap(),
        index_before
    );
    assert_eq!(
        fs::read_to_string(first.join("journal.jsonl")).unwrap_or_default(),
        journal_before
    );
    assert!(!home.join("atlas").exists());

    // Changes under worktrees/ don't count.
    let worktrees = first.join("worktrees");
    fs::create_dir_all(worktrees.join("repo")).unwrap();
    fs::write(worktrees.join("repo/file.rs"), "code\n").unwrap();
    set_mtime(&worktrees.join("repo/file.rs"), 60);
    assert_eq!(pending_ids(&home), vec!["second"]);

    // A file changed after the scan, in docs/, makes it pending again.
    fs::create_dir_all(first.join("docs/notes")).unwrap();
    let doc = first.join("docs/notes/plan.md");
    fs::write(&doc, "plan\n").unwrap();
    set_mtime(&doc, 60);
    let rows = pending_scan(&home);
    assert_eq!(rows[0]["id"], "first");
    assert!(rows[0]["last_scanned"].is_string());
    assert_eq!(rows.len(), 2);

    // Recording several at once, then nothing is pending.
    set_mtime(&doc, -30);
    journey(&home, &["atlas", "scan", "record", "first", "second"]);
    assert!(pending_ids(&home).is_empty());
    assert!(journey(&home, &["atlas", "scan"]).contains("no journeys changed"));

    // The log holds one JSON line per recorded journey, keeping the note.
    let log = fs::read_to_string(home.join("atlas-scan.jsonl")).unwrap();
    let lines = log
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["journey"], "first");
    assert_eq!(lines[0]["note"], "2 proposed, 1 applied");
    assert!(lines[0]["scanned_at"].is_string());
    assert_eq!(lines[1]["journey"], "first");
    assert_eq!(lines[2]["journey"], "second");
    assert!(lines[1].get("note").is_none());
}

#[test]
fn atlas_scan_includes_closed_journeys() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Finished"]);
    journey(&home, &["new", "Shelved"]);
    journey(&home, &["new", "Ongoing"]);
    journey(&home, &["close", "finished", "--outcome", "shipped"]);
    journey(&home, &["archive", "shelved"]);

    let mut ids = pending_ids(&home);
    ids.sort();
    assert_eq!(ids, vec!["finished", "ongoing", "shelved"]);
}

#[test]
fn atlas_scan_record_rejects_unknown_journeys() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("journey-home");
    journey(&home, &["new", "Known"]);

    let err = journey_fails(&home, &["atlas", "scan", "record", "known", "nope"]);
    assert!(err.contains("unknown journey `nope`"));
    // Nothing is recorded when any id is unknown.
    assert!(!home.join("atlas-scan.jsonl").exists());
    journey_fails(&home, &["atlas", "scan", "record"]);
}
