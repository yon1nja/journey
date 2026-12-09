//! The atlas: Markdown knowledge shared across Journeys, under
//! `<home>/atlas/<region>/<entry>.md`. Journeys import entries with `@` lines
//! in their `AGENTS.md`.

use std::collections::HashMap;
use std::path::{Component, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryId {
    pub region: String,
    pub name: String,
}

impl EntryId {
    pub fn parse(value: &str) -> Result<Self> {
        let trimmed = value.trim();
        let trimmed = trimmed.strip_suffix(".md").unwrap_or(trimmed);
        let parts = trimmed.split('/').collect::<Vec<_>>();
        let [region, name] = parts.as_slice() else {
            bail!(
                "atlas entry must be `<region>/<entry>`, got `{}`",
                value.trim()
            );
        };
        Ok(Self {
            region: validate_part(region, "region")?,
            name: validate_part(name, "entry name")?,
        })
    }

    pub fn id(&self) -> String {
        format!("{}/{}", self.region, self.name)
    }

    pub fn path(&self, home: &Path) -> PathBuf {
        storage::atlas_dir(home)
            .join(&self.region)
            .join(format!("{}.md", self.name))
    }

    /// The `@` import line for a journey's `AGENTS.md`, relative to the
    /// journey folder at `<home>/<JOURNEYS_DIR>/<id>/`.
    fn import_line(&self) -> String {
        let depth = Path::new(storage::JOURNEYS_DIR).components().count() + 1;
        format!(
            "@{}{}/{}/{}.md",
            "../".repeat(depth),
            storage::ATLAS_DIR,
            self.region,
            self.name
        )
    }
}

fn validate_part(part: &str, what: &str) -> Result<String> {
    let part = part.trim();
    if part.is_empty() {
        bail!("atlas {what} cannot be empty");
    }
    if part.contains('\\') {
        bail!("atlas {what} must not contain path separators");
    }
    if part.starts_with('.') {
        bail!("atlas {what} must not start with `.`");
    }
    Ok(part.to_string())
}

#[derive(Debug, Serialize)]
struct Entry {
    region: String,
    name: String,
    id: String,
    summary: String,
    path: PathBuf,
}

fn visible(name: &str) -> bool {
    !name.starts_with('.')
}

/// Region names, sorted. Dot-folders are not regions.
fn regions(home: &Path) -> Result<Vec<String>> {
    let root = storage::atlas_dir(home);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut regions = fs::read_dir(&root)
        .with_context(|| format!("failed to read {}", root.display()))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| visible(name))
        .collect::<Vec<_>>();
    regions.sort();
    Ok(regions)
}

/// Entry names in a region, without `.md`, sorted.
fn entry_names(home: &Path, region: &str) -> Result<Vec<String>> {
    let dir = storage::atlas_dir(home).join(region);
    let mut names = fs::read_dir(&dir)
        .with_context(|| format!("failed to read {}", dir.display()))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| visible(name))
        .filter_map(|name| name.strip_suffix(".md").map(str::to_string))
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    names.sort();
    Ok(names)
}

fn load_entry(home: &Path, region: &str, name: &str) -> Entry {
    let id = EntryId {
        region: region.to_string(),
        name: name.to_string(),
    };
    let path = id.path(home);
    let content = fs::read_to_string(&path).unwrap_or_default();
    Entry {
        summary: summary(&content).unwrap_or_else(|| name.to_string()),
        region: id.region.clone(),
        name: id.name.clone(),
        id: id.id(),
        path,
    }
}

