//! The expected output of a golden-output or compile-fail test, kept in the test file itself as a
//! block of comment lines at its end. `jacket test` reads the block, and `--accept` rewrites it.
//!
//! ```text
//! //= stdout
//! //| hello
//! //| world
//! //= stderr
//! //= exit 3
//! ```
//!
//! A `//=` line opens a section: `stdout`, `stderr` or `exit CODE`. The `//|` lines after
//! `stdout` and `stderr` are the lines of that output, each written after `//| ` (an empty line
//! is `//|`). A section with no lines expects empty output. `//\ no newline` after the lines says
//! the output does not end with a newline. A stream named twice has an alternative output, for
//! programs whose output depends on the host: any of them passes.
//!
//! A backslash in a line is written `\\`, a control character other than a tab `\xNN`, and the
//! spaces and tabs at the end of a line `\x20` and `\x09`, so editors that trim lines change
//! nothing. The block is the last thing in the file.

use std::fmt::Write as _;

/// An output stream of a test program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

impl Stream {
    fn name(self) -> &'static str {
        match self {
            Stream::Stdout => "stdout",
            Stream::Stderr => "stderr",
        }
    }
}

/// One section of the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Section {
    /// What the program printed to a stream.
    Output(Stream, String),
    /// The status the program ends with.
    Exit(i32),
}

/// A test file split into its source and its expected output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expectations {
    /// The file before the block, without the blank lines that separate it.
    pub source: String,
    pub sections: Vec<Section>,
}

const OPEN: &str = "//=";
const LINE: &str = "//|";
const NO_NEWLINE: &str = "//\\ no newline";

impl Expectations {
    /// Splits `text`. A file with no block has no sections; a block that does not read is the
    /// `Err`, so a typo fails the test instead of switching its check off.
    ///
    /// ```
    /// use jaic::test_expectations::{Expectations, Section, Stream};
    ///
    /// let text = "main :: () { print(\"hi\\n\"); }\n\n//= stdout\n//| hi\n";
    /// let found = Expectations::parse(text).unwrap();
    /// assert_eq!(found.source, "main :: () { print(\"hi\\n\"); }\n");
    /// assert_eq!(
    ///     found.sections,
    ///     [Section::Output(Stream::Stdout, "hi\n".into())]
    /// );
    /// ```
    pub fn parse(text: &str) -> Result<Expectations, String> {
        let lines: Vec<&str> = text.lines().collect();
        let in_block = |line: &str| {
            line.starts_with(OPEN) || line.starts_with(LINE) || line.starts_with("//\\")
        };
        let mut start = lines.len();

        while start > 0 && in_block(lines[start - 1]) {
            start -= 1;
        }

        // The block opens at its first `//=` line.
        let Some(open) = (start..lines.len()).find(|&i| lines[i].starts_with(OPEN)) else {
            return Ok(Expectations {
                source: text.to_string(),
                sections: Vec::new(),
            });
        };
        let mut sections: Vec<Section> = Vec::new();
        let mut current: Option<(Stream, String)> = None;
        let finish = |current: &mut Option<(Stream, String)>, sections: &mut Vec<Section>| {
            if let Some((stream, text)) = current.take() {
                sections.push(Section::Output(stream, text));
            }
        };

        for (number, line) in lines.iter().enumerate().skip(open) {
            if let Some(header) = line.strip_prefix(OPEN) {
                finish(&mut current, &mut sections);

                match header.trim() {
                    "stdout" => current = Some((Stream::Stdout, String::new())),
                    "stderr" => current = Some((Stream::Stderr, String::new())),
                    other => {
                        let code = other
                            .strip_prefix("exit")
                            .and_then(|code| code.trim().parse::<i32>().ok());

                        sections.push(Section::Exit(code.ok_or_else(|| {
                            format!(
                                "line {}: expected `//= stdout`, `//= stderr` or `//= exit CODE`, found `{line}`",
                                number + 1
                            )
                        })?));
                    }
                }
            } else if let Some(rest) = line.strip_prefix(LINE) {
                let Some((_, text)) = current.as_mut() else {
                    return Err(format!(
                        "line {}: an output line outside a `//= stdout` or `//= stderr` section",
                        number + 1
                    ));
                };
                let rest = rest.strip_prefix(' ').unwrap_or(rest);

                text.push_str(&unescape(rest).map_err(|e| format!("line {}: {e}", number + 1))?);
                text.push('\n');
            } else if line.trim_end() == NO_NEWLINE {
                let Some((_, text)) = current.as_mut().filter(|(_, text)| text.ends_with('\n'))
                else {
                    return Err(format!(
                        "line {}: `{NO_NEWLINE}` must follow output lines",
                        number + 1
                    ));
                };

                text.pop();
            } else {
                return Err(format!("line {}: unknown line `{line}`", number + 1));
            }
        }

        finish(&mut current, &mut sections);
        let mut source = lines[..open].join("\n");

        source.truncate(source.trim_end().len());

        if !source.is_empty() {
            source.push('\n');
        }

        Ok(Expectations {
            source,
            sections,
        })
    }

