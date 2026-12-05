//! Message bodies as HTML the hub can insert: `formatted_body` cleaned to
//! the subset the Matrix spec allows (Client-Server API, "m.room.message
//! msgtypes"), or the plain `body` escaped. Reply fallbacks are removed in
//! both, since the hub shows its own quote.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fmt::Write as _,
    sync::{Arc, Mutex},
};

use super::media::{Mxc, Size};

/// The tags the spec lists, minus `font` colours (which the hub's theme
/// would fight) and `mx-reply` (removed with its content).
const TAGS: [&str; 37] = [
    "del",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "p",
    "a",
    "ul",
    "ol",
    "sup",
    "sub",
    "li",
    "b",
    "i",
    "u",
    "strong",
    "em",
    "s",
    "code",
    "hr",
    "br",
    "div",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "caption",
    "pre",
    "span",
    "img",
    "details",
    "summary",
];

/// Cleaned HTML and the media it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cleaned {
    pub html: String,
    pub media: Vec<Mxc>,
}

/// Cleans a `formatted_body`.
///
/// - Only the spec's tags and attributes survive; scripts, styles, event
///   handlers and unknown tags go (text inside unknown tags stays).
/// - Links keep `http`, `https`, `mailto` and `matrix:` addresses and open
///   with `rel="nofollow noopener noreferrer ugc"`.
/// - Images must be `mxc://` (the spec forbids others) and are rewritten to
///   the hub's media proxy; any other image is dropped.
/// - `<mx-reply>` is removed with everything in it.
pub fn clean(formatted: &str) -> Cleaned {
    let media = Arc::new(Mutex::new(Vec::new()));
    let seen = media.clone();
    let mut builder = ammonia::Builder::empty();
    builder
        .tags(HashSet::from(TAGS))
        .clean_content_tags(HashSet::from(["mx-reply", "script", "style"]))
        .tag_attributes(HashMap::from([
            ("a", HashSet::from(["href"])),
            (
                "img",
                HashSet::from(["src", "alt", "title", "width", "height", "data-mx-emoticon"]),
            ),
            ("ol", HashSet::from(["start"])),
            ("span", HashSet::from(["data-mx-spoiler"])),
        ]))
        .allowed_classes(HashMap::from([("code", HashSet::from(LANGUAGES))]))
        .url_schemes(HashSet::from(["http", "https", "mailto", "matrix", "mxc"]))
        // The filter below rejects relative links itself; only the proxy
        // URLs it writes are relative.
        .url_relative(ammonia::UrlRelative::PassThrough)
        .link_rel(Some("nofollow noopener noreferrer ugc"))
        .attribute_filter(
            move |element, attribute, value| match (element, attribute) {
                ("img", "src") => {
                    let mxc = Mxc::parse(value)?;
                    let url = mxc.url(Size::Thumb);
                    seen.lock().expect("not poisoned").push(mxc);
                    Some(Cow::Owned(url))
                }
                ("a", "href") if value.starts_with("mxc:") || url::Url::parse(value).is_err() => {
                    None
                }
                ("img", "width" | "height") => value
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=2000).contains(n))
                    .map(|n| Cow::Owned(n.to_string())),
                _ => Some(Cow::Borrowed(value)),
            },
        );
    let html = builder.clean(formatted).to_string();
    let media = media.lock().expect("not poisoned").clone();
    Cleaned { html, media }
}

/// Code block languages the hub accepts as `class="language-…"`; the list
/// only bounds what a sender can put in a class attribute.
const LANGUAGES: [&str; 24] = [
    "language-rust",
    "language-nix",
    "language-toml",
    "language-json",
    "language-yaml",
    "language-sh",
    "language-bash",
    "language-shell",
    "language-console",
    "language-js",
    "language-javascript",
    "language-ts",
    "language-typescript",
    "language-html",
    "language-css",
    "language-python",
    "language-go",
    "language-sql",
    "language-diff",
    "language-markdown",
    "language-md",
    "language-text",
    "language-dockerfile",
    "language-elixir",
];

/// A plain `body` as HTML: escaped, links made clickable, line breaks kept.
pub fn plain(body: &str) -> String {
    let mut out = String::from("<p>");
    for (i, line) in body.lines().enumerate() {
        if i > 0 {
            out.push_str("<br>");
        }
        linkify(line, &mut out);
    }
    out.push_str("</p>");
    out
}

