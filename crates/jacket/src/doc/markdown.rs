//! Markdown to HTML for doc comments and the guide pages. Code blocks are not rendered here:
//! they come back as segments, so a page can turn a ```` ```jai ```` block into an example with
//! its own buttons.
use jaic::fxhash::HashMap;
use pulldown_cmark::{
    BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};

/// One block of rendered HTML (a paragraph, a list, a heading, a table), or a fenced code block.
#[derive(Clone, Debug)]
pub(super) enum Segment {
    Html(String),
    Code {
        /// The text after the opening fence, `jai,skip_on(wasm)`; empty for a bare fence.
        info: String,
        code: String,
    },
}

pub(super) struct Settings<'a> {
    /// Added to the level of every heading (`#` in a doc comment is a third-level heading).
    pub heading_shift: usize,
    /// Give headings an `id` (GitHub's rule) so they can be linked.
    pub heading_ids: bool,
    /// Where a link goes: the target to write, or `None` to keep its text without the link.
    pub link: &'a dyn Fn(&str) -> Option<String>,
}

/// The plain text of HTML produced here: tags dropped, entities undone.
pub(super) fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;

    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }

    let mut decoded = String::new();
    let mut rest = out.as_str();

    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];

        if let Some(end) = rest.find(';').filter(|&n| n <= 32) {
            let entity = &rest[..=end];

            // CommonMark decodes the full HTML named/numeric entity table.
            for event in pulldown_cmark::Parser::new(entity) {
                if let pulldown_cmark::Event::Text(text) = event {
                    decoded.push_str(&text);
                }
            }

            rest = &rest[end + 1..];
        } else {
            decoded.push('&');
            rest = &rest[1..];
        }
    }

    decoded.push_str(rest);
    decoded
}

/// `text` as HTML text: `&`, `<`, `>`, `"` and `'` written as entities.
fn escape_text(text: &str) -> String {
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

fn level(shift: usize, base: HeadingLevel) -> HeadingLevel {
    let n = (base as usize + shift).min(6);

    match n {
        1 => HeadingLevel::H1,
        2 => HeadingLevel::H2,
        3 => HeadingLevel::H3,
        4 => HeadingLevel::H4,
        5 => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}

/// GitHub's anchor for a heading: lower case, spaces to hyphens, punctuation dropped.
pub(super) fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            c if c.is_alphanumeric() || c == '_' || c == '-' => Some(c),
            ' ' => Some('-'),
            _ => None,
        })
        .collect()
}

/// `id` made unique among the ids already given out in `seen`, as GitHub does: a repeated
/// heading gets `-1`, `-2` and so on after the first.
pub(super) fn unique_id(seen: &mut HashMap<String, usize>, id: String) -> String {
    let count = seen.entry(id.clone()).or_insert(0);
    let unique = if *count == 0 {
        id
    } else {
        format!("{id}-{count}")
    };

    *count += 1;
    unique
}

fn flush(buf: &mut Vec<Event<'_>>, out: &mut Vec<Segment>) {
    if buf.is_empty() {
        return;
    }

    let mut html = String::new();

    pulldown_cmark::html::push_html(&mut html, std::mem::take(buf).into_iter());
    out.push(Segment::Html(html));
}

/// The first line of each indented code block of `md`: Markdown makes one of a paragraph's
/// worth of lines after a blank line that start four spaces in, and that is almost never what a
/// doc comment means, since only a fenced block can be run.
pub(super) fn indented_blocks(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open = false;

    for event in Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => open = true,
            Event::End(TagEnd::CodeBlock) => open = false,
            Event::Text(t) if open => {
                out.push(t.lines().next().unwrap_or("").trim().to_owned());
                open = false;
            }
            _ => {}
        }
    }

    out
}

/// Whether a link may go to `target`: a web page, a mail address or a place in the site. A target
/// like `javascript:...` would run in the page of whoever reads the documentation.
fn is_web_target(target: &str) -> bool {
    // A browser leaves these characters out of an address before it reads the scheme.
    let read: String = target
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect();
    let scheme = read
        .find([':', '/', '?', '#'])
        .filter(|&at| read[at..].starts_with(':'))
        .map(|at| read[..at].to_ascii_lowercase());

    scheme.is_none_or(|scheme| matches!(scheme.as_str(), "http" | "https" | "mailto"))
}

