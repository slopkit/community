//! Markdown written by Members (Suggestions now, Comments in H7), rendered
//! on the server and sanitised.
//!
//! Store the source; call [`render`] when showing it. Pictures in the hub
//! are always Uploads (GLOSSARY "Upload"): `![alt](/uploads/<id>.<ext>)`
//! renders as an `<img>`, and an image with any other address is shown as a
//! link to it with `alt` as its text, never fetched. Raw HTML is shown as
//! text. Links open with `rel="nofollow noopener noreferrer ugc"`.

use std::{collections::HashSet, sync::LazyLock};

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd, html};

use crate::upload;

static CLEANER: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| {
    let mut builder = ammonia::Builder::default();
    builder
        .add_tags(["input"])
        // Belt and braces: only an Upload's exact path survives as a `src`.
        .attribute_filter(|element, attribute, value| match (element, attribute) {
            ("img", "src") => upload::parse_url(value).map(|_| value.into()),
            ("img", "width" | "height") => None,
            _ => Some(value.into()),
        })
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .link_rel(Some("nofollow noopener noreferrer ugc"))
        .url_schemes(HashSet::from(["http", "https", "mailto"]));
    builder
});

/// The sanitised HTML for `source`.
pub fn render(source: &str) -> String {
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut uploads = Vec::new();
    let events = Parser::new_ext(source, options).map(|event| match event {
        Event::Start(Tag::Image { ref dest_url, .. }) if upload::parse_url(dest_url).is_some() => {
            uploads.push(true);
            event
        }
        Event::Start(Tag::Image {
            dest_url,
            title,
            id,
            ..
        }) => {
            uploads.push(false);
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                dest_url,
                title,
                id,
            })
        }
        // An image may sit inside another's alt text: the last one opened
        // is the one closing.
        Event::End(TagEnd::Image) => {
            if uploads.pop() == Some(true) {
                Event::End(TagEnd::Image)
            } else {
                Event::End(TagEnd::Link)
            }
        }
        Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
        other => other,
    });
    let mut unsafe_html = String::new();
    html::push_html(&mut unsafe_html, events);
    CLEANER.clean(&unsafe_html).to_string()
}

/// The first `max` characters of `source` as one line of plain text, for a
/// list excerpt: Markdown marks and line breaks removed.
pub fn excerpt(source: &str, max: usize) -> String {
    let mut text = String::new();
    for event in Parser::new(source) {
        match event {
            Event::Text(t) | Event::Code(t) => text.push_str(&t),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_)
                | TagEnd::TableCell,
            ) => text.push(' '),
            _ => {}
        }
    }
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= max {
        return words;
    }
    let cut: String = words.chars().take(max).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!(
        "{}…",
        cut.trim_end_matches(|c: char| c.is_ascii_punctuation())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_common_markdown() {
        let html = render("# Title\n\nSome **bold** and `code`.\n\n- one\n- two\n");
        assert!(html.contains("<h1>Title</h1>"), "{html}");
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<code>code</code>"));
        assert!(html.contains("<li>one</li>"));
    }

    #[test]
    fn an_external_image_becomes_a_link() {
        let html = render("Look: ![a chart](https://evil.example/pixel.png)");
        assert!(!html.contains("<img"), "{html}");
        assert!(
            html.contains(r#"<a href="https://evil.example/pixel.png""#),
            "{html}"
        );
        assert!(html.contains(">a chart</a>"), "{html}");
    }

    #[test]
    fn an_upload_renders_as_an_image() {
        let src = "/uploads/0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10.png";
        let html = render(&format!("Look: ![the trace]({src} \"Trace\")"));
        assert!(
            html.contains(&format!(
                r#"<img src="{src}" alt="the trace" title="Trace">"#
            )),
            "{html}"
        );
    }

    #[test]
    fn only_this_hubs_upload_paths_are_images() {
        for url in [
            "https://community.slopkit.dev/uploads/0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10.png",
            "//evil.example/uploads/0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10.png",
            "/uploads/0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10.svg",
            "/suggestions/1",
            "data:image/png;base64,AAAA",
        ] {
            let html = render(&format!("![x]({url})"));
            assert!(!html.contains("<img"), "{url}: {html}");
        }
    }

    #[test]
    fn an_image_inside_an_upload_s_alt_stays_text() {
        let up = "/uploads/0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10.png";
        let html = render(&format!(
            "![a ![b](https://evil.example/x.png) c]({up}) ![d](https://evil.example/y.png)"
        ));
        assert_eq!(html.matches("<img").count(), 1, "{html}");
        assert!(!html.contains(r#"src="https"#), "{html}");
        assert!(
            html.contains(r#"<a href="https://evil.example/y.png""#),
            "{html}"
        );
    }

    #[test]
    fn raw_html_is_shown_as_text() {
        let html = render("<img src=x onerror=alert(1)> and <script>alert(1)</script>");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("<script"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
    }

    #[test]
    fn script_links_are_dropped() {
        let html = render("[click](javascript:alert(1))");
        assert!(!html.contains("javascript:"), "{html}");
    }

    #[test]
    fn links_carry_a_safe_rel() {
        let html = render("[Pot](https://pot.slopkit.dev/)");
        assert!(
            html.contains(r#"rel="nofollow noopener noreferrer ugc""#),
            "{html}"
        );
    }

    #[test]
    fn excerpts_are_plain_and_short() {
        assert_eq!(
            excerpt("**Bold** start.\n\nSecond `para` on **its own**.", 100),
            "Bold start. Second para on its own."
        );
        let long = excerpt("one two three four five six", 12);
        assert_eq!(long, "one two…");
    }
}
