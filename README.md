# Journey

**Durable memory for engineering work, operated by your agents.**

[![MIT License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Agent sessions are short-lived; engineering work is not. Journey gives each effort a durable folder on disk — what it is, why it exists, its linked git worktrees, its docs, and its lifecycle — so any agent, in any session, can pick the work up and continue it. You tell your agent "start a journey about X" or "open a journey for this and record everything"; the agent does the rest.

Journey is not a task manager, a workspace, or a replacement for git. It provides the container and stays out of what goes inside.

> [!NOTE]
> Journey is under active development and may contain bugs, rough edges, or behavior that changes between releases. Issue reports and feedback are very welcome.

---

## Table of Contents

- [Philosophy](#philosophy)
- [Installation](#installation)
  - [Upgrading from v0.2](#upgrading-from-v02)
- [Quick Start](#quick-start)
- [Core Concepts](#core-concepts)
- [Using Journey](#using-journey)
  - [Context Resolution](#context-resolution)
- [Journey Lifecycle](#journey-lifecycle)
- [Commands](#commands)
- [Contributing](#contributing)
- [License](#license)

---

## Philosophy

- **Agents are the primary users.** The CLI is the interface, and every capability works non-interactively.
- **Memory, not a workspace.** Your terminal, editor, and agent are the workspace. Journey holds the context.
- **Self-explaining.** Agents learn what Journey is and when to use it from the tool itself.
- **Unopinionated about what goes inside.** Each journey can be run its own way. Journey prescribes no document structure or workflow.
- **One effort, one context.** Unrelated work stays out of an effort's context.
- **Lifecycle matches the work.** Containers end when the work ends, and closing records an outcome.
- **Git owns code.** Worktrees are referenced, never snapshotted or owned.

The full philosophy is in [docs/philosophy.md](docs/philosophy.md).

## Installation

### Homebrew

```sh
brew install yon1nja/tap/journey
```

Or:

```sh
brew tap yon1nja/tap
brew install journey
```

### From source

```sh
cargo install --path .
```

### Upgrading from v0.2

v0.3.0 removes the interactive TUI. Journey data needs no conversion, and older journeys keep working. After upgrading, run:

```sh
journey migrate --dry-run   # see what would change
journey migrate             # apply it
journey skills install      # optional: install the agent skills
```

`journey migrate` only touches files Journey generated itself and that you never edited:

- Each journey's `AGENTS.md` that is still an old default is replaced with the current pointer to the agent guide. Older defaults inlined guidance that is now wrong, such as references to the TUI.
- Journeys created before `CLAUDE.md` existed get one.
- `~/.journey/config.toml` held TUI shortcuts and is removed if it is still a default. If you edited it, it is kept and reported; Journey no longer reads it.

Anything you edited is left alone. Running it again is safe. `journey doctor` reports when migration steps are pending.

Other changes that may affect scripts:

- `journey` with no subcommand prints an overview and the active journeys instead of opening the TUI.
- `journey list` prints plain text by default. `--non-interactive` is still accepted and does nothing.
- `journey list` rows gain a fifth column, `kind`.

### Development

```sh
cargo build
cargo test
cargo run -- --help
```

Persistent state defaults to `~/.journey`. Set `JOURNEY_HOME` to use a different directory.

For faster terminal access, consider adding a short alias to your shell profile:

```sh
alias jy='journey'
```

## Quick Start

### With an agent

Journey is meant to be driven by your coding agent. Install the Journey skills once, globally:

```sh
journey skills install
```

This adds four skills to Claude Code (`~/.claude/skills/`): `journey-start`, `journey-side-quest`, `journey-resume`, and `journey-atlas-harvest`. They let an agent recognize when to start, side-quest, or resume a journey, or harvest the atlas, without you explaining Journey first. Run it again after upgrading Journey to update them.

The skills defer to the guide built into the CLI:

```sh
journey guide
```

prints what Journey is, when to start a journey, how to record and resume work, and the command reference. The same guide is kept current at `~/.journey/JOURNEY-AGENTS.md`, and every journey's `AGENTS.md` points to it.

Then just ask: "start a journey about the auth failures", "open a journey for this and record everything", or "continue the auth work".

### By hand

```sh
# Create a Journey
journey new "Investigate auth failures" --description "Reproduce and fix intermittent login failures"

# Link the current repo
journey link .

# Capture a note
journey capture "Token refresh fails after idle timeout"

# Check status
journey status

# Pause and resume
journey pause
journey resume
```

## Core Concepts

A **Journey** represents one engineering effort — an investigation, migration, review, or feature. It can span multiple repositories and multiple live git worktrees.

A **side-quest** is a small, short-lived kind of Journey for work that pops up in the middle of other work, like a bug found along the way. It has its own context so it doesn't pollute the journey it came from. It can be related to a journey or stand alone, and it is never nested inside one. Closing it requires an outcome, which is also added under `## Side-quests` in the README of each related journey. A side-quest that grows can be promoted to a journey; nothing moves on disk.

Journeys relate to each other by id (`journey relate`), never by folder structure.

Each Journey stores:

| File / Directory | Purpose |
|---|---|
| `journey.yaml` | ID, title, description, kind, status, outcome, creation time, related Journeys, linked repos |
| `journal.jsonl` | Append-only operational log (link, unlink, status changes) |
| `AGENTS.md` | Pointer to shared Journey agent guidance |
| `CLAUDE.md` | Claude-specific pointer to `AGENTS.md` |
| `README.md` | Optional top-level overview |
| `docs/` | Markdown docs for the effort |
| `worktrees/` | Symlinks to attached git worktrees |

Global state under `JOURNEY_HOME`:

| File | Purpose |
|---|---|
| `JOURNEY-AGENTS.md` | Agent guide, rewritten to match the installed binary |
| `index.yaml` | Journey registry used by `list` and discovery |
| `worktree-index.yaml` | Worktree-to-Journey ownership mapping |
| `atlas/<region>/<entry>.md` | Knowledge shared across Journeys (see [`journey atlas`](#journey-atlas)) |
| `atlas-scan.jsonl` | Log of atlas scans, from `journey atlas scan record` |

## Using Journey

### Context Resolution

Commands that operate on an existing Journey resolve context in this order:

1. Explicit ID from a positional argument or `--journey <id>`
2. Walking up from the current directory until `journey.yaml` is found
3. Matching the current directory against `worktree-index.yaml`
4. Error if no Journey can be found

This means `journey status`, `journey capture`, and doc commands work from inside a Journey folder or an attached worktree without repeating the ID.

## Journey Lifecycle

| Status | Description | Owns worktrees? |
|---|---|---|
| `active` | Current or ongoing work | Yes |
| `paused` | Not currently active, but resumable | Yes |
| `done` | Finished, closed with an outcome | No (released) |
| `archived` | Completed or closed, kept for reference | No (released) |
| `abandoned` | Stopped, not expected to continue | No (released) |

A canonical worktree path can belong to only one active or paused Journey at a time.

When a Journey is done, archived, or abandoned, its worktrees are detached from the global ownership index but **not deleted from disk**. The Journey folder and repo references remain intact.

When a done, archived, or abandoned Journey is resumed, Journey attempts to reattach its worktrees. Reattachment fails if a worktree is missing or already owned by another active/paused Journey.

Lifecycle commands never snapshot, stash, restore, or compare code — git remains responsible for code state. The one exception is `journey close --remove-worktrees`, which removes linked worktrees from disk after checking they have no uncommitted changes.

## Commands

### `journey` (no subcommand)

Prints a short overview and the active Journey list.

### `journey guide`

```sh
journey guide
```

Prints the agent guide embedded in the binary.

### `journey skills`

```sh
journey skills install [--dir <path>]
journey skills remove [--dir <path>]
```

Installs, updates, or removes the Journey agent skills. The default folder is `$CLAUDE_CONFIG_DIR/skills`, or `~/.claude/skills`.

### `journey rex`

```sh
journey rex install [--dir <path>]
journey rex remove [--dir <path>]
```

Installs, updates, or removes the Journey plugin for Rex. It is optional: it runs inside Rex, and Journey itself hosts nothing. The plugin gives each journey its own Rex session, with an orchestrator agent in the first tab and worker agents in named tabs that report back to it. It adds three actions:

- `journey_open`, **Journey: Open Session…** in the palette: pick or create a journey, pick a harness (Claude Code or Codex), and open or create its session.
- `journey_worker`, **Journey: Start Worker…**: the orchestrator starts a worker with `rex do journey_worker journey=<id> name=<name> worktree=<path>`.
- `journey_report`, **Journey: Report to Orchestrator**: a worker reports back with `rex do journey_report ...`.

`install` writes `journey/plugin.lua` and `journey/prompts/*.md` into the Rex config folder and adds `require("journey.plugin")` to the Rex config file, unless it already requires the plugin in some form. The folder is `--dir`, else the folder of `$REX_CONFIG`, else `$XDG_CONFIG_HOME/rex`, else `~/.config/rex`; the config file is `<dir>/init.lua`, or `$REX_CONFIG` itself when that is set and `--dir` isn't. Run `install` again after upgrading Journey: it overwrites plugin files that changed. Then run `rex config reload`, or restart the Rex server.

To change the plugin's settings, replace the require line with a `setup` call:

```lua
require("journey.plugin").setup{
  harnesses = { claude = { command = { "claude", "--model", "opus" } } },
}
```

`remove` deletes the plugin files and the two lines `install` added. It leaves a require you wrote yourself, such as the `setup` call above, and warns you: remove it too, or Rex fails to load the config.

### `journey new`

```sh
journey new <title> [--description <text>] [--side-quest] [--linked-to <id>]... [--json]
```

Creates a Journey with `journey.yaml`, `journal.jsonl`, `AGENTS.md`, and `CLAUDE.md`.

### `journey list`

```sh
journey list [--status active|paused|done|archived|abandoned | --all] [--search <text>] [--json]
```

Lists Journeys with the given status (default: active) as tab-separated rows: `<id> <status> <updated> <repos> <kind>`. `--search` matches id, title, description, and repo names, case-insensitively, across every status unless `--status` is given.

### `journey status`

```sh
journey status [<id>]
```

Prints a summary: title, description, ID, status, outcome, path, README, docs, imported atlas entries (missing ones marked), linked repos with branch and worktree, and event count.

### JSON output

`journey new`, `journey list`, `journey status`, `journey doc list`, `journey atlas list`, and `journey atlas scan` accept `--json` for output agents and scripts can parse. JSON output includes each Journey's folder path.

### `journey link` / `journey unlink`

```sh
journey link <repo-path> [--name <name>] [--journey <id>]
journey unlink <repo-name> [--journey <id>]
```

Link or detach a git repo/worktree. Linking records the canonical path, current branch, and repo name, and creates a symlink under `worktrees/`.

### Lifecycle commands

```sh
journey resume [<id>]
journey pause [<id>]
journey archive [<id>]
journey abandon [<id>]
```

### `journey relate` / `journey unrelate` / `journey promote`

```sh
journey relate <id> [--journey <id>]
journey unrelate <id> [--journey <id>]
journey promote [<id>]
```

Relate the current Journey to another one, remove a relation, or turn a side-quest into a journey.

### `journey close`

```sh
journey close [<id>] --outcome <text> [--remove-worktrees]
```

Marks a Journey `done` and records a one-line outcome in `journey.yaml` and the journal. The outcome is required. For a side-quest, the outcome is also added under `## Side-quests` in the README of each related journey. Worktree ownership is released; `--remove-worktrees` also removes the linked worktrees from disk.

### `journey worktree`

```sh
journey worktree new --branch <name> [--from <start>] [--repo <path>] [--path <dir>] [--name <name>] [--journey <id>]
journey worktree remove <name> [--journey <id>]
```

`new` creates a git worktree for a branch and links it. A missing branch is created from `--from` (default: HEAD). An existing branch that is already checked out somewhere is linked in place. The default location is `<repo>/.worktrees/<branch>`.

`remove` deletes a linked worktree from disk and unlinks it. It refuses the main working tree and worktrees with uncommitted changes.

### `journey capture`

```sh
journey capture [--journey <id>] [--doc <name>] <text>
```

Appends a timestamped Markdown entry to `docs/capture.md`. Reads from stdin if no text arguments are passed.

```sh
journey capture "Recheck auth retry after config rollout"
printf "line one\nline two\n" | journey capture --doc investigation
```

### `journey doc`

```sh
journey doc new <name> [--journey <id>]
journey doc list [--journey <id>]
journey doc path <name> [--journey <id>]
```

Create, list, or print paths for Journey-local Markdown docs under `docs/`.

### `journey atlas`

```sh
journey atlas
journey atlas list [<region>] [--json]
journey atlas path [<region>/<entry>]
journey atlas new <region>/<entry>
journey atlas use <region>/<entry> [--journey <id>]
journey atlas scan [--json]
journey atlas scan record <id>... [--note <text>]
```

The atlas holds knowledge that spans Journeys, such as infrastructure, tool gotchas, and playbooks, as Markdown entries under `atlas/<region>/<entry>.md` in `JOURNEY_HOME`. `journey atlas` lists regions with entry counts. `list` prints `<region>/<entry>`, a summary (frontmatter `description:`, else the first `# heading`, else the name), and the path. `new` creates an entry. `use` imports an entry into a Journey by appending `@../../atlas/<region>/<entry>.md` to its `AGENTS.md`, which Claude Code loads as an import; it does nothing if the entry is already imported.

`scan` and `scan record` support harvesting knowledge from many Journeys at once, which the `journey-atlas-harvest` skill does from `~/.journey`. `scan` lists Journeys of every status that changed since their last recorded scan, or were never scanned: id, path, last scanned (or `never`), and last changed, newest first. A Journey's last change is the newest modification time of any file in its folder, not counting `worktrees/`. `scan record` appends one line per Journey, `{"journey", "scanned_at", "note"}`, to `atlas-scan.jsonl` in `JOURNEY_HOME`; it doesn't touch the Journeys.

### `journey readme`

```sh
journey readme new [--journey <id>]
journey readme path [--journey <id>]
```

Create or print the path to the Journey's `README.md`.

### `journey doctor`

```sh
journey doctor [--repair]
```

Checks `worktree-index.yaml` for consistency and reports pending migration steps. With `--repair`, rebuilds the worktree index from active and paused Journeys.

### `journey migrate`

```sh
journey migrate [--dry-run]
```

Upgrades state left by an earlier Journey version. See [Upgrading from v0.2](#upgrading-from-v02).

## Contributing

Contributions are welcome! Please:

1. Fork the repository
2. Create a feature branch (`git checkout -b my-feature`)
3. Make your changes and add tests where appropriate
4. Run `cargo test` to verify
5. Open a pull request

For bugs and feature requests, please [open an issue](https://github.com/yon1nja/journey/issues).

## License

[MIT](LICENSE) — see [LICENSE](LICENSE) for details.
