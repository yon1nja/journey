use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::models::JourneyStatus;

#[derive(Debug, Parser)]
#[command(name = "journey", version)]
#[command(about = "Durable memory for engineering work, operated by agents")]
#[command(after_help = "Agents: run `journey guide` to learn what Journey is and how to use it.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Print the agent guide: what Journey is, when to use it, and how.
    Guide,
    /// Create a new Journey, or a side-quest with --side-quest.
    New(NewArgs),
    /// Append a quick capture to a Journey-local Markdown doc.
    Capture(CaptureArgs),
    /// Link a git repository or worktree to the current Journey.
    Link {
        repo_path: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        journey: Option<String>,
    },
    /// Unlink a repository/worktree from the current Journey.
    Unlink {
        repo_name: String,
        #[arg(long)]
        journey: Option<String>,
    },
    /// Mark a Journey active.
    Resume(ContextIdArgs),
    /// List Journeys as tab-separated rows: id, status, updated, repos, kind.
    List {
        /// Only list Journeys with this status (defaults to active).
        #[arg(long, conflicts_with = "all")]
        status: Option<JourneyStatus>,
        /// List Journeys of every status.
        #[arg(long)]
        all: bool,
        /// Only list Journeys whose id, title, description, or repo names contain this text.
        /// Searches every status unless --status is given.
        #[arg(long)]
        search: Option<String>,
        /// Print JSON instead of a table.
        #[arg(long)]
        json: bool,
        /// Accepted for compatibility; output is always non-interactive.
        #[arg(long, hide = true)]
        non_interactive: bool,
    },
    /// Print a one-screen Journey summary.
    Status {
        id: Option<String>,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Manage Journey-local docs.
    Doc {
        #[command(subcommand)]
        command: DocCommands,
    },
    /// Find, create, and import knowledge shared across Journeys.
    ///
    /// The atlas holds Markdown entries under <JOURNEY_HOME>/atlas/<region>/<entry>.md:
    /// infrastructure, general instructions, playbooks. Without a subcommand,
    /// lists regions with their entry counts.
    Atlas {
        #[command(subcommand)]
        command: Option<AtlasCommands>,
    },
    /// Manage a Journey README.md.
    Readme {
        #[command(subcommand)]
        command: ReadmeCommands,
    },
    /// Inspect or repair Journey indexes.
    Doctor {
        /// Rebuild the worktree attachment index from active/paused Journeys.
        #[arg(long)]
        repair: bool,
    },
    /// Upgrade state left by an earlier Journey version. Safe to run again.
    Migrate {
        /// Show what would change without changing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Mark a Journey paused.
    Pause(ContextIdArgs),
    /// Mark a Journey archived.
    Archive(ContextIdArgs),
    /// Mark a Journey abandoned.
    Abandon(ContextIdArgs),
    /// Close a finished Journey with an outcome and mark it done.
    ///
    /// Releases worktree ownership. The worktrees stay on disk unless
    /// --remove-worktrees is passed. A side-quest's outcome is also added to
    /// the README of every Journey it is related to.
    Close(CloseArgs),
    /// Relate this Journey to another one by id.
    Relate {
        other: String,
        #[arg(long)]
        journey: Option<String>,
    },
    /// Remove a relation to another Journey.
    Unrelate {
        other: String,
        #[arg(long)]
        journey: Option<String>,
    },
    /// Turn a side-quest into a journey. Files and history stay as they are.
    Promote(ContextIdArgs),
    /// Install or remove the Journey skills for your coding agents.
    Skills {
        #[command(subcommand)]
        command: SkillsCommands,
    },
    /// Install or remove the Journey plugin for Rex (orchestrator and worker agents).
    Rex {
        #[command(subcommand)]
        command: RexCommands,
    },
    /// Create, link, or remove git worktrees for a Journey.
    Worktree {
        #[command(subcommand)]
        command: WorktreeCommands,
    },
}

#[derive(Debug, Args)]
pub struct CloseArgs {
    pub id: Option<String>,
    /// One line describing how the effort ended.
    #[arg(long)]
    pub outcome: String,
    /// Also remove the linked worktrees from disk. Refuses if any has uncommitted changes.
    #[arg(long)]
    pub remove_worktrees: bool,
}

#[derive(Debug, Subcommand)]
pub enum SkillsCommands {
    /// Install or update the Journey skills (journey-start, journey-side-quest,
    /// journey-resume, journey-atlas-harvest) globally for Claude Code.
    Install {
        /// Skills folder (defaults to $CLAUDE_CONFIG_DIR/skills or ~/.claude/skills).
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Remove the Journey skills.
    Remove {
        /// Skills folder (defaults to $CLAUDE_CONFIG_DIR/skills or ~/.claude/skills).
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum RexCommands {
    /// Install or update the Journey plugin for Rex: one Rex session per Journey,
    /// an orchestrator agent in its first tab, and worker agents in named tabs.
    ///
    /// Writes journey/plugin.lua and journey/prompts/*.md into the Rex config
    /// folder, overwriting files that changed (this is how the plugin is
    /// upgraded), and adds `require("journey.plugin")` to the config file unless
    /// it already requires the plugin in any form. Does not run `rex`.
    Install {
        /// Rex config folder (defaults to the folder of $REX_CONFIG, else
        /// $XDG_CONFIG_HOME/rex, else ~/.config/rex). With --dir the config file
        /// is <dir>/init.lua; without it, $REX_CONFIG when set.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Remove the Journey plugin for Rex and the require line `install` added.
    ///
    /// A require you wrote yourself, such as `require("journey.plugin").setup{...}`,
    /// is left in place with a warning: remove it, or Rex fails to load the config.
    Remove {
        /// Rex config folder (defaults to the folder of $REX_CONFIG, else
        /// $XDG_CONFIG_HOME/rex, else ~/.config/rex).
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum WorktreeCommands {
    /// Create a worktree for a branch and link it to the Journey.
    ///
    /// Creates the branch if it does not exist. If the branch is already
    /// checked out in a worktree, links that worktree instead.
    New {
        /// Branch to check out in the new worktree.
        #[arg(long)]
        branch: String,
        /// Start point for a new branch (defaults to the repo's HEAD).
        #[arg(long)]
        from: Option<String>,
        /// Repository to create the worktree in (defaults to the current directory).
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Worktree location (defaults to <repo>/.worktrees/<branch>).
        #[arg(long)]
        path: Option<PathBuf>,
        /// Name to link the worktree under (defaults to the worktree folder name).
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        journey: Option<String>,
    },
    /// Remove a linked worktree from disk and unlink it.
    ///
    /// Refuses to remove the main working tree or a worktree with uncommitted changes.
    Remove {
        name: String,
        #[arg(long)]
        journey: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct NewArgs {
    #[arg(required = true, num_args = 1..)]
    pub text: Vec<String>,
    #[arg(short, long)]
    pub description: Option<String>,
    /// Create a side-quest: a small, short-lived Journey for work that came up
    /// along the way. Usually combined with --linked-to.
    #[arg(long)]
    pub side_quest: bool,
    /// Relate the new Journey to an existing one by id. Repeatable.
    #[arg(long = "linked-to", value_name = "ID")]
    pub linked_to: Vec<String>,
    /// Print the new Journey as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CaptureArgs {
    #[arg(num_args = 0..)]
    pub text: Vec<String>,
    #[arg(long)]
    pub journey: Option<String>,
    #[arg(long, default_value = "capture")]
    pub doc: String,
}

#[derive(Debug, Args)]
pub struct ContextIdArgs {
    pub id: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum DocCommands {
    /// Create docs/<name>.md.
    New {
        name: String,
        #[arg(long)]
        journey: Option<String>,
    },
    /// List Journey docs.
    List {
        #[arg(long)]
        journey: Option<String>,
        /// Print JSON instead of one name per line.
        #[arg(long)]
        json: bool,
    },
    /// Print the absolute path to a Journey doc.
    Path {
        name: String,
        #[arg(long)]
        journey: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum AtlasCommands {
    /// List entries as tab-separated rows: <region>/<entry>, summary, path.
    ///
    /// The summary is the frontmatter `description:`, else the first `# heading`,
    /// else the entry name.
    List {
        /// Only list entries in this region.
        region: Option<String>,
        /// Print JSON instead of rows.
        #[arg(long)]
        json: bool,
    },
    /// Print the atlas root, or the absolute path to an entry.
    Path {
        /// Entry as <region>/<entry>.
        entry: Option<String>,
    },
    /// Create atlas/<region>/<entry>.md and print its path.
    New {
        /// Entry as <region>/<entry>.
        entry: String,
    },
    /// Import an entry into a Journey by appending an `@` line to its AGENTS.md.
    ///
    /// Does nothing if the entry is already imported.
    Use {
        /// Entry as <region>/<entry>.
        entry: String,
        #[arg(long)]
        journey: Option<String>,
    },
    /// List Journeys changed since their last atlas scan, or never scanned.
    ///
    /// Covers Journeys of every status. A Journey's last change is the newest
    /// modification time of any file in its folder, not counting `worktrees/`.
    /// Rows are tab-separated: id, path, last scanned (or `never`), last
    /// changed, newest change first. Scans are logged in `atlas-scan.jsonl`.
    #[command(args_conflicts_with_subcommands = true)]
    Scan {
        #[command(subcommand)]
        command: Option<AtlasScanCommands>,
        /// Print JSON instead of rows.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum AtlasScanCommands {
    /// Record that Journeys were scanned now, so `scan` skips them until they change.
    ///
    /// Appends one line per Journey to `atlas-scan.jsonl`. Does not touch the Journeys.
    Record {
        /// Journey ids.
        #[arg(required = true)]
        journeys: Vec<String>,
        /// A note kept with each line, such as what the scan found.
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ReadmeCommands {
    /// Create README.md in the Journey folder.
    New {
        #[arg(long)]
        journey: Option<String>,
    },
    /// Print the absolute path to README.md.
    Path {
        #[arg(long)]
        journey: Option<String>,
    },
}

pub fn join_words(words: &[String]) -> String {
    words.join(" ")
}