/// Frontmatter `description:`, else the first `# heading`.
fn summary(content: &str) -> Option<String> {
    let mut body = content;
    if let Some(rest) = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
    {
        let mut offset = 0;
        let mut description = None;
        let mut closed = false;
        for line in rest.split_inclusive('\n') {
            offset += line.len();
            let line = line.trim_end();
            if line == "---" {
                closed = true;
                break;
            }
            if let Some(value) = line.strip_prefix("description:") {
                let value = unquote(value.trim());
                if !value.is_empty() {
                    description = Some(value.to_string());
                }
            }
        }
        if closed {
            if description.is_some() {
                return description;
            }
            body = &rest[offset..];
        }
    }
    body.lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(str::trim)
        .filter(|heading| !heading.is_empty())
        .map(str::to_string)
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|value| value.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

const EMPTY: &str = "the atlas is empty; add an entry with `journey atlas new <region>/<entry>`";

pub(crate) fn overview(home: &Path) -> Result<String> {
    let regions = regions(home)?;
    if regions.is_empty() {
        return Ok(EMPTY.to_string());
    }
    let mut out = String::new();
    for region in regions {
        let count = entry_names(home, &region)?.len();
        let noun = if count == 1 { "entry" } else { "entries" };
        out.push_str(&format!("{region}\t{count} {noun}\n"));
    }
    Ok(out.trim_end().to_string())
}

pub(crate) fn list(home: &Path, region: Option<&str>, json: bool) -> Result<String> {
    let regions = match region {
        Some(region) => {
            let region = validate_part(region, "region")?;
            if !storage::atlas_dir(home).join(&region).is_dir() {
                bail!("unknown atlas region `{region}`; run `journey atlas` to see regions");
            }
            vec![region]
        }
        None => regions(home)?,
    };
    let mut entries = Vec::new();
    for region in &regions {
        for name in entry_names(home, region)? {
            entries.push(load_entry(home, region, &name));
        }
    }
    if json {
        return Ok(serde_json::to_string_pretty(&entries)?);
    }
    if entries.is_empty() {
        return Ok(match region {
            Some(region) => format!("no entries in atlas region `{}`", region.trim()),
            None => EMPTY.to_string(),
        });
    }
    let mut out = String::new();
    for entry in entries {
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            entry.id,
            entry.summary,
            entry.path.display()
        ));
    }
    Ok(out.trim_end().to_string())
}

fn existing_entry(home: &Path, value: &str) -> Result<(EntryId, PathBuf)> {
    let id = EntryId::parse(value)?;
    let path = id.path(home);
    if !path.is_file() {
        bail!(
            "unknown atlas entry `{}`; run `journey atlas list` to see entries",
            id.id()
        );
    }
    Ok((id, path))
}

pub(crate) fn path(home: &Path, entry: Option<&str>) -> Result<String> {
    match entry {
        None => Ok(storage::atlas_dir(home).display().to_string()),
        Some(entry) => Ok(existing_entry(home, entry)?.1.display().to_string()),
    }
}

pub(crate) fn new_entry(home: &Path, entry: &str) -> Result<String> {
    let id = EntryId::parse(entry)?;
    let path = id.path(home);
    if path.exists() {
        bail!("atlas entry already exists: {}", path.display());
    }
    let title = id.name.replace('-', " ");
    storage::write_string_atomic(&path, &format!("# {title}\n\n"))?;
    Ok(path.display().to_string())
}

pub(crate) fn use_entry(
    home: &Path,
    cwd: &Path,
    journey: Option<&str>,
    entry: &str,
) -> Result<String> {
    let (id, _) = existing_entry(home, entry)?;
    let ctx = storage::resolve_context(home, journey, cwd)?;
    let agents = ctx.path.join(storage::AGENTS_FILE);
    let content = match fs::read_to_string(&agents) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            return Err(err).with_context(|| format!("failed to read {}", agents.display()))
        }
    };

    if imports(home, &ctx.journey.id, &content).contains(&id) {
        return Ok(format!(
            "atlas entry `{}` is already imported in {}",
            id.id(),
            agents.display()
        ));
    }

    let line = id.import_line();
    let mut addition = String::new();
    if !content.is_empty() && !content.ends_with('\n') {
        addition.push('\n');
    }
    // Keep imports apart from prose so the file stays readable.
    let last = content.lines().rev().find(|line| !line.trim().is_empty());
    if last.is_some_and(|last| !last.trim_start().starts_with('@')) {
        addition.push('\n');
    }
    addition.push_str(&line);
    addition.push('\n');
    storage::append_string(&agents, &addition)?;
    let now = events::now_rfc3339()?;
    storage::update_index_entry(home, &ctx.journey, &now)?;

    Ok(format!(
        "imported atlas entry `{}` into {}: {line}",
        id.id(),
        agents.display()
    ))
}

