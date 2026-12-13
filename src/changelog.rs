//! Changelog rendering and in-place editing of CHANGELOG.md.

use crate::cli::Cli;
use crate::commits::{classify, Entry, ParsedCommit};
use crate::config::Config;
use crate::git::{commits_between, CommitInfo};
use crate::links::RepoInfo;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Section order defined by Keep a Changelog 1.0.0.
const SECTION_ORDER: [Entry; 6] = [
    Entry::Added,
    Entry::Changed,
    Entry::Deprecated,
    Entry::Removed,
    Entry::Fixed,
    Entry::Security,
];

pub const CHANGELOG_FILE: &str = "CHANGELOG.md";

/// Collect and classify commits, grouped by section.
pub fn collect_grouped(
    commits: &[CommitInfo],
    config: &Config,
) -> BTreeMap<Entry, Vec<ParsedCommit>> {
    let mut grouped: BTreeMap<Entry, Vec<ParsedCommit>> = BTreeMap::new();
    for commit in commits {
        if let Some(parsed) = classify(commit, config) {
            grouped
                .entry(parsed.entry.clone())
                .or_default()
                .push(parsed);
        }
    }
    grouped
}

/// Render the `[Unreleased]` section markdown.
pub fn render_unreleased(grouped: &BTreeMap<Entry, Vec<ParsedCommit>>, title: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("## {}\n\n", title));
    for entry in SECTION_ORDER {
        if let Some(items) = grouped.get(&entry) {
            if !items.is_empty() {
                out.push_str(&format!("### {}\n", entry.heading()));
                for line in render_section(items) {
                    out.push_str(&line);
                    out.push('\n');
                }
                out.push('\n');
            }
        }
    }

    if let Some(items) = grouped.get(&Entry::Uncategorized) {
        if !items.is_empty() {
            out.push_str("### Uncategorized\n");
            for line in render_section(items) {
                out.push_str(&line);
                out.push('\n');
            }
            out.push('\n');
        }
    }

    out
}

/// Keep a Changelog link reference block, e.g.
/// `[3.2.0]: https://github.com/org/repo/compare/v3.1.0...v3.2.0`.
fn render_link_refs(links: &[(String, String)]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for (id, url) in links {
        out.push_str(&format!("[{}]: {}\n", id, url));
    }
    out
}

/// Merge link references into a changelog document: existing trailing
/// `[id]: url` lines are kept, entries from `new_links` override them, and
/// the merged block is re-appended at the end.
fn merge_link_refs(existing: &str, new_links: &[(String, String)]) -> String {
    let (base, mut merged) = split_link_refs(existing);
    for (id, url) in new_links {
        if let Some(slot) = merged.iter_mut().find(|(existing_id, _)| existing_id == id) {
            slot.1 = url.clone();
        } else {
            merged.push((id.clone(), url.clone()));
        }
    }
    if merged.is_empty() {
        return base;
    }
    let trimmed = base.trim_end_matches('\n');
    if trimmed.is_empty() {
        return render_link_refs(&merged);
    }
    format!("{}\n\n{}", trimmed, render_link_refs(&merged))
}

/// Split a document into (body, link refs) where link refs are the trailing
/// run of `[id]: url` lines, ignoring blank lines in between.
fn split_link_refs(content: &str) -> (String, Vec<(String, String)>) {
    let lines: Vec<&str> = content.lines().collect();
    let mut refs = Vec::new();
    let mut end = lines.len();
    let mut i = lines.len();
    while i > 0 {
        let line = lines[i - 1];
        if line.trim().is_empty() {
            i -= 1;
            continue;
        }
        match parse_link_ref(line) {
            Some((id, url)) => {
                refs.push((id, url));
                end = i - 1;
                i -= 1;
            }
            None => break,
        }
    }
    refs.reverse();
    let body = lines[..end].join("\n");
    let body = if content.ends_with('\n') && !body.is_empty() {
        format!("{}\n", body)
    } else {
        body
    };
    (body, refs)
}

