//! Turns a Project's sources into releases: a Keep a Changelog `CHANGELOG.md`
//! and the JSON of the GitLab Releases API.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate};
use serde::Deserialize;

/// One release as its source wrote it, before rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// `0.5.0`; `None` for the Unreleased section.
    pub version: Option<String>,
    pub date: Option<NaiveDate>,
    /// Where the release is published: the version's link reference in
    /// `CHANGELOG.md`, or the GitLab Release page.
    pub url: Option<String>,
    pub sections: Vec<Section>,
}

/// A Keep a Changelog section (`### Added`) or, for a GitLab Release, its
/// whole description under no heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: Option<String>,
    pub markdown: String,
}

impl Release {
    /// Whether there is anything to show.
    pub fn is_empty(&self) -> bool {
        self.sections.iter().all(|s| s.markdown.trim().is_empty())
    }
}

/// The releases of a Keep a Changelog file, newest first as written. Each
/// `## [version] - date` starts a release and each `###` a section. Link
/// reference definitions anywhere in the file give the version links and stay
/// available to every section, so `[ADR 0001][adr]` still resolves.
pub fn keep_a_changelog(text: &str) -> Vec<Release> {
    let text = text.replace("\r\n", "\n");
    let mut definitions = Vec::new();
    let mut references = HashMap::new();
    let mut in_fence = false;
    for line in text.lines() {
        if is_fence(line) {
            in_fence = !in_fence;
        } else if !in_fence && let Some((label, url)) = link_definition(line) {
            references.insert(label.to_lowercase(), url.to_owned());
            definitions.push(line.trim());
        }
    }
    let definitions = definitions.join("\n");

    let mut releases = Vec::new();
    let mut current: Option<(Release, Vec<RawSection<'_>>)> = None;
    in_fence = false;
    for line in text.lines() {
        if is_fence(line) {
            in_fence = !in_fence;
        }
        let heading = if in_fence { None } else { atx_heading(line) };
        match heading {
            Some((2, title)) => {
                releases.extend(current.take().map(|(r, s)| finish(r, s, &definitions)));
                current = Some((release_heading(title, &references), Vec::new()));
            }
            Some((3, title)) if current.is_some() => {
                if let Some((_, sections)) = &mut current {
                    sections.push((Some(strip_inline(title)), Vec::new()));
                }
            }
            Some((1, _)) => {
                releases.extend(current.take().map(|(r, s)| finish(r, s, &definitions)));
            }
            _ => {
                if let Some((_, sections)) = &mut current {
                    if !in_fence && link_definition(line).is_some() {
                        continue;
                    }
                    if sections.is_empty() {
                        sections.push((None, Vec::new()));
                    }
                    if let Some((_, lines)) = sections.last_mut() {
                        lines.push(line);
                    }
                }
            }
        }
    }
    releases.extend(current.take().map(|(r, s)| finish(r, s, &definitions)));
    releases.retain(|r| !r.is_empty());
    releases
}

/// A section's heading and its lines, while the file is read.
type RawSection<'a> = (Option<String>, Vec<&'a str>);

fn finish(mut release: Release, sections: Vec<RawSection<'_>>, definitions: &str) -> Release {
    release.sections = sections
        .into_iter()
        .filter_map(|(heading, lines)| {
            let body = lines.join("\n").trim().to_owned();
            (!body.is_empty()).then(|| Section {
                heading,
                markdown: if definitions.is_empty() {
                    body
                } else {
                    format!("{body}\n\n{definitions}")
                },
            })
        })
        .collect();
    release
}

/// `[0.5.0] - 2026-11-29`, `0.5.0 (2026-11-29)`, `[Unreleased]`.
fn release_heading(title: &str, references: &HashMap<String, String>) -> Release {
    let title = title.trim();
    let (label, rest, linked) = if let Some(inner) = title.strip_prefix('[') {
        match inner.split_once(']') {
            Some((label, rest)) => {
                // `[0.5.0](https://…)` carries its link inline.
                let (inline, rest) = rest
                    .strip_prefix('(')
                    .and_then(|r| r.split_once(')'))
                    .map_or((None, rest), |(url, rest)| (Some(url.to_owned()), rest));
                (label.trim(), rest, inline)
            }
            None => (inner, "", None),
        }
    } else {
        let end = title
            .find(|c: char| c.is_whitespace() || c == '(')
            .unwrap_or(title.len());
        (&title[..end], &title[end..], None)
    };
    let url = linked.or_else(|| references.get(&label.to_lowercase()).cloned());
    let version = if label.eq_ignore_ascii_case("unreleased") {
        None
    } else {
        Some(normalize_version(label))
    };
    Release {
        version,
        date: find_date(rest),
        url,
        sections: Vec::new(),
    }
}

