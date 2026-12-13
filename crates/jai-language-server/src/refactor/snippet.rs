//! Text with tab stops, for the edits of code actions.
//!
//! A [`Snippet`] is built from text and stops. A client that takes snippet edits gets
//! [`Snippet::render`] (the cursor lands on the first stop, Tab goes to the next, and the last
//! stop is the end); any other client gets [`Snippet::plain`].

/// One piece of a snippet.
enum Part {
    Text(String),
    /// A place the cursor stops at.
    Stop,
    /// A place the cursor stops at, with this text selected.
    Placeholder(String),
}

/// Text with tab stops.
///
/// ```ignore
/// let mut s = Snippet::default();
/// s.text("case .A;\n    ");
/// s.stop();
/// assert_eq!(s.render(), "case .A;\n    $0");
/// ```
#[derive(Default)]
pub(super) struct Snippet {
    parts: Vec<Part>,
}

impl Snippet {
    pub(super) fn text(&mut self, text: &str) {
        match self.parts.last_mut() {
            Some(Part::Text(t)) => t.push_str(text),
            _ => self.parts.push(Part::Text(text.to_string())),
        }
    }

    pub(super) fn stop(&mut self) {
        self.parts.push(Part::Stop);
    }

    pub(super) fn placeholder(&mut self, text: &str) {
        self.parts.push(Part::Placeholder(text.to_string()));
    }

    /// The text with every stop dropped and every placeholder kept.
    pub(super) fn plain(&self) -> String {
        self.parts
            .iter()
            .map(|p| match p {
                Part::Text(t) | Part::Placeholder(t) => t.as_str(),
                Part::Stop => "",
            })
            .collect()
    }

    /// The LSP snippet: stops numbered from `$1`, the last one `$0` when it is a plain stop, and
    /// `$`, `}` and `\` in the text escaped.
    pub(super) fn render(&self) -> String {
        let total = self
            .parts
            .iter()
            .filter(|p| !matches!(p, Part::Text(_)))
            .count();
        let mut out = String::new();
        let mut n = 0;

        for part in &self.parts {
            match part {
                Part::Text(t) => escape(t, &mut out),
                Part::Stop => {
                    n += 1;
                    out.push_str(&format!(
                        "${}",
                        if n == total {
                            0
                        } else {
                            n
                        }
                    ));
                }
                Part::Placeholder(t) => {
                    n += 1;
                    out.push_str(&format!("${{{n}:"));
                    escape(t, &mut out);
                    out.push('}');
                }
            }
        }

        out
    }
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        if matches!(c, '$' | '}' | '\\') {
            out.push('\\');
        }

        out.push(c);
    }
}

#[cfg(test)]
mod tests {
    use super::Snippet;

    #[test]
    fn numbers_stops_and_ends_on_zero() {
        let mut s = Snippet::default();

        s.text("a");
        s.stop();
        s.text("b");
        s.stop();

        assert_eq!(s.render(), "a$1b$0");
        assert_eq!(s.plain(), "ab");
    }

    #[test]
    fn escapes_what_a_snippet_reads() {
        let mut s = Snippet::default();

        s.text("$x} \\");
        s.placeholder("a}$");
        s.stop();

        assert_eq!(s.render(), "\\$x\\} \\\\${1:a\\}\\$}$0");
        assert_eq!(s.plain(), "$x} \\a}$");
    }
}