    /// Whether `text` holds a block (a malformed one counts).
    pub fn is_present(text: &str) -> bool {
        Expectations::parse(text).map_or(true, |found| !found.sections.is_empty())
    }

    /// The outputs `stream` may have, the first being the one `--accept` rewrites. Empty when
    /// the test does not check the stream.
    pub fn outputs(&self, stream: Stream) -> Vec<&str> {
        self.sections
            .iter()
            .filter_map(|section| match section {
                Section::Output(s, text) if *s == stream => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The status the program must end with, when the block names one.
    pub fn exit(&self) -> Option<i32> {
        self.sections.iter().find_map(|section| match section {
            Section::Exit(code) => Some(*code),
            Section::Output(..) => None,
        })
    }

    /// Makes `text` the first output of `stream`, adding the section before the exit status
    /// when there is none.
    pub fn set_output(&mut self, stream: Stream, text: &str) {
        let section = Section::Output(stream, text.to_string());
        let first = self
            .sections
            .iter()
            .position(|s| matches!(s, Section::Output(have, _) if *have == stream));

        if let Some(at) = first {
            self.sections[at] = section;
        } else {
            let at = self
                .sections
                .iter()
                .position(|s| matches!(s, Section::Exit(_)))
                .unwrap_or(self.sections.len());

            self.sections.insert(at, section);
        }
    }

    /// Makes `code` the expected status.
    pub fn set_exit(&mut self, code: i32) {
        let existing = self
            .sections
            .iter_mut()
            .find(|s| matches!(s, Section::Exit(_)));

        if let Some(section) = existing {
            *section = Section::Exit(code);
        } else {
            self.sections.push(Section::Exit(code));
        }
    }

    /// The file: the source, a blank line, then the block.
    ///
    /// ```
    /// use jaic::test_expectations::Expectations;
    ///
    /// let text = "main :: () {}\n\n//= stdout\n//| a\n//\\ no newline\n//= exit 2\n";
    /// let found = Expectations::parse(text).unwrap();
    /// assert_eq!(found.render(), text);
    /// ```
    pub fn render(&self) -> String {
        let mut out = self.source.clone();

        if self.sections.is_empty() {
            return out;
        }

        if !out.is_empty() {
            out.push('\n');
        }

        for section in &self.sections {
            match section {
                Section::Exit(code) => {
                    let _ = writeln!(out, "{OPEN} exit {code}");
                }
                Section::Output(stream, text) => {
                    let _ = writeln!(out, "{OPEN} {}", stream.name());

                    for line in text.split_inclusive('\n') {
                        let line = line.strip_suffix('\n').unwrap_or(line);
                        let line = escape(line);

                        if line.is_empty() {
                            out.push_str(LINE);
                        } else {
                            let _ = write!(out, "{LINE} {line}");
                        }

                        out.push('\n');
                    }

                    if !text.is_empty() && !text.ends_with('\n') {
                        let _ = writeln!(out, "{NO_NEWLINE}");
                    }
                }
            }
        }

        out
    }
}

/// `line` as it is written after `//| `.
fn escape(line: &str) -> String {
    let kept = line.trim_end_matches([' ', '\t']).len();
    let mut out = String::with_capacity(line.len());

    for (at, c) in line.char_indices() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' ' | '\t' if at >= kept => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            '\t' => out.push('\t'),
            c if c.is_control() => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }

    out
}

fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();

    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }

        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('x') => {
                let digits: String = chars.by_ref().take(2).collect();
                let code = u8::from_str_radix(&digits, 16)
                    .ok()
                    .filter(|_| digits.len() == 2 && digits.is_ascii())
                    .ok_or_else(|| format!("`\\x{digits}` is not a hex escape like `\\x1b`"))?;

                out.push(char::from(code));
            }
            other => {
                return Err(format!(
                    "`\\{}` is not an escape; write a backslash as `\\\\`",
                    other.map(String::from).unwrap_or_default()
                ));
            }
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(output: &str) {
        let mut found = Expectations::parse("main :: () {}\n").unwrap();

        found.set_output(Stream::Stdout, output);
        let again = Expectations::parse(&found.render()).unwrap();

        assert_eq!(
            again.outputs(Stream::Stdout),
            [output],
            "{:?}",
            found.render()
        );
        assert_eq!(again.source, "main :: () {}\n");
    }