/// The first `YYYY-MM-DD` in `text`.
fn find_date(text: &str) -> Option<NaiveDate> {
    let bytes = text.as_bytes();
    (0..bytes.len().saturating_sub(9)).find_map(|i| {
        let candidate = text.get(i..i + 10)?;
        let shape = candidate.bytes().enumerate().all(|(j, b)| match j {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
        shape
            .then(|| NaiveDate::parse_from_str(candidate, "%Y-%m-%d").ok())
            .flatten()
    })
}

/// `0.4.0` for `v0.4.0`, `pot-v0.4.0` or `pot 0.4.0`: the version starts at
/// the first digit that follows the start, a `v`, a `-`, `_`, `/` or a space.
pub fn normalize_version(raw: &str) -> String {
    let raw = raw.trim();
    let bytes = raw.as_bytes();
    let start = (0..bytes.len()).find(|&i| {
        bytes[i].is_ascii_digit()
            && (i == 0 || matches!(bytes[i - 1], b'v' | b'V' | b'-' | b'_' | b'/' | b' '))
    });
    start.map_or_else(|| raw.to_owned(), |i| raw[i..].to_owned())
}

/// `(level, text)` for an ATX heading line.
fn atx_heading(line: &str) -> Option<(usize, &str)> {
    if line.starts_with("    ") {
        return None;
    }
    let trimmed = line.trim_start();
    let level = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &trimmed[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some((level, rest.trim().trim_end_matches('#').trim_end()))
}

fn is_fence(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

/// `[label]: url` at the start of a line.
fn link_definition(line: &str) -> Option<(&str, &str)> {
    let inner = line.trim().strip_prefix('[')?;
    let (label, rest) = inner.split_once("]:")?;
    if label.is_empty() || label.starts_with('^') {
        return None;
    }
    let url = rest.split_whitespace().next()?;
    Some((label, url.trim_start_matches('<').trim_end_matches('>')))
}

/// A section heading as plain text (`**Added**` → `Added`).
fn strip_inline(text: &str) -> String {
    text.replace(['*', '`'], "").trim().to_owned()
}

/// One element of the GitLab Releases API response.
#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    released_at: Option<String>,
    #[serde(default)]
    upcoming_release: bool,
    #[serde(default, rename = "_links")]
    links: Option<ApiLinks>,
}

#[derive(Deserialize)]
struct ApiLinks {
    #[serde(rename = "self")]
    self_url: Option<String>,
}

/// The releases in a `GET /projects/:id/releases` response, newest first.
/// Upcoming releases are left out; the description becomes one section.
pub fn gitlab_releases(json: &str) -> anyhow::Result<Vec<Release>> {
    let mut api: Vec<ApiRelease> = serde_json::from_str(json)?;
    api.retain(|r| !r.upcoming_release);
    let mut releases: Vec<Release> = api
        .into_iter()
        .map(|r| Release {
            version: Some(normalize_version(&r.tag_name)),
            date: r
                .released_at
                .as_deref()
                .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
                .map(|d| d.date_naive()),
            url: r.links.and_then(|l| l.self_url),
            sections: r
                .description
                .map(|d| d.replace("\r\n", "\n").trim().to_owned())
                .filter(|d| !d.is_empty())
                .map(|markdown| Section {
                    heading: None,
                    markdown,
                })
                .into_iter()
                .collect(),
        })
        .collect();
    releases.sort_by_key(|r| std::cmp::Reverse(r.date));
    Ok(releases)
}

/// One list for a Project that reads both sources: every `CHANGELOG.md`
/// release, linked to its GitLab Release when one has the same version, then
/// the GitLab Releases the file doesn't mention, newest first with
/// Unreleased on top.
pub fn merge(file: Vec<Release>, releases: Vec<Release>) -> Vec<Release> {
    let mut by_version: HashMap<String, Release> = releases
        .into_iter()
        .filter_map(|r| r.version.clone().map(|v| (v, r)))
        .collect();
    let mut merged: Vec<Release> = file
        .into_iter()
        .map(|mut r| {
            if let Some(gitlab) = r.version.as_ref().and_then(|v| by_version.remove(v)) {
                r.url = gitlab.url.or(r.url);
                r.date = r.date.or(gitlab.date);
            }
            r
        })
        .collect();
    merged.extend(by_version.into_values());
    sort(&mut merged);
    merged
}

/// Unreleased first, then by date, newest first. A stable sort keeps the
/// source's own order between releases of the same day.
pub fn sort(releases: &mut [Release]) {
    releases.sort_by(|a, b| {
        a.version
            .is_some()
            .cmp(&b.version.is_some())
            .then_with(|| b.date.cmp(&a.date))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/changelog/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    fn date(s: &str) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
    }

    /// Mob's own Changelog is this repository's `CHANGELOG.md`: it must
    /// keep reading as Keep a Changelog, and the version in `Cargo.toml`
    /// must have its dated section (`scripts/release-notes.sh` checks the
    /// same for the tag).
    #[test]
    fn this_repositorys_changelog_has_the_crate_version() {
        let text =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/CHANGELOG.md")).unwrap();
        let releases = keep_a_changelog(&text);
        let current = releases
            .iter()
            .find(|r| r.version.as_deref() == Some(env!("CARGO_PKG_VERSION")))
            .expect("CHANGELOG.md has no section for the version in Cargo.toml");
        assert!(current.date.is_some(), "the section is not dated");
        assert!(!current.is_empty());
        assert!(
            current
                .url
                .as_deref()
                .is_some_and(|u| u.ends_with(&format!("/tags/v{}", env!("CARGO_PKG_VERSION")))),
            "{:?}",
            current.url
        );
    }

    #[test]
    fn pot_changelog_has_dated_versions_and_sections() {
        let releases = keep_a_changelog(&fixture("pot.CHANGELOG.md"));
        let versions: Vec<_> = releases
            .iter()
            .map(|r| r.version.as_deref().unwrap())
            .collect();
        assert_eq!(&versions[..3], ["0.5.0", "0.4.0", "0.3.1"]);
        let first = &releases[0];
        assert_eq!(first.date, date("2026-11-29"));
        let headings: Vec<_> = first
            .sections
            .iter()
            .map(|s| s.heading.as_deref().unwrap())
            .collect();
        assert_eq!(headings, ["Changed", "Added", "Removed"]);
        assert!(
            first.sections[0]
                .markdown
                .starts_with("- pot manages thread worktrees")
        );
        assert!(
            first.sections[2]
                .markdown
                .contains("worktrunk is no longer")
        );
        assert!(
            releases.iter().all(|r| r.date.is_some()),
            "every pot release is dated"
        );
    }

    #[test]
    fn unreleased_sections_have_no_version() {
        for name in [
            "ui.CHANGELOG.md",
            "rig.CHANGELOG.md",
            "analytics.CHANGELOG.md",
            "agency.CHANGELOG.md",
        ] {
            let releases = keep_a_changelog(&fixture(name));
            assert!(!releases.is_empty(), "{name} has no releases");
            assert_eq!(releases[0].version, None, "{name}");
            assert_eq!(releases[0].date, None, "{name}");
            assert!(
                releases[0]
                    .sections
                    .iter()
                    .any(|s| s.heading.as_deref() == Some("Added")),
                "{name} has no Added"
            );
        }
    }

    #[test]
    fn link_references_give_the_version_link() {
        let releases = keep_a_changelog(&fixture("analytics.CHANGELOG.md"));
        assert_eq!(
            releases[0].url.as_deref(),
            Some("https://gitlab.techtailors.net/slopkit/analytics/-/commits/main")
        );
        assert!(
            !releases[0]
                .sections
                .last()
                .unwrap()
                .markdown
                .starts_with("[Unreleased]:"),
            "the definition is not a section of its own"
        );
    }

    #[test]
    fn headings_in_code_blocks_are_not_releases() {
        let text = "# Changelog\n\n## [1.0.0] - 2026-01-02\n\n### Added\n\n```md\n## [9.9.9] - 2020-01-01\n```\n\n## 0.9.0 (2025-12-30)\n\n- Old.\n";
        let releases = keep_a_changelog(text);
        assert_eq!(releases.len(), 2);
        assert!(releases[0].sections[0].markdown.contains("## [9.9.9]"));
        assert_eq!(releases[1].version.as_deref(), Some("0.9.0"));
        assert_eq!(releases[1].date, date("2025-12-30"));
        assert_eq!(releases[1].sections[0].heading, None);
    }

    #[test]
    fn empty_releases_are_dropped() {
        let releases = keep_a_changelog(
            "# Changelog\n\n## [Unreleased]\n\n## [1.0.0] - 2026-01-02\n\n### Fixed\n\n- A bug.\n",
        );
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].version.as_deref(), Some("1.0.0"));
    }

    #[test]
    fn versions_lose_their_tag_prefix() {
        assert_eq!(normalize_version("v1.2.3"), "1.2.3");
        assert_eq!(normalize_version("pot-v0.4.0"), "0.4.0");
        assert_eq!(normalize_version("hunt 0.1.0"), "0.1.0");
        assert_eq!(normalize_version("1.0.0-rc.1"), "1.0.0-rc.1");
        assert_eq!(normalize_version("x86"), "x86");
    }

    #[test]
    fn gitlab_releases_parse_from_the_api() {
        let push = gitlab_releases(&fixture("push.releases.json")).unwrap();
        assert_eq!(push.len(), 17);
        assert_eq!(push[0].version.as_deref(), Some("1.2.3"));
        assert_eq!(push[0].date, date("2026-08-26"));
        assert_eq!(
            push[0].url.as_deref(),
            Some("https://gitlab.techtailors.net/slopkit/push/-/releases/1.2.3")
        );
        assert!(push.windows(2).all(|w| w[0].date >= w[1].date));

        let pot = gitlab_releases(&fixture("pot.releases.json")).unwrap();
        assert_eq!(pot[0].version.as_deref(), Some("0.4.0"));
        assert!(pot[0].sections[0].markdown.starts_with("# pot 0.4.0"));

        for name in [
            "hunt.releases.json",
            "jetlag.releases.json",
            "decoy.releases.json",
        ] {
            let releases = gitlab_releases(&fixture(name)).unwrap();
            assert!(!releases.is_empty(), "{name}");
            assert!(
                releases
                    .iter()
                    .all(|r| r.version.is_some() && r.date.is_some())
            );
        }
        assert_eq!(gitlab_releases("[]").unwrap(), []);
        assert!(gitlab_releases("{\"message\":\"404\"}").is_err());
    }

    #[test]
    fn both_sources_merge_by_version() {
        let file = keep_a_changelog(&fixture("pot.CHANGELOG.md"));
        let releases = gitlab_releases(&fixture("pot.releases.json")).unwrap();
        let file_count = file.len();
        let merged = merge(file, releases);
        assert_eq!(
            merged.len(),
            file_count,
            "every GitLab Release is in the file"
        );
        let v040 = merged
            .iter()
            .find(|r| r.version.as_deref() == Some("0.4.0"))
            .unwrap();
        assert_eq!(
            v040.url.as_deref(),
            Some("https://gitlab.techtailors.net/slopkit/pot/-/releases/pot-v0.4.0")
        );
        assert_eq!(v040.sections[0].heading.as_deref(), Some("Added"));

        let extra = merge(
            keep_a_changelog("## [Unreleased]\n\n- Soon.\n\n## [1.0.0] - 2026-01-01\n\n- One.\n"),
            gitlab_releases(
                r#"[{"tag_name":"v1.1.0","description":"Two","released_at":"2026-02-01T00:00:00Z"}]"#,
            )
            .unwrap(),
        );
        let order: Vec<_> = extra.iter().map(|r| r.version.as_deref()).collect();
        assert_eq!(order, [None, Some("1.1.0"), Some("1.0.0")]);
    }
}