/// Atlas entries a journey imports, as `(id, exists)` in file order.
pub(crate) fn journey_imports(home: &Path, journey_id: &str) -> Result<Vec<(String, bool)>> {
    let agents = storage::journey_dir(home, journey_id).join(storage::AGENTS_FILE);
    let content = match fs::read_to_string(&agents) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(err).with_context(|| format!("failed to read {}", agents.display()))
        }
    };
    Ok(imports(home, journey_id, &content)
        .into_iter()
        .map(|id| {
            let exists = id.path(home).is_file();
            (id.id(), exists)
        })
        .collect())
}

/// Every `@` import line in `content` that points into the atlas root.
///
/// Relative imports resolve against the journey folder under `home`, not a
/// canonicalized path, so they compare with the atlas root the same way.
fn imports(home: &Path, journey_id: &str, content: &str) -> Vec<EntryId> {
    let root = normalize(&storage::atlas_dir(home));
    let journey_path = storage::journey_dir(home, journey_id);
    let mut found: Vec<EntryId> = Vec::new();
    for line in content.lines() {
        let Some(target) = line.trim().strip_prefix('@') else {
            continue;
        };
        let target = target.split_whitespace().next().unwrap_or_default();
        if target.is_empty() {
            continue;
        }
        let path = match target.strip_prefix("~/") {
            Some(rest) => match dirs::home_dir() {
                Some(user_home) => user_home.join(rest),
                None => continue,
            },
            None => journey_path.join(target),
        };
        let Ok(relative) = normalize(&path).strip_prefix(&root).map(Path::to_path_buf) else {
            continue;
        };
        let Some(id) = relative.to_str().and_then(|id| EntryId::parse(id).ok()) else {
            continue;
        };
        if relative.extension().is_some_and(|ext| ext == "md") && !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

#[derive(Debug, Serialize, Deserialize)]
struct ScanRecord {
    journey: String,
    scanned_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

#[derive(Debug, Serialize)]
struct PendingJourney {
    id: String,
    path: PathBuf,
    last_scanned: Option<String>,
    last_changed: String,
}

/// Latest `scanned_at` per Journey id in the scan log.
fn last_scans(home: &Path) -> Result<HashMap<String, OffsetDateTime>> {
    let path = storage::atlas_scan_log(home);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(err) => return Err(err).with_context(|| format!("failed to read {}", path.display())),
    };
    let mut scans: HashMap<String, OffsetDateTime> = HashMap::new();
    for (idx, line) in content.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let record = serde_json::from_str::<ScanRecord>(line)
            .with_context(|| format!("failed to parse {} line {}", path.display(), idx + 1))?;
        let at = OffsetDateTime::parse(&record.scanned_at, &Rfc3339)
            .with_context(|| format!("bad scanned_at in {} line {}", path.display(), idx + 1))?;
        let latest = scans.entry(record.journey).or_insert(at);
        if at > *latest {
            *latest = at;
        }
    }
    Ok(scans)
}

/// Newest modification time of any file under `dir`, not following
/// symlinks. `skip` names top-level folders to leave out.
fn newest_file_time(dir: &Path, skip: &[&str]) -> Result<Option<SystemTime>> {
    let mut newest = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = fs::read_dir(&current)
            .with_context(|| format!("failed to read {}", current.display()))?;
        for entry in entries {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                let top = current == dir && skip.iter().any(|name| entry.file_name() == *name);
                if !top {
                    stack.push(entry.path());
                }
            } else if file_type.is_file() {
                let modified = entry.metadata()?.modified()?;
                if newest.is_none_or(|newest| modified > newest) {
                    newest = Some(modified);
                }
            }
        }
    }
    Ok(newest)
}