/// Parse one `[id]: url` reference line.
fn parse_link_ref(line: &str) -> Option<(String, String)> {
    let line = line.trim_start();
    let rest = line.strip_prefix('[')?;
    let close = rest.find("]: ")?;
    let id = &rest[..close];
    if id.is_empty() || id.contains('[') {
        return None;
    }
    let url = rest[close + 3..].trim();
    if url.is_empty() {
        return None;
    }
    Some((id.to_string(), url.to_string()))
}

/// Render one section: breaking changes stay top-level, everything else is
/// grouped by Conventional Commit scope. Commits that share a scope become one
/// `- **scope**:` bullet with nested items; a scope used once stays inline.
fn render_section(items: &[ParsedCommit]) -> Vec<String> {
    let mut lines = Vec::new();

    // Breaking changes first, each as its own bullet.
    for commit in items.iter().filter(|c| c.breaking) {
        lines.push(format!("- **BREAKING:** {}", commit.subject));
        if let Some(desc) = &commit.breaking_description {
            lines.push(format!("  {}", desc.trim_end_matches('.')));
        }
    }

    // Group the rest by scope, in order of first appearance.
    let mut order: Vec<Option<String>> = Vec::new();
    let mut groups: BTreeMap<Option<String>, Vec<&ParsedCommit>> = BTreeMap::new();
    for commit in items.iter().filter(|c| !c.breaking) {
        let key = commit.scope.clone();
        if !order.contains(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(commit);
    }

    for scope in order {
        let members = &groups[&scope];
        let scope_bullet = match &scope {
            Some(name) => format!("**{}**", name),
            None => continue, // unscoped commits render as plain bullets below
        };
        if members.len() == 1 {
            lines.push(format!("- {}: {}", scope_bullet, members[0].subject));
        } else {
            lines.push(format!("- {}:", scope_bullet));
            for commit in members {
                lines.push(format!("    - {}", commit.subject));
            }
        }
    }

    // Unscoped commits last, as plain bullets.
    if let Some(plain) = groups.get(&None) {
        for commit in plain {
            lines.push(format!("- {}", commit.subject));
        }
    }

    lines
}

/// `suggest` subcommand: semver bump suggestion from commit types.
pub fn run_suggest(repo_path: &Path) -> Result<()> {
    // Latest tag must be a version tag to base the bump on.
    let repo = git2::Repository::open(repo_path)?;
    let (tag_name, _) = crate::git::latest_tag(&repo)?
        .ok_or_else(|| anyhow::anyhow!("no tags found in repository"))?;

    let current = semver::Version::parse(tag_name.trim_start_matches('v'))
        .map_err(|_| anyhow::anyhow!("latest tag '{}' is not a semantic version", tag_name))?;

    let commits = commits_between(repo_path, None, None)?;
    let config = Config::load(repo_path)?;
    let mut bump = Bump::Patch;
    for commit in &commits {
        match classify(commit, &config) {
            None => continue,
            Some(parsed) if parsed.breaking => bump = Bump::Major,
            Some(parsed) if parsed.entry == Entry::Added => bump = bump.max(Bump::Minor),
            Some(parsed) if parsed.entry == Entry::Fixed => bump = bump.max(Bump::Patch),
            Some(parsed) if parsed.entry == Entry::Removed => bump = bump.max(Bump::Minor),
            _ => {}
        }
    }

    let next = semver::Version {
        major: current.major + if bump == Bump::Major { 1 } else { 0 },
        minor: if bump == Bump::Major {
            0
        } else {
            current.minor + if bump == Bump::Minor { 1 } else { 0 }
        },
        patch: if bump == Bump::Patch {
            current.patch + 1
        } else {
            0
        },
        pre: semver::Prerelease::EMPTY,
        build: semver::BuildMetadata::EMPTY,
    };
    println!("{}", next);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Bump {
    Patch,
    Minor,
    Major,
}
/// `--all`: render the full history, one section per tag.
pub fn run_all(repo_path: &Path) -> Result<()> {
    let config = Config::load(repo_path)?;
    let repo_info = RepoInfo::resolve(repo_path, &config);
    let repo = git2::Repository::open(repo_path)?;
    let tag_names = repo.tag_names(None)?;
    if tag_names.is_empty() {
        anyhow::bail!("no tags found in repository");
    }

    // Collect tags with their target commit times, sorted by semver ascending.
    let mut tags: Vec<(semver::Version, String, i64)> = Vec::new();
    let mut untagged: Option<(i64, String)> = None;
    for name in tag_names.iter() {
        let name = name.unwrap();
        let reference = repo.find_reference(&format!("refs/tags/{}", name))?;
        let commit = reference.peel_to_commit()?;
        let time = commit.time().seconds();
        match semver::Version::parse(name.trim_start_matches('v')) {
            Ok(version) => tags.push((version, name.to_string(), time)),
            Err(_) => {
                untagged = Some(match untagged {
                    Some((t, _)) if t >= time => untagged.unwrap(),
                    _ => (time, name.to_string()),
                });
            }
        }
    }
    if let Some((_, name)) = untagged {
        eprintln!("warning: ignoring non-semver tag '{}'", name);
    }
    tags.sort();

    // Newest first, oldest section last.
    let mut sections: Vec<(String, String)> = Vec::new(); // (title, markdown)

    // [Unreleased]: commits after the newest tag.
    let newest_ref = format!("refs/tags/{}", tags.last().map(|(_, n, _)| n).unwrap());
    let newest = repo.find_reference(&newest_ref)?.peel_to_commit()?;
    let newest_sha = newest.id().to_string();
    let commits = commits_between(repo_path, Some(newest_sha.as_str()), None)?;
    let grouped = collect_grouped(&commits, &config);
    if grouped.values().any(|v| !v.is_empty()) {
        sections.push((
            "[Unreleased]".to_string(),
            render_unreleased(&grouped, "[Unreleased]"),
        ));
    }

    // One section per tag: commits between the previous tag and this one.
    for (i, (_, name, time)) in tags.iter().enumerate().rev() {
        let from_oid = if i == 0 {
            None
        } else {
            Some(tags[i - 1].1.clone())
        };
        let start = match from_oid {
            Some(ref name) => Some(
                repo.find_reference(&format!("refs/tags/{}", name))?
                    .peel_to_commit()?
                    .id(),
            ),
            None => None, // whole history for the first tag
        };
        let end = repo
            .find_reference(&format!("refs/tags/{}", name))?
            .peel_to_commit()?
            .id();
        let commits = crate::git::commits_between_objects(&repo, start, Some(end))?;
        let grouped = collect_grouped(&commits, &config);
        let (y, m, d) = civil_from_days(time.div_euclid(86_400));
        sections.push((
            name.clone(),
            render_unreleased(
                &grouped,
                &format!("[{}] - {:04}-{:02}-{:02}", name, y, m, d),
            ),
        ));
    }

    let mut out = String::new();
    out.push_str(scaffold_header());

    // Keep a Changelog link reference block: [unreleased] then tags, newest first.
    let mut link_refs: Vec<(String, String)> = Vec::new();
    if let Some(info) = &repo_info {
        let newest_tag = tags.last().map(|(_, n, _)| n).unwrap();
        if sections.iter().any(|(title, _)| title == "[Unreleased]") {
            link_refs.push((
                "unreleased".to_string(),
                info.unreleased_url(Some(newest_tag)),
            ));
        }
        for (i, (_, name, _)) in tags.iter().enumerate().rev() {
            let prev = if i == 0 {
                None
            } else {
                Some(tags[i - 1].1.as_str())
            };
            link_refs.push((name.clone(), info.compare_url(prev, name)));
        }
    }

    for (_, markdown) in &sections {
        out.push_str(markdown);
    }
    out.push_str(&render_link_refs(&link_refs));
    print!("{}", out);
    Ok(())
}

/// Default command: generate the [Unreleased] section from git commits.
pub fn run_generate(cli: &Cli, repo_path: &Path) -> Result<()> {
    let config = Config::load(repo_path)?;
    let repo_info = RepoInfo::resolve(repo_path, &config);
    let commits = commits_between(repo_path, cli.from.as_deref(), cli.to.as_deref())?;
    let grouped = collect_grouped(&commits, &config);
    let mut markdown = render_unreleased(&grouped, "[Unreleased]");

    // [Unreleased] compare link, when the repository is linkable.
    if let Some(info) = &repo_info {
        let repo = git2::Repository::open(repo_path)?;
        let tag = crate::git::latest_tag(&repo)?.map(|(name, _)| name);
        if let Some(tag) = tag {
            markdown.push('\n');
            markdown.push_str(&render_link_refs(&[(
                "unreleased".to_string(),
                info.unreleased_url(Some(&tag)),
            )]));
        }
    }

    print!("{}", markdown);
    Ok(())
}

/// `init` subcommand: scaffold a fresh CHANGELOG.md.
pub fn run_init(repo_path: &Path, force: bool, with_history: bool, cli: &Cli) -> Result<()> {
    let path = repo_path.join(CHANGELOG_FILE);
    if path.exists() && !force {
        anyhow::bail!(
            "{} already exists; use --force to overwrite it, or run the default command to fill [Unreleased]",
            path.display()
        );
    }

    let config = Config::load(repo_path)?;
    let repo_info = RepoInfo::resolve(repo_path, &config);
    let mut content = scaffold_header().to_string();

    if with_history {
        // Header only; the history fills [Unreleased] below.
        let commits = commits_between(repo_path, cli.from.as_deref(), cli.to.as_deref())?;
        let grouped = collect_grouped(&commits, &config);
        content.push_str(&render_unreleased(&grouped, "[Unreleased]"));
        if let Some(info) = &repo_info {
            let repo = git2::Repository::open(repo_path)?;
            let tag = crate::git::latest_tag(&repo)?.map(|(name, _)| name);
            if let Some(tag) = tag {
                content.push('\n');
                content.push_str(&render_link_refs(&[(
                    "unreleased".to_string(),
                    info.unreleased_url(Some(&tag)),
                )]));
            }
        }
    } else {
        content.push_str(&empty_unreleased());
    }

    std::fs::write(&path, content)
        .with_context(|| format!("failed to write {}", path.display()))?;
    eprintln!("Created {}", path.display());
    Ok(())
}

/// Header lines of a fresh CHANGELOG.md, without the [Unreleased] section.
fn scaffold_header() -> &'static str {
    "# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

"
}

/// Empty [Unreleased] section with all Keep a Changelog headings.
fn empty_unreleased() -> String {
    let mut out = String::from("## [Unreleased]\n\n");
    for heading in [
        "Added",
        "Changed",
        "Deprecated",
        "Removed",
        "Fixed",
        "Security",
    ] {
        out.push_str(&format!("### {}\n\n", heading));
    }
    out
}

/// `--in-place`: splice the generated section into the existing CHANGELOG.md.
pub fn run_in_place(cli: &Cli, repo_path: &Path) -> Result<()> {
    let path = locate_changelog(repo_path)?;
    let existing = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;

    let config = Config::load(repo_path)?;
    let repo_info = RepoInfo::resolve(repo_path, &config);
    let commits = commits_between(repo_path, cli.from.as_deref(), cli.to.as_deref())?;
    let grouped = collect_grouped(&commits, &config);

    // With --release, the new content goes into a release section; otherwise Unreleased.
    let updated = match &cli.release {
        Some(version) => {
            let today = chrono_date();
            let new_section = empty_unreleased();
            // Linked repositories use the bracketed Keep a Changelog heading.
            let heading = if repo_info.is_some() {
                format!("[{}] - {}", version, today)
            } else {
                format!("{} - {}", version, today)
            };

            // Work on the body without the trailing reference block, so the
            // renamed section does not swallow it and duplicate links.
            let (base, existing_refs) = split_link_refs(&existing);
            let release = replace_unreleased_with_version(&base, &heading, &new_section)?;

            // Link the new release heading and point [unreleased] at the new tag.
            let mut link_updates = existing_refs;
            if let Some(info) = &repo_info {
                let prev = previous_tag(repo_path, version)?;
                // Match the existing tag prefix convention (e.g. "v" prefixes).
                let tag_name = if prev.as_deref().is_some_and(|t| t.starts_with('v'))
                    && !version.starts_with('v')
                {
                    format!("v{}", version)
                } else {
                    version.clone()
                };
                link_updates.push((
                    "unreleased".to_string(),
                    info.unreleased_url(Some(tag_name.as_str())),
                ));
                link_updates.push((
                    version.clone(),
                    info.compare_url(prev.as_deref(), tag_name.as_str()),
                ));
            }
            merge_link_refs(&release, &link_updates)
        }
        None => {
            let markdown = render_unreleased(&grouped, "[Unreleased]");
            match replace_unreleased(&existing, &markdown) {
                Ok(spliced) => {
                    // Refresh the [unreleased] compare link.
                    let mut link_updates: Vec<(String, String)> = Vec::new();
                    if let Some(info) = &repo_info {
                        let repo = git2::Repository::open(repo_path)?;
                        let tag = crate::git::latest_tag(&repo)?.map(|(name, _)| name);
                        if let Some(tag) = tag {
                            link_updates
                                .push(("unreleased".to_string(), info.unreleased_url(Some(&tag))));
                        }
                    }
                    merge_link_refs(&spliced, &link_updates)
                }
                Err(_) => {
                    anyhow::bail!(
                        "no '## [Unreleased]' section found in {}; run 'changelog init' first",
                        path.display()
                    )
                }
            }
        }
    };

    if cli.dry_run {
        print_diff(&existing, &updated);
        eprintln!("--dry-run: no changes written");
        return Ok(());
    }

    std::fs::write(&path, updated)
        .with_context(|| format!("failed to write {}", path.display()))?;
    eprintln!("Updated {}", path.display());
    Ok(())
}

/// Locate CHANGELOG.md in the repo root.
fn locate_changelog(repo_path: &Path) -> Result<PathBuf> {
    let path = repo_path.join(CHANGELOG_FILE);
    if path.exists() {
        Ok(path)
    } else {
        anyhow::bail!("{} not found; run 'changelog init' first", path.display())
    }
}

/// Replace the `[Unreleased]` section content with `new_section`.
fn replace_unreleased(existing: &str, new_section: &str) -> Result<String> {
    match find_unreleased_range(existing) {
        Some((start, end)) => {
            let mut updated = String::with_capacity(existing.len() + new_section.len());
            updated.push_str(&existing[..start]);
            updated.push_str(new_section);
            updated.push_str(&existing[end..]);
            Ok(updated)
        }
        None => Err(anyhow::anyhow!("no Unreleased section")),
    }
}

/// Rename `[Unreleased]` to a release heading, insert a fresh Unreleased above it.
fn replace_unreleased_with_version(
    existing: &str,
    release_heading: &str,
    new_unreleased: &str,
) -> Result<String> {
    let (start, end) = find_unreleased_range(existing).ok_or_else(|| {
        anyhow::anyhow!("no '## [Unreleased]' section found; run 'changelog init' first")
    })?;
    let unreleased_body = existing[start..end].to_string();
    let release_body =
        unreleased_body.replace("## [Unreleased]", &format!("## {}", release_heading));

    // Newest first: the fresh [Unreleased] sits above the renamed release.
    let mut updated =
        String::with_capacity(existing.len() + release_body.len() + new_unreleased.len());
    updated.push_str(&existing[..start]);
    updated.push_str(new_unreleased);
    updated.push_str(&release_body);
    updated.push_str(&existing[end..]);
    Ok(updated)
}

/// Find the byte range of the `## [Unreleased]` section (heading inclusive,
/// next `## ` heading exclusive). The end index points at the next `## `.
fn find_unreleased_range(content: &str) -> Option<(usize, usize)> {
    let start = content.find("## [Unreleased]")?;
    let after = &content[start + 1..];
    let end = match after.find("\n## ") {
        Some(pos) => start + 1 + pos + 1, // past the newline, at the next heading
        None => content.len(),
    };
    Some((start, end))
}

/// LCS-based line diff for --dry-run output.
fn print_diff(existing: &str, updated: &str) {
    let old: Vec<&str> = existing.lines().collect();
    let new: Vec<&str> = updated.lines().collect();
    let n = old.len();
    let m = new.len();

    // LCS length table.
    let mut table = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }

    // Walk the table, printing changed lines with context lines around hunks.
    let (mut i, mut j) = (0usize, 0usize);
    let mut in_hunk = false;
    let mut gap = 0usize;
    while i < n && j < m {
        if old[i] == new[j] {
            if in_hunk {
                println!("  {}", old[i]);
                gap += 1;
                if gap >= 3 {
                    in_hunk = false;
                }
            }
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            if !in_hunk {
                println!("@@ changelog @@");
                in_hunk = true;
            }
            gap = 0;
            println!("-{}", old[i]);
            i += 1;
        } else {
            if !in_hunk {
                println!("@@ changelog @@");
                in_hunk = true;
            }
            gap = 0;
            println!("+{}", new[j]);
            j += 1;
        }
    }
    for line in &old[i..] {
        if !in_hunk {
            println!("@@ changelog @@");
            in_hunk = true;
        }
        println!("-{}", line);
    }
    for line in &new[j..] {
        if !in_hunk {
            println!("@@ changelog @@");
            in_hunk = true;
        }
        println!("+{}", line);
    }
}

