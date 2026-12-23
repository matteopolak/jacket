//! How many columns text takes in a terminal: what every mark under a source line is placed by.
//! (An editor's columns count code units and are converted elsewhere.)

use super::width_table::{WIDE, ZERO};

/// The columns `c` takes. A tab is one here: the layouts that draw it wider expand it first.
pub(super) fn of(c: char) -> usize {
    let code = u32::from(c);
    let within = |ranges: &[(u32, u32)]| ranges.iter().any(|&(a, b)| (a..=b).contains(&code));

    if code < 0x300 {
        1
    } else if within(ZERO) {
        0
    } else if within(WIDE) {
        2
    } else {
        1
    }
}

/// The columns `text` takes.
pub(super) fn text(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }

    text.chars().map(of).sum()
}

/// What goes under the first `columns` columns of `line` to reach the next one: spaces, with
/// each tab kept so that the terminal moves as it did for the line.
pub(super) fn padding(line: &str, columns: usize) -> String {
    let mut pad = String::with_capacity(columns);
    let mut at = 0;

    for c in line.chars() {
        if at >= columns {
            break;
        }

        if c == '\t' {
            pad.push('\t');
        } else {
            for _ in 0..of(c) {
                pad.push(' ');
            }
        }

        at += of(c);
    }

    pad
}