fn format_time(time: OffsetDateTime) -> Result<String> {
    Ok(time.format(&Rfc3339)?)
}

pub(crate) fn scan(home: &Path, json: bool) -> Result<String> {
    let index = storage::load_index(home)?;
    let scans = last_scans(home)?;
    let mut pending = Vec::new();
    for entry in &index.journeys {
        let path = storage::journey_dir(home, &entry.id);
        if !path.is_dir() {
            continue;
        }
        let changed = match newest_file_time(&path, &[storage::WORKTREES_DIR])? {
            Some(time) => time,
            None => fs::metadata(&path)?.modified()?,
        };
        let changed = OffsetDateTime::from(changed);
        let scanned = scans.get(&entry.id).copied();
        if scanned.is_some_and(|scanned| changed <= scanned) {
            continue;
        }
        pending.push((
            changed,
            PendingJourney {
                id: entry.id.clone(),
                path,
                last_scanned: scanned.map(format_time).transpose()?,
                last_changed: format_time(changed)?,
            },
        ));
    }
    pending.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let pending = pending.into_iter().map(|(_, row)| row).collect::<Vec<_>>();

    if json {
        return Ok(serde_json::to_string_pretty(&pending)?);
    }
    if pending.is_empty() {
        return Ok("no journeys changed since their last atlas scan".to_string());
    }
    let mut out = String::new();
    for row in pending {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            row.id,
            row.path.display(),
            row.last_scanned.as_deref().unwrap_or("never"),
            row.last_changed
        ));
    }
    Ok(out.trim_end().to_string())
}

pub(crate) fn record_scan(
    home: &Path,
    journeys: &[String],
    note: Option<String>,
) -> Result<String> {
    let index = storage::load_index(home)?;
    let mut ids: Vec<&str> = Vec::new();
    for id in journeys {
        let id = id.trim();
        if !index.journeys.iter().any(|entry| entry.id == id) {
            bail!("unknown journey `{id}`; run `journey list --all` to see journeys");
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let scanned_at = events::now_rfc3339()?;
    let mut lines = String::new();
    let mut out = Vec::new();
    for id in ids {
        let record = ScanRecord {
            journey: id.to_string(),
            scanned_at: scanned_at.clone(),
            note: note.clone(),
        };
        lines.push_str(&serde_json::to_string(&record)?);
        lines.push('\n');
        out.push(format!("recorded atlas scan of `{id}` at {scanned_at}"));
    }
    let log = storage::atlas_scan_log(home);
    storage::append_string(&log, &lines)?;
    out.push(format!("log: {}", log.display()));
    Ok(out.join("\n"))
}

/// Resolve `.` and `..` without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entry_ids() {
        let id = EntryId::parse("infra/k8s.md").unwrap();
        assert_eq!(id.id(), "infra/k8s");
        assert!(EntryId::parse("infra").is_err());
        assert!(EntryId::parse("a/b/c").is_err());
        assert!(EntryId::parse("../x").is_err());
        assert!(EntryId::parse("infra/..").is_err());
        assert!(EntryId::parse("/x").is_err());
    }

    #[test]
    fn import_line_is_relative_to_the_journey_folder() {
        let id = EntryId::parse("infra/k8s").unwrap();
        assert_eq!(id.import_line(), "@../../atlas/infra/k8s.md");
    }

    #[test]
    fn summaries() {
        assert_eq!(
            summary("---\ndescription: \"From front\"\n---\n# Heading\n").as_deref(),
            Some("From front")
        );
        assert_eq!(
            summary("---\ntags: x\n---\n# Heading\n").as_deref(),
            Some("Heading")
        );
        assert_eq!(summary("text\n# Heading\n").as_deref(), Some("Heading"));
        assert_eq!(summary("no heading\n"), None);
    }
}
