//! Markdown to safe HTML, on the server. Release notes come from other
//! repositories, so everything goes through an allowlist (ammonia), links
//! leave with `rel="noopener noreferrer nofollow"`, and images become links:
//! the hub never loads an image from someone else's server.

use std::{collections::HashSet, sync::LazyLock};

use ammonia::{Builder, UrlRelative};
use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use url::Url;

use super::parse::Release;

/// The HTML of a release: each section under an `<h3>`, its own headings
/// moved below that.
pub fn release_html(release: &Release, base: Option<&Url>) -> String {
    let mut out = String::new();
    for section in &release.sections {
        if let Some(heading) = &section.heading {
            out.push_str("<h3>");
            out.push_str(&escape(heading));
            out.push_str("</h3>\n");
        }
        let top = if section.heading.is_some() { 4 } else { 3 };
        out.push_str(&markdown_html(
            &section.markdown,
            top,
            release.version.as_deref(),
        ));
    }
    sanitize(&out, base)
}

/// The first paragraph or list item of a release as inline HTML (only
/// `<code>` survives), cut at about `limit` characters.
pub fn release_summary(release: &Release, limit: usize) -> String {
    for section in &release.sections {
        let summary = first_block(&section.markdown, limit);
        if !summary.is_empty() {
            return summary;
        }
    }
    String::new()
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Renders `markdown`, with its shallowest heading at `<h{top}>`. A leading
/// heading that only names the version (`# pot 0.4.0`) is dropped, since
/// the release already shows it.
fn markdown_html(markdown: &str, top: u8, version: Option<&str>) -> String {
    let events: Vec<Event<'_>> = Parser::new_ext(markdown, options()).collect();
    let mut skip_until = None;
    if let (Some(version), Some(Event::Start(Tag::Heading { .. }))) = (version, events.first()) {
        let end = events
            .iter()
            .position(|e| matches!(e, Event::End(TagEnd::Heading(_))))
            .unwrap_or(0);
        let text: String = events[..end]
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
                _ => None,
            })
            .collect();
        if text.contains(version) && text.len() <= version.len() + 40 {
            skip_until = Some(end);
        }
    }

    let shallowest = events
        .iter()
        .enumerate()
        .filter(|(i, _)| skip_until.is_none_or(|end| *i > end))
        .filter_map(|(_, e)| match e {
            Event::Start(Tag::Heading { level, .. }) => Some(*level as u8),
            _ => None,
        })
        .min()
        .unwrap_or(1);
    let shift = |level: HeadingLevel| -> HeadingLevel {
        let n = (level as u8 - shallowest + top).min(6);
        HeadingLevel::try_from(usize::from(n)).unwrap_or(HeadingLevel::H6)
    };

    let mut out_events = Vec::with_capacity(events.len());
    let mut image_open = false;
    let mut image_has_text = false;
    let mut image_url = CowStr::Borrowed("");
    for (i, event) in events.into_iter().enumerate() {
        if skip_until.is_some_and(|end| i <= end) {
            continue;
        }
        let event = match event {
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => Event::Start(Tag::Heading {
                level: shift(level),
                id,
                classes,
                attrs,
            }),
            Event::End(TagEnd::Heading(level)) => Event::End(TagEnd::Heading(shift(level))),
            // An image is shown as a link to it.
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                image_open = true;
                image_has_text = false;
                image_url = dest_url.clone();
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                })
            }
            Event::End(TagEnd::Image) => {
                image_open = false;
                if !image_has_text {
                    out_events.push(Event::Text(image_url.clone()));
                }
                Event::End(TagEnd::Link)
            }
            Event::Text(text) => {
                if image_open && !text.trim().is_empty() {
                    image_has_text = true;
                }
                Event::Text(text)
            }
            other => other,
        };
        out_events.push(event);
    }
    let mut out = String::new();
    html::push_html(&mut out, out_events.into_iter());
    out
}