/// The title GitHub shows on an alert (`> [!WARNING]`).
fn alert_title(kind: BlockQuoteKind) -> &'static str {
    match kind {
        BlockQuoteKind::Note => "Note",
        BlockQuoteKind::Tip => "Tip",
        BlockQuoteKind::Important => "Important",
        BlockQuoteKind::Warning => "Warning",
        BlockQuoteKind::Caution => "Caution",
    }
}

/// The length of a rule marker `{#id}` at the start of `text`, `id` being letters, digits, `.`,
/// `_` and `-`.
fn marker_len(text: &str) -> Option<usize> {
    let body = text.strip_prefix("{#")?;
    let end = body.find('}')?;
    let id = &body[..end];

    (!id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
    .then_some(end + 3)
}

/// Pushes `text`, turning each `{#id}` marker (and the space before it) into an empty
/// `<span id="id">`, so a `#id` link lands there and the marker is not shown.
fn push_anchored(buf: &mut Vec<Event<'_>>, text: &str) {
    let mut plain = String::new();
    let mut rest = text;

    while let Some(at) = rest.find("{#") {
        if let Some(len) = marker_len(&rest[at..]) {
            plain.push_str(rest[..at].strip_suffix(' ').unwrap_or(&rest[..at]));

            if !plain.is_empty() {
                buf.push(Event::Text(std::mem::take(&mut plain).into()));
            }

            let id = &rest[at + 2..at + len - 1];

            buf.push(Event::Html(format!("<span id=\"{id}\"></span>").into()));
            rest = &rest[at + len..];
        } else {
            plain.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
        }
    }

    plain.push_str(rest);

    if !plain.is_empty() {
        buf.push(Event::Text(plain.into()));
    }
}

/// The one wording of the `> [!SPECULATIVE]` marker.
const SPECULATIVE: &str =
    "> [!WARNING]\n> Speculative: this behaviour is based on little public code and may change.";

/// `md` with each `> [!SPECULATIVE]` line written out as a warning alert that says the behaviour
/// is based on little public code, e.g. a book section about a directive few projects use.
fn expand_speculative(md: &str) -> String {
    md.replace("> [!SPECULATIVE]", SPECULATIVE)
}

/// `md` as HTML blocks and code blocks. Alerts (`> [!NOTE]`, `> [!WARNING]`, ...) render as
/// GitHub does: a `markdown-alert-<kind>` block quote that starts with its title.
/// `> [!SPECULATIVE]` is a warning with a fixed sentence.
pub(super) fn segments(md: &str, settings: &Settings<'_>) -> Vec<Segment> {
    let expanded = expand_speculative(md);
    let md = expanded.as_str();
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_GFM;
    let events: Vec<Event<'_>> = Parser::new_ext(md, options).collect();
    let mut out = Vec::new();
    let mut buf: Vec<Event<'_>> = Vec::new();
    let mut kept_links: Vec<bool> = Vec::new();
    let mut heading_ids = HashMap::default();
    // `<kbd>` elements open in the current paragraph, heading, cell or item.
    let mut open_keys = 0usize;
    // How many tags are open: a block ends when this is back to 0.
    let mut depth = 0usize;
    let mut i = 0;

    while i < events.len() {
        let event = events[i].clone();

        i += 1;

        match &event {
            Event::Start(Tag::CodeBlock(_)) => {}
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }

        let block_ends = depth == 0 && matches!(event, Event::End(_) | Event::Rule);

        if open_keys > 0
            && matches!(
                event,
                Event::End(
                    TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::TableCell | TagEnd::Item
                )
            )
        {
            for _ in 0..std::mem::take(&mut open_keys) {
                buf.push(Event::Html("</kbd>".into()));
            }
        }

        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut buf, &mut out);
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info.trim().to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();

                while i < events.len() {
                    let inner = events[i].clone();

                    i += 1;

                    match inner {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(t) => code.push_str(&t),
                        _ => {}
                    }
                }

                out.push(Segment::Code {
                    info,
                    code,
                });
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => match (settings.link)(&dest_url).filter(|target| is_web_target(target)) {
                Some(target) => {
                    kept_links.push(true);
                    buf.push(Event::Start(Tag::Link {
                        link_type,
                        dest_url: target.into(),
                        title,
                        id,
                    }));
                }
                None => kept_links.push(false),
            },
            Event::End(TagEnd::Link) => {
                if kept_links.pop().unwrap_or(true) {
                    buf.push(Event::End(TagEnd::Link));
                }
            }
            // Raw HTML is text, except a bare `<kbd>` for a key (`Press <kbd>/</kbd>`).
            Event::InlineHtml(text) if &*text == "<kbd>" => {
                open_keys += 1;
                buf.push(Event::InlineHtml(text));
            }
            Event::InlineHtml(text) if &*text == "</kbd>" && open_keys > 0 => {
                open_keys -= 1;
                buf.push(Event::InlineHtml(text));
            }
            // Quotes are written as entities too, so the text holds no `href="..."` that reads
            // as an attribute.
            Event::Html(text) | Event::InlineHtml(text) => {
                buf.push(Event::Html(escape_text(&text).into()));
            }
            Event::Start(Tag::BlockQuote(Some(kind))) => {
                buf.push(Event::Start(Tag::BlockQuote(Some(kind))));
                buf.push(Event::Html(
                    format!(
                        "<p class=\"markdown-alert-title\">{}</p>\n",
                        alert_title(kind)
                    )
                    .into(),
                ));
            }
            Event::Start(Tag::Heading {
                level: base,
                id: _,
                classes,
                attrs,
            }) => {
                let mut text = String::new();

                for later in &events[i..] {
                    match later {
                        Event::End(TagEnd::Heading(_)) => break,
                        Event::Text(t) | Event::Code(t) => text.push_str(t),
                        _ => {}
                    }
                }

                buf.push(Event::Start(Tag::Heading {
                    level: level(settings.heading_shift, base),
                    id: settings
                        .heading_ids
                        .then(|| unique_id(&mut heading_ids, slug(&text)).into()),
                    classes,
                    attrs,
                }));
            }
            Event::End(TagEnd::Heading(base)) => {
                buf.push(Event::End(TagEnd::Heading(level(
                    settings.heading_shift,
                    base,
                ))));
            }
            Event::Text(text) if text.contains("{#") => push_anchored(&mut buf, &text),
            other => buf.push(other),
        }

        if block_ends {
            flush(&mut buf, &mut out);
        }
    }

    flush(&mut buf, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_heading_gets_a_numbered_id_as_on_github() {
        let link = |dest: &str| Some(dest.to_owned());
        let html: String = segments(
            "## Forms\n\n## Other\n\n## Forms\n\n## Forms\n",
            &Settings {
                heading_shift: 0,
                heading_ids: true,
                link: &link,
            },
        )
        .into_iter()
        .filter_map(|s| match s {
            Segment::Html(h) => Some(h),
            Segment::Code {
                ..
            } => None,
        })
        .collect();

        assert!(html.contains("id=\"forms\""), "{html}");
        assert!(html.contains("id=\"forms-1\""), "{html}");
        assert!(html.contains("id=\"forms-2\""), "{html}");
        assert_eq!(html.matches("id=\"other\"").count(), 1, "{html}");
    }

    fn render(md: &str) -> Vec<Segment> {
        let link = |dest: &str| {
            dest.strip_prefix("jaidoc:").map_or_else(
                || Some(dest.to_owned()),
                |rest| (rest != "gone").then(|| format!("/{rest}.html")),
            )
        };

        segments(
            md,
            &Settings {
                heading_shift: 2,
                heading_ids: false,
                link: &link,
            },
        )
    }

    #[test]
    fn code_blocks_split_the_text_and_bad_links_lose_their_target() {
        let parts = render(
            "Use [`trim`](jaidoc:trim) or [x](jaidoc:gone).\n\n```jai,no_run\na := 1;\n```\n\n# Title\n",
        );

        assert_eq!(parts.len(), 3);
        let Segment::Html(first) = &parts[0] else {
            panic!("{parts:?}");
        };

        assert!(
            first.contains("<a href=\"/trim.html\"><code>trim</code></a>"),
            "{first}"
        );
        assert!(first.contains(" or x."), "{first}");
        assert!(
            matches!(&parts[1], Segment::Code { info, code } if info == "jai,no_run" && code == "a := 1;\n")
        );
        assert!(matches!(&parts[2], Segment::Html(h) if h.contains("<h3>Title</h3>")));
    }

    #[test]
    fn a_link_that_would_run_code_keeps_only_its_text() {
        let html = |md: &str| match render(md).remove(0) {
            Segment::Html(html) => html,
            code @ Segment::Code {
                ..
            } => panic!("{code:?}"),
        };

        for target in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "<java&#9;script:alert(1)>",
            "&#1;javascript:alert(1)",
            "data:text/html,x",
            "vbscript:x",
        ] {
            let html = html(&format!("[here]({target})"));

            assert_eq!(html, "<p>here</p>\n", "{target}");
        }

        for target in [
            "https://a.org/b:c",
            "http://a.org",
            "mailto:ann@a.org",
            "guide/a.html#b:c",
            "#a:b",
            "/x?y=a:b",
        ] {
            let html = html(&format!("[here]({target})"));

            assert!(html.contains(&format!("<a href=\"{target}\">")), "{html}");
        }

        assert!(html("<ann@a.org>").contains("mailto:ann@a.org"));
    }

    #[test]
    fn keys_render_and_close_with_their_paragraph() {
        let parts = render(
            "Press <kbd>/</kbd> to search.\n\nThen <kbd>Esc\n\nand <kbd class=\"x\">k</kbd>.",
        );
        let html: String = parts
            .iter()
            .filter_map(|part| match part {
                Segment::Html(html) => Some(html.as_str()),
                Segment::Code {
                    ..
                } => None,
            })
            .collect();

        assert!(html.contains("Press <kbd>/</kbd> to search."), "{html}");
        assert!(html.contains("Then <kbd>Esc</kbd></p>"), "{html}");
        assert!(
            html.contains("&lt;kbd class=&quot;x&quot;&gt;k&lt;/kbd&gt;"),
            "{html}"
        );
    }

    #[test]
    fn raw_html_quotes_are_escaped_so_text_holds_no_attribute() {
        let parts = render("refer to <a\nhref=\"/reference/x\">X</a> or <a href='/y'>Y</a>");
        let Segment::Html(html) = &parts[0] else {
            panic!("{parts:?}");
        };

        assert!(!html.contains("href=\""), "{html}");
        assert!(!html.contains("href='"), "{html}");
        assert!(html.contains("href=&quot;/reference/x&quot;"), "{html}");
    }

    #[test]
    fn raw_html_is_text() {
        let parts = render("a <b>bold</b> claim");

        assert!(matches!(&parts[0], Segment::Html(h) if h.contains("&lt;b&gt;")));
    }

    #[test]
    fn rule_markers_become_invisible_anchors() {
        let parts = render(
            "- restores the context on `return` {#ctx.6}.\n- one {#a.1} and two {#a.2}\n- keep {#not an id} text\n",
        );
        let Segment::Html(html) = &parts[0] else {
            panic!("{parts:?}");
        };

        assert!(
            html.contains(
                "<li>restores the context on <code>return</code><span id=\"ctx.6\"></span>.</li>"
            ),
            "{html}"
        );
        assert!(
            html.contains("one<span id=\"a.1\"></span> and two<span id=\"a.2\"></span></li>"),
            "{html}"
        );
        assert!(html.contains("keep {#not an id} text"), "{html}");
    }

    #[test]
    fn anchors_follow_githubs_rule() {
        assert_eq!(slug("Per-test options (v2)"), "per-test-options-v2");
    }

    #[test]
    fn github_alerts_render_with_their_title() {
        let parts = render("> [!WARNING]\n> Experimental: this may change.\n");
        let Segment::Html(html) = &parts[0] else {
            panic!("{parts:?}");
        };

        assert!(
            html.contains("<blockquote class=\"markdown-alert-warning\">"),
            "{html}"
        );
        assert!(
            html.contains("<p class=\"markdown-alert-title\">Warning</p>"),
            "{html}"
        );
        assert!(html.contains("Experimental: this may change."), "{html}");
        assert!(!html.contains("[!WARNING]"), "{html}");
    }

    #[test]
    fn speculative_marker_is_a_warning_with_one_sentence() {
        let parts = render("> [!SPECULATIVE]\n\ntext\n");
        let Segment::Html(html) = &parts[0] else {
            panic!("{parts:?}");
        };

        assert!(
            html.contains("<blockquote class=\"markdown-alert-warning\">"),
            "{html}"
        );
        assert!(
            html.contains(
                "Speculative: this behaviour is based on little public code and may change."
            ),
            "{html}"
        );
        assert!(!html.contains("[!SPECULATIVE]"), "{html}");
    }

    #[test]
    fn indented_blocks_are_found_and_fenced_ones_are_not() {
        let md =
            "Text.\n\n    a := 1;\n    b := 2;\n\n```jai\nc := 3;\n```\n\n- item\n\n  continued\n";

        assert_eq!(indented_blocks(md), ["a := 1;"]);
    }
}
