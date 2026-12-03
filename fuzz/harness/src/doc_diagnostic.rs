//! The docs site's colourer for compiler messages (`highlight::diagnostic`) on arbitrary text.
//!
//! The output must be well-formed HTML made of `<span class="...">` elements, balanced, and its
//! text must be the input's lines with HTML's special characters escaped: colouring adds
//! markup and never adds, drops or reorders a character.
use jacket_dep::highlight::diagnostic;
use jacket_dep::markup::escape;

pub fn doc_diagnostic(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let html = diagnostic(&text);
    let wanted = escape(&text.lines().collect::<Vec<_>>().join("\n"));

    assert_eq!(text_of(&html), wanted, "colouring changed the text\n{html}");
}

/// The escaped text of `html`: its tags removed, after checking that each is a `<span>` with a
/// class or its end tag, that they nest, and that no `<` or `>` stands outside a tag.
fn text_of(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut open = 0usize;
    let mut rest = html;

    while let Some(at) = rest.find(['<', '>']) {
        text.push_str(&rest[..at]);
        assert!(rest[at..].starts_with('<'), "a bare `>` in\n{html}");
        let end = rest[at..]
            .find('>')
            .unwrap_or_else(|| panic!("an unclosed tag in\n{html}"));
        let tag = &rest[at..at + end + 1];

        if tag == "</span>" {
            open = open
                .checked_sub(1)
                .unwrap_or_else(|| panic!("`</span>` closes nothing in\n{html}"));
        } else {
            let class = tag
                .strip_prefix("<span class=\"")
                .and_then(|t| t.strip_suffix("\">"))
                .unwrap_or_else(|| panic!("unexpected tag `{tag}` in\n{html}"));

            assert!(
                !class.is_empty()
                    && class
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
                "class `{class}` in\n{html}"
            );
            open += 1;
        }

        rest = &rest[at + end + 1..];
    }

    text.push_str(rest);
    assert_eq!(open, 0, "unclosed `<span>` in\n{html}");
    text
}