fn linkify(line: &str, out: &mut String) {
    let mut rest = line;
    while let Some(at) = ["https://", "http://"]
        .iter()
        .filter_map(|p| rest.find(p))
        .min()
    {
        out.push_str(&escape(&rest[..at]));
        let tail = &rest[at..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .unwrap_or(tail.len());
        let url = tail[..end].trim_end_matches(['.', ',', ')', '!', '?', ';', ':', '\'']);
        let url_len = url.len();
        if url_len <= "https://".len() {
            out.push_str(&escape(&tail[..end]));
        } else {
            let url = escape(url);
            let _ = write!(
                out,
                r#"<a href="{url}" rel="nofollow noopener noreferrer ugc">{url}</a>"#
            );
            out.push_str(&escape(&tail[url_len..end]));
        }
        rest = &tail[end..];
    }
    out.push_str(&escape(rest));
}

/// Escapes text for HTML content and attribute values.
pub fn escape(text: &str) -> String {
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

/// A plain body without its reply fallback: the leading `> ` lines and the
/// blank line after them.
pub fn strip_reply_fallback(body: &str) -> &str {
    if !body.starts_with("> ") && body != ">" && !body.starts_with(">\n") {
        return body;
    }
    let mut rest = body;
    while rest.starts_with('>') {
        rest = rest.split_once('\n').map_or("", |(_, tail)| tail);
    }
    rest.strip_prefix('\n').unwrap_or(rest)
}

/// One line of plain text from `body`, at most `max` characters, for a reply
/// quote or a feed.
pub fn excerpt(body: &str, max: usize) -> String {
    let words = body.split_whitespace().collect::<Vec<_>>().join(" ");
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
    fn hostile_html_is_cleaned() {
        let dirty = concat!(
            r#"<p onclick="alert(1)">hi <script>alert(2)</script><style>p{}</style>"#,
            r#"<a href="javascript:alert(3)">js</a> <a href="https://ok.example/" target="_blank">ok</a>"#,
            r#"<img src="https://tracker.example/p.gif"><img src="mxc://slopkit.dev/abc" onerror="x" width="99999">"#,
            r#"<iframe src="https://x.example"></iframe><font color="red">red</font>"#,
            r#"<span style="position:fixed" data-mx-spoiler="">spoiler</span>"#,
            r##"<code class="language-rust evil">x</code><svg><use href="#a"/></svg><a href="/admin">rel</a>"##,
            r#"<a href="mxc://slopkit.dev/abc">file</a><form><input></form></p>"#
        );
        let Cleaned { html, media } = clean(dirty);
        for gone in [
            "onclick",
            "script",
            "alert",
            "<style",
            "javascript",
            "tracker.example",
            "onerror",
            "99999",
            "iframe",
            "<font",
            "style=",
            "evil",
            "<svg",
            "mxc://",
            "<form",
            "<input",
            "target=",
            "/admin",
        ] {
            assert!(!html.contains(gone), "{gone} survived in {html}");
        }
        assert!(
            html.contains(
                r#"<a href="https://ok.example/" rel="nofollow noopener noreferrer ugc">ok</a>"#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"<img src="/chat/media/slopkit.dev/abc?size=thumb">"#),
            "{html}"
        );
        assert!(html.contains("red"), "text inside a dropped tag stays");
        assert!(
            html.contains(r#"<span data-mx-spoiler="">spoiler</span>"#),
            "{html}"
        );
        assert!(html.contains(r#"<code class="language-rust">"#), "{html}");
        assert_eq!(media, vec![Mxc::parse("mxc://slopkit.dev/abc").unwrap()]);
    }

    #[test]
    fn reply_fallbacks_go() {
        let html = clean(
            "<mx-reply><blockquote><a href=\"https://matrix.to/#/!r/$e\">In reply to</a> <a href=\"https://matrix.to/#/@a:x\">@a:x</a><br>quoted</blockquote></mx-reply>the answer",
        );
        assert_eq!(html.html, "the answer");
        assert_eq!(
            strip_reply_fallback("> <@a:x> quoted\n> more\n\nthe answer\n> not a fallback"),
            "the answer\n> not a fallback"
        );
        assert_eq!(strip_reply_fallback("no quote"), "no quote");
        assert_eq!(strip_reply_fallback(">not a fallback"), ">not a fallback");
    }

    #[test]
    fn plain_bodies_are_escaped_and_linked() {
        assert_eq!(
            plain("<b>hi</b> see https://pot.slopkit.dev/docs.\nnext"),
            concat!(
                "<p>&lt;b&gt;hi&lt;/b&gt; see ",
                r#"<a href="https://pot.slopkit.dev/docs" rel="nofollow noopener noreferrer ugc">https://pot.slopkit.dev/docs</a>."#,
                "<br>next</p>"
            )
        );
        assert_eq!(
            plain(r#"https://x.example/"onmouseover="alert(1)"#),
            r#"<p><a href="https://x.example/" rel="nofollow noopener noreferrer ugc">https://x.example/</a>&quot;onmouseover=&quot;alert(1)</p>"#
        );
    }

    #[test]
    fn excerpts_fit_one_line() {
        assert_eq!(excerpt("a  b\n c", 10), "a b c");
        assert_eq!(
            excerpt("Upgraded to 0.5.0 and it works", 15),
            "Upgraded to…"
        );
    }
}
