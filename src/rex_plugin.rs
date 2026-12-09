//! The Journey plugin for Rex, embedded in the binary and installed by `journey rex install`.
//!
//! Journey hosts nothing: the plugin is an optional integration that runs inside Rex.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};

use crate::storage;

/// Path inside the Rex config folder and file content.
const FILES: &[(&str, &str)] = &[
    ("journey/plugin.lua", include_str!("rex/plugin.lua")),
    (
        "journey/prompts/orchestrator.md",
        include_str!("rex/prompts/orchestrator.md"),
    ),
    (
        "journey/prompts/worker.md",
        include_str!("rex/prompts/worker.md"),
    ),
];

/// The lines `install` appends to the Rex config file, and `remove` takes out.
const REQUIRE_BLOCK: &str = "-- Journey: orchestrator and worker agents (installed by `journey rex install`)\nrequire(\"journey.plugin\")\n";

/// Where to install: the Rex config folder and the config file Rex reads.
struct Target {
    dir: PathBuf,
    config: PathBuf,
}

/// `--dir`, else `$REX_CONFIG` (the file itself), else `$XDG_CONFIG_HOME/rex`, else `~/.config/rex`.
fn target(dir: Option<&Path>) -> Result<Target> {
    if let Some(dir) = dir {
        return Ok(Target {
            dir: dir.to_path_buf(),
            config: dir.join("init.lua"),
        });
    }
    if let Some(config) = non_empty_env("REX_CONFIG") {
        let config = PathBuf::from(config);
        let dir = config
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        return Ok(Target { dir, config });
    }
    let dir = match non_empty_env("XDG_CONFIG_HOME") {
        Some(xdg) => PathBuf::from(xdg).join("rex"),
        None => dirs::home_dir()
            .ok_or_else(|| anyhow!("could not determine home directory"))?
            .join(".config")
            .join("rex"),
    };
    Ok(Target {
        config: dir.join("init.lua"),
        dir,
    })
}

fn non_empty_env(name: &str) -> Option<std::ffi::OsString> {
    env::var_os(name).filter(|value| !value.is_empty())
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("failed to read {}", path.display())),
    }
}

/// Whether Lua source has `require("journey.plugin")` outside a `--` comment,
/// in any of the forms `require("…")`, `require('…')`, `require "…"`, `require '…'`.
fn has_require(source: &str) -> bool {
    source.lines().any(|line| {
        let code = line.split("--").next().unwrap_or("");
        code.match_indices("require").any(|(start, _)| {
            let before_ok = code[..start]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            before_ok && requires_plugin(&code[start + "require".len()..])
        })
    })
}

fn requires_plugin(rest: &str) -> bool {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('(').map_or(rest, str::trim_start);
    let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
        return false;
    };
    rest[1..]
        .strip_prefix("journey.plugin")
        .is_some_and(|tail| tail.starts_with(quote))
}

pub fn install(dir: Option<&Path>) -> Result<String> {
    let target = target(dir)?;
    let mut out = Vec::new();
    for (relative, content) in FILES {
        let path = target.dir.join(relative);
        let state = match read_optional(&path)? {
            Some(existing) if existing == *content => "up to date",
            Some(_) => "updated",
            None => "installed",
        };
        if state != "up to date" {
            storage::write_string_atomic(&path, content)
                .with_context(|| format!("failed to install {}", path.display()))?;
        }
        out.push(format!("{state}: {}", path.display()));
    }

    let config = &target.config;
    match read_optional(config)? {
        Some(existing) if has_require(&existing) => out.push(format!(
            "up to date: {} (already requires journey.plugin; left unchanged)",
            config.display()
        )),
        Some(existing) => {
            let mut content = existing;
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            if !content.is_empty() {
                content.push('\n');
            }
            content.push_str(REQUIRE_BLOCK);
            storage::write_string_atomic(config, &content)
                .with_context(|| format!("failed to update {}", config.display()))?;
            out.push(format!(
                "updated: {} (added require(\"journey.plugin\"))",
                config.display()
            ));
        }
        None => {
            storage::write_string_atomic(config, REQUIRE_BLOCK)
                .with_context(|| format!("failed to create {}", config.display()))?;
            out.push(format!(
                "installed: {} (requires journey.plugin)",
                config.display()
            ));
        }
    }
    out.push("Run `rex config reload` to load the plugin, or restart the Rex server.".to_string());
    Ok(out.join("\n"))
}

