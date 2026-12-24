//! Where a note that points somewhere marks: at the thing named, not at everything written
//! after it.
use crate::sema::{Compiler, Span};

impl Compiler {
    /// The name of the procedure whose header is at `header`, for a note about the declaration:
    /// a header can be longer than a screen is wide. A procedure written without a name keeps
    /// its header.
    pub(in crate::sema) fn declared_name_span(&self, header: Span) -> Span {
        let Some(source) = self.src.sources.try_get(header.file) else {
            return header;
        };
        let Some(before) = source.text.get(..header.start as usize) else {
            return header;
        };

        match name_before(before) {
            Some((start, end)) => Span::new(header.file, start, end),
            None => header,
        }
    }
}

/// Where the name is when `before` ends in `name ::`, maybe with `inline` or `no_inline` after it.
fn name_before(before: &str) -> Option<(usize, usize)> {
    let mut head = before.trim_end();

    for keyword in ["no_inline", "inline"] {
        if let Some(rest) = head.strip_suffix(keyword) {
            head = rest.trim_end();

            break;
        }
    }

    let head = head.strip_suffix("::")?.trim_end();
    let line = head.rfind('\n').map_or(0, |i| i + 1);
    // `operator + ::` names the operator, keyword and all.
    let start = match head[line..].rfind("operator ") {
        Some(at) => line + at,
        None => {
            head.char_indices()
                .rev()
                .take_while(|&(_, c)| c.is_alphanumeric() || c == '_')
                .last()?
                .0
        }
    };

    Some((start, head.len()))
}

#[cfg(test)]
mod tests {
    use super::name_before;

    fn named(before: &str) -> Option<&str> {
        name_before(before).map(|(a, b)| &before[a..b])
    }

    #[test]
    fn finds_the_name_in_front_of_a_header() {
        assert_eq!(named("query :: "), Some("query"));
        assert_eq!(named("a :: 1;\n  grow ::\n    inline "), Some("grow"));
        assert_eq!(named("operator [] :: "), Some("operator []"));
        assert_eq!(named("f(x, "), None);
        assert_eq!(named("f := "), None);
    }
}