/// The text of the first paragraph or list item, with inline code kept.
fn first_block(markdown: &str, limit: usize) -> String {
    let mut depth = 0usize;
    let mut started = false;
    let mut out = String::new();
    let mut visible = 0usize;
    for event in Parser::new_ext(markdown, options()) {
        match event {
            Event::Start(Tag::Paragraph | Tag::Item) if !started => {
                started = true;
                depth = 1;
            }
            Event::Start(Tag::List(_) | Tag::CodeBlock(_) | Tag::Table(_)) if started => break,
            Event::Start(_) if started => depth += 1,
            Event::End(TagEnd::Paragraph | TagEnd::Item) if started && depth == 1 => break,
            Event::End(_) if started => depth = depth.saturating_sub(1),
            Event::Text(text) if started => {
                let (cut, done) = take_chars(&text, limit.saturating_sub(visible));
                visible += cut.chars().count();
                out.push_str(&escape(cut));
                if done {
                    out.push('…');
                    break;
                }
            }
            Event::Code(code) if started => {
                visible += code.chars().count();
                out.push_str("<code>");
                out.push_str(&escape(&code));
                out.push_str("</code>");
                if visible >= limit {
                    out.push('…');
                    break;
                }
            }
            Event::SoftBreak | Event::HardBreak if started => {
                out.push(' ');
                visible += 1;
            }
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// Up to `n` characters of `text`, at a word boundary when it has to cut,
/// and whether it cut.
fn take_chars(text: &str, n: usize) -> (&str, bool) {
    match text.char_indices().nth(n) {
        None => (text, false),
        Some((end, _)) => {
            let cut = text[..end]
                .rfind(' ')
                .filter(|&i| i > end / 2)
                .unwrap_or(end);
            (text[..cut].trim_end_matches([',', ';', ':', ' ']), true)
        }
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

static TAGS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "a",
        "p",
        "br",
        "hr",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "li",
        "blockquote",
        "pre",
        "code",
        "em",
        "strong",
        "del",
        "kbd",
        "sup",
        "sub",
        "table",
        "thead",
        "tbody",
        "tr",
        "th",
        "td",
    ]
    .into_iter()
    .collect()
});

/// The allowlist: no images, scripts, styles or classes; links open safely;
/// relative links resolve against the repository.
fn sanitize(html: &str, base: Option<&Url>) -> String {
    let mut builder = Builder::default();
    builder
        .tags(TAGS.clone())
        .generic_attributes(HashSet::new())
        .tag_attributes(
            [
                ("a", ["href", "title"].into_iter().collect()),
                ("ol", ["start"].into_iter().collect()),
                ("th", ["align"].into_iter().collect()),
                ("td", ["align"].into_iter().collect()),
            ]
            .into_iter()
            .collect(),
        )
        .url_schemes(["http", "https", "mailto"].into_iter().collect())
        .link_rel(Some("noopener noreferrer nofollow"))
        .url_relative(match base {
            Some(base) => UrlRelative::RewriteWithBase(base.clone()),
            None => UrlRelative::Deny,
        });
    builder.clean(html).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changelog::parse::{Section, gitlab_releases, keep_a_changelog};

    fn release(markdown: &str) -> Release {
        Release {
            version: Some("1.0.0".into()),
            date: None,
            url: None,
            sections: vec![Section {
                heading: Some("Added".into()),
                markdown: markdown.into(),
            }],
        }
    }

    fn base() -> Url {
        Url::parse("https://gitlab.techtailors.net/slopkit/pot/-/blob/HEAD/").unwrap()
    }

    #[test]
    fn sections_render_under_h3() {
        let html = release_html(&release("- `pot up` works.\n- **Bold** and *em*."), None);
        assert!(html.starts_with("<h3>Added</h3>"), "{html}");
        assert!(
            html.contains("<li><code>pot up</code> works.</li>"),
            "{html}"
        );
        assert!(html.contains("<strong>Bold</strong>"));
    }

    #[test]
    fn scripts_and_raw_html_are_removed() {
        let html = release_html(
            &release(
                "<script>alert(1)</script>\n\n<p onclick=\"x()\" class=\"y\">hi</p>\n\n[x](javascript:alert(1))",
            ),
            None,
        );
        assert!(!html.contains("script"), "{html}");
        assert!(!html.contains("onclick"), "{html}");
        assert!(!html.contains("class="), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
    }

    #[test]
    fn images_become_links() {
        let html = release_html(
            &release(
                "![a diagram](https://evil.example/track.png)\n\n![](https://evil.example/b.png)\n\n<img src=\"https://evil.example/c.png\">",
            ),
            None,
        );
        assert!(!html.contains("<img"), "{html}");
        assert!(
            html.contains(r#"<a href="https://evil.example/track.png" rel="noopener noreferrer nofollow">a diagram</a>"#),
            "{html}"
        );
        assert!(html.contains(">https://evil.example/b.png</a>"), "{html}");
    }

    #[test]
    fn relative_links_point_into_the_repository() {
        let html = release_html(&release("See [ADR 0001](docs/adr/0001.md)."), Some(&base()));
        assert!(
            html.contains(
                r#"href="https://gitlab.techtailors.net/slopkit/pot/-/blob/HEAD/docs/adr/0001.md""#
            ),
            "{html}"
        );
        let denied = release_html(&release("See [ADR](docs/adr.md)."), None);
        assert!(!denied.contains("docs/adr.md"), "{denied}");
    }

    #[test]
    fn release_headings_move_below_the_version() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/changelog/pot.releases.json"
        ))
        .unwrap();
        let pot = gitlab_releases(&text).unwrap();
        let html = release_html(&pot[0], None);
        assert!(
            !html.contains("pot 0.4.0</h"),
            "the title heading is dropped: {html}"
        );
        assert!(!html.contains("<h1") && !html.contains("<h2"), "{html}");
        assert!(html.contains("<h3>Highlights</h3>"), "{html}");
    }

    #[test]
    fn every_fixture_renders_safely() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/changelog");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let releases = if path.extension().is_some_and(|e| e == "json") {
                gitlab_releases(&text).unwrap()
            } else {
                keep_a_changelog(&text)
            };
            for r in &releases {
                let html = release_html(r, Some(&base()));
                assert!(
                    !html.contains("<img") && !html.contains("<script"),
                    "{path:?}"
                );
                assert!(!html.contains("<h1") && !html.contains("<h2"), "{path:?}");
            }
        }
    }

    #[test]
    fn the_summary_is_the_first_item() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/changelog/pot.CHANGELOG.md"
        ))
        .unwrap();
        let pot = keep_a_changelog(&text);
        let summary = release_summary(&pot[1], 400);
        assert!(
            summary.starts_with("<code>pot pull</code> moves canonical refs to their origins"),
            "{summary}"
        );
        assert!(!summary.contains("<a"), "{summary}");

        let short = release_summary(&release("- one two three four five six seven"), 12);
        assert_eq!(short, "one two…");
        assert_eq!(release_summary(&release("```\ncode\n```"), 50), "");
    }
}