pub fn remove(dir: Option<&Path>) -> Result<String> {
    let target = target(dir)?;
    let mut out = Vec::new();
    for (relative, _) in FILES {
        let path = target.dir.join(relative);
        match fs::remove_file(&path) {
            Ok(()) => out.push(format!("removed: {}", path.display())),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err).with_context(|| format!("failed to remove {}", path.display()))
            }
        }
    }
    // Only remove the folders when nothing else is left in them.
    for folder in ["journey/prompts", "journey"] {
        let _ = fs::remove_dir(target.dir.join(folder));
    }

    let config = &target.config;
    if let Some(existing) = read_optional(config)? {
        let content = without_require_block(&existing);
        if content.len() != existing.len() {
            if content.is_empty() {
                fs::remove_file(config)
                    .with_context(|| format!("failed to remove {}", config.display()))?;
                out.push(format!("removed: {}", config.display()));
            } else {
                storage::write_string_atomic(config, &content)
                    .with_context(|| format!("failed to update {}", config.display()))?;
                out.push(format!(
                    "updated: {} (removed require(\"journey.plugin\"))",
                    config.display()
                ));
            }
        }
        if has_require(&content) {
            out.push(format!(
                "warning: {} still requires journey.plugin in a form `journey rex install` did not write. Remove it yourself, or Rex will fail to load the config.",
                config.display()
            ));
        }
    }

    if out.is_empty() {
        return Ok(format!(
            "no Journey Rex plugin installed in {}",
            target.dir.display()
        ));
    }
    Ok(out.join("\n"))
}

/// The config without the lines `install` appends, and the blank line it puts before them.
fn without_require_block(content: &str) -> String {
    let mut start = 0;
    while let Some(offset) = content[start..].find(REQUIRE_BLOCK) {
        let at = start + offset;
        if at == 0 || content[..at].ends_with('\n') {
            let mut head = &content[..at];
            if head.ends_with("\n\n") {
                head = &head[..head.len() - 1];
            }
            let tail = &content[at + REQUIRE_BLOCK.len()..];
            return format!("{head}{}", without_require_block(tail));
        }
        start = at + 1;
    }
    content.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_require_forms() {
        for source in [
            "require(\"journey.plugin\")",
            "require('journey.plugin')",
            "require \"journey.plugin\"",
            "require 'journey.plugin'",
            "require ( \"journey.plugin\" ).setup{}",
            "local j = require(\"journey.plugin\").setup{\n}",
        ] {
            assert!(has_require(source), "{source}");
        }
        for source in [
            "",
            "-- require(\"journey.plugin\")",
            "require(\"journey.plugins\")",
            "require(\"journey.plugin')",
            "myrequire(\"journey.plugin\")",
            "require(\"other\")",
        ] {
            assert!(!has_require(source), "{source}");
        }
    }

    #[test]
    fn removes_block_and_its_blank_line() {
        let original = "rex.bind(\"cmd+enter\", \"pane.zoom\")\n";
        let installed = format!("{original}\n{REQUIRE_BLOCK}");
        assert_eq!(without_require_block(&installed), original);
        assert_eq!(without_require_block(REQUIRE_BLOCK), "");
        let user = "require(\"journey.plugin\").setup{}\n";
        assert_eq!(without_require_block(user), user);
    }

    #[test]
    fn prompts_and_plugin_are_embedded() {
        assert!(FILES[0].1.contains("function M.setup"));
        assert!(FILES[1].1.starts_with("# Role: Journey orchestrator"));
        assert!(FILES[2].1.starts_with("# Role: Journey worker"));
    }
}