/// The highest semver tag strictly below `version`, for compare links.
/// Returns `None` when `version` is the first release.
fn previous_tag(repo_path: &Path, version: &str) -> Result<Option<String>> {
    let repo = git2::Repository::open(repo_path)?;
    let current = semver::Version::parse(version.trim_start_matches('v'))
        .map_err(|_| anyhow::anyhow!("release version '{}' is not a semantic version", version))?;

    let mut best: Option<(semver::Version, String)> = None;
    for name in repo.tag_names(None)?.iter() {
        let name = name.unwrap();
        if let Ok(v) = semver::Version::parse(name.trim_start_matches('v')) {
            if v >= current {
                continue;
            }
            if best.as_ref().is_none_or(|(best_v, _)| v > *best_v) {
                best = Some((v, name.to_string()));
            }
        }
    }
    Ok(best.map(|(_, name)| name))
}

/// Today's date as YYYY-MM-DD.
pub fn chrono_date() -> String {
    // Avoid pulling chrono for one date: use std::time and manual formatting via
    // a tiny days-since-epoch conversion.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let days = secs / 86_400;
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// Howard Hinnant's civil_from_days algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splice_replaces_unreleased_body() {
        let existing =
            "header\n\n## [Unreleased]\n\n### Added\n- old thing\n\n## [1.0.0]\n### Added\n- v1\n";
        let new_section = "## Unreleased\n\n### Fixed\n- new fix\n\n";
        let updated = replace_unreleased(existing, new_section).unwrap();
        assert!(updated.contains("### Fixed\n- new fix"));
        assert!(!updated.contains("old thing"));
        assert!(updated.contains("## [1.0.0]\n### Added\n- v1"));
    }

    #[test]
    fn unreleased_at_end_of_file() {
        let existing = "header\n\n## [Unreleased]\n\n### Added\n- thing\n";
        let new_section = "## Unreleased\n\n### Fixed\n- fix\n\n";
        let updated = replace_unreleased(existing, new_section).unwrap();
        assert!(updated.ends_with("### Fixed\n- fix\n\n"));
    }

    fn commit(scope: Option<&str>, subject: &str, breaking: bool) -> ParsedCommit {
        ParsedCommit {
            entry: Entry::Added,
            subject: subject.to_string(),
            breaking,
            breaking_description: None,
            scope: scope.map(String::from),
        }
    }

    #[test]
    fn grouped_by_scope() {
        let items = vec![
            commit(Some("git"), "add auto colors", false),
            commit(Some("git"), "add git scopes", false),
            commit(Some("cicd"), "add lint check", false),
            commit(None, "add loose change", false),
        ];
        assert_eq!(
            render_section(&items),
            vec![
                "- **git**:".to_string(),
                "    - add auto colors".to_string(),
                "    - add git scopes".to_string(),
                "- **cicd**: add lint check".to_string(),
                "- add loose change".to_string(),
            ]
        );
    }

    #[test]
    fn version_release_renames_and_inserts() {
        let existing = "header\n\n## [Unreleased]\n\n### Added\n- thing\n\n";
        let new_unreleased = "## Unreleased\n\n### Fixed\n- fix\n\n";
        let updated =
            replace_unreleased_with_version(existing, "1.2.3 - 2026-11-17", new_unreleased)
                .unwrap();
        assert!(updated.contains("## 1.2.3 - 2026-11-17"));
        assert!(updated.contains("### Added\n- thing"));
        assert!(updated.contains("### Fixed\n- fix"));
        // Newest first: the fresh Unreleased section sits above the release.
        let unreleased_pos = updated.find("## Unreleased").unwrap();
        let release_pos = updated.find("## 1.2.3").unwrap();
        assert!(unreleased_pos < release_pos);
    }

    #[test]
    fn empty_unreleased_has_blank_lines_between_headings() {
        let template = empty_unreleased();
        assert!(template.contains("### Added\n\n### Changed"));
        assert!(template.starts_with("## [Unreleased]\n\n"));
        assert!(template.ends_with("### Security\n\n"));
    }

    #[test]
    fn link_refs_rendered_as_block() {
        let links = vec![
            (
                "unreleased".to_string(),
                "https://x/repo/compare/v1.0.0...HEAD".to_string(),
            ),
            (
                "1.0.0".to_string(),
                "https://x/repo/commits/v1.0.0".to_string(),
            ),
        ];
        assert_eq!(
            render_link_refs(&links),
            "[unreleased]: https://x/repo/compare/v1.0.0...HEAD\n[1.0.0]: https://x/repo/commits/v1.0.0\n"
        );
        assert_eq!(render_link_refs(&[]), "");
    }

    #[test]
    fn merge_appends_when_no_existing_refs() {
        let existing = "## [1.0.0]\n\n### Fixed\n- fix\n\n";
        let updated = merge_link_refs(
            existing,
            &[(
                "unreleased".to_string(),
                "https://x/compare/v1.0.0...HEAD".to_string(),
            )],
        );
        assert!(updated.ends_with("\n\n[unreleased]: https://x/compare/v1.0.0...HEAD\n"));
        assert!(updated.starts_with("## [1.0.0]"));
    }

    #[test]
    fn merge_overrides_and_keeps_existing_refs() {
        let existing = "## [1.0.0]\n\n### Fixed\n- fix\n\n\
[1.0.0]: https://x/old\n[unreleased]: https://x/stale\n";
        let updated = merge_link_refs(
            existing,
            &[("unreleased".to_string(), "https://x/new".to_string())],
        );
        assert!(updated.contains("[unreleased]: https://x/new"));
        assert!(!updated.contains("stale"));
        assert!(updated.contains("[1.0.0]: https://x/old"));
    }

    #[test]
    fn split_finds_trailing_ref_block() {
        let (body, refs) =
            split_link_refs("## [1.0.0]\n\n### Fixed\n- fix\n\n[1.0.0]: https://x/c\n\n\n");
        assert_eq!(body, "## [1.0.0]\n\n### Fixed\n- fix\n\n");
        assert_eq!(refs, vec![("1.0.0".to_string(), "https://x/c".to_string())]);
    }

    #[test]
    fn plain_headings_are_not_link_refs() {
        assert!(parse_link_ref("## [1.0.0] - 2026-01-01").is_none());
        assert!(parse_link_ref("- **scope**: text").is_none());
        assert!(parse_link_ref("[1.0.0]: https://x").is_some());
    }
}