    #[test]
    fn outputs_survive_a_round_trip() {
        for output in [
            "",
            "\n",
            "\n\n",
            "a",
            "a\n",
            "a\nb",
            "  indented\n",
            "trailing  \t\n",
            "   \n",
            "back\\slash \\x41 \\\n",
            "\u{1b}[31mred\u{1b}[0m\n",
            "tab\there\n",
            "unicode ünï \u{1f600}\n",
            "//| looks like a line\n",
            "//= stdout\n",
        ] {
            roundtrip(output);
        }
    }

    #[test]
    fn a_file_without_a_block_has_no_sections() {
        let found = Expectations::parse("// a comment\nmain :: () {}\n// trailing note\n").unwrap();

        assert!(found.sections.is_empty());
        assert_eq!(found.render(), found.source);
    }

    #[test]
    fn a_stream_named_twice_has_alternatives() {
        let found =
            Expectations::parse("x\n\n//= stdout\n//| one\n//= stdout\n//| two\n//= exit 3\n")
                .unwrap();

        assert_eq!(found.outputs(Stream::Stdout), ["one\n", "two\n"]);
        assert!(found.outputs(Stream::Stderr).is_empty());
        assert_eq!(found.exit(), Some(3));
    }

    #[test]
    fn an_empty_section_expects_empty_output() {
        let found = Expectations::parse("x\n\n//= stderr\n").unwrap();

        assert_eq!(found.outputs(Stream::Stderr), [""]);
    }

    #[test]
    fn setting_replaces_the_first_output_and_keeps_the_rest() {
        let mut found =
            Expectations::parse("x\n\n//= stdout\n//| one\n//= stdout\n//| two\n//= exit 1\n")
                .unwrap();

        found.set_output(Stream::Stdout, "new\n");
        found.set_output(Stream::Stderr, "err\n");
        found.set_exit(0);
        assert_eq!(
            found.render(),
            "x\n\n//= stdout\n//| new\n//= stdout\n//| two\n//= stderr\n//| err\n//= exit 0\n"
        );
    }

    #[test]
    fn a_block_that_does_not_read_is_an_error() {
        for text in [
            "x\n\n//= stdou\n",
            "x\n\n//= exit three\n",
            "x\n\n//= stdout\n//| a\\q\n",
            "x\n\n//= stdout\n//| a\\x4\n",
            "x\n\n//= stdout\n//\\ no newline\n",
            "x\n\n//= exit 1\n//| a\n",
        ] {
            assert!(Expectations::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_block_in_the_middle_of_a_file_is_not_one() {
        let text = "//= stdout\n//| a\nmain :: () {}\n";

        assert!(Expectations::parse(text).unwrap().sections.is_empty());
    }
}
