//! A captured `console` block as an SVG image, for pages that can't render the site's colours (the
//! README). The text stays text, so it can be selected and searched, and a `prefers-color-scheme`
//! rule gives it a light and a dark palette; the image carries its own background, so it stays
//! legible whichever scheme the page around it uses.

use super::console::{COLOR_NAMES, Pen, Run, pieces};
use crate::markup::escape;

/// Width of one terminal cell at `FONT` px in a monospace font.
const CELL: f64 = 8.4;
const FONT: f64 = 14.0;
const LINE: f64 = 20.0;
const PAD: f64 = 16.0;

/// The palette of one colour scheme: background, text, dim text and the colours a tool prints.
/// Each is at least 4.5:1 against the background (`palettes_are_readable`).
struct Palette {
    bg: &'static str,
    border: &'static str,
    fg: &'static str,
    dim: &'static str,
    /// Red, green, yellow, blue, magenta, cyan.
    hues: [&'static str; 6],
}

const LIGHT: Palette = Palette {
    bg: "#f6f8fa",
    border: "#d1d9e0",
    fg: "#1f2328",
    dim: "#59636e",
    hues: [
        "#cf222e", "#1a7f37", "#7d4e00", "#0969da", "#8250df", "#1b7c83",
    ],
};

const DARK: Palette = Palette {
    bg: "#0d1117",
    border: "#3d444d",
    fg: "#e6edf3",
    dim: "#9198a1",
    hues: [
        "#ff7b72", "#3fb950", "#d29922", "#79c0ff", "#d2a8ff", "#56d4dd",
    ],
};

/// The CSS variables of `palette`.
fn variables(palette: &Palette) -> String {
    let mut out = format!(
        "--bg:{};--border:{};--fg:{};--dim:{};",
        palette.bg, palette.border, palette.fg, palette.dim
    );

    for (name, value) in COLOR_NAMES[1..7].iter().zip(palette.hues) {
        out.push_str(&format!("--{name}:{value};"));
    }

    out
}

/// The classes of a piece of text; none for plain text. Black and white stay the text colour, as
/// on the site, so they are legible on both backgrounds.
fn classes(pen: Pen) -> String {
    let mut out = Vec::new();

    if pen.bold {
        out.push("b".to_owned());
    }

    if pen.italic {
        out.push("i".to_owned());
    }

    if pen.underline {
        out.push("u".to_owned());
    }

    if pen.dim {
        out.push("dim".to_owned());
    } else if let Some(n) = pen.color
        && matches!(n % 8, 1..=6)
    {
        out.push(COLOR_NAMES[usize::from(n % 8)].to_owned());
    }

    out.join(" ")
}

/// The image of `runs`: each command after a `$ ` prompt, then what it printed.
pub(super) fn render(runs: &[Run]) -> String {
    let mut lines: Vec<Vec<(Pen, String)>> = Vec::new();

    for run in runs {
        let prompt = Pen {
            dim: true,
            ..Pen::default()
        };

        lines.push(vec![
            (prompt, "$ ".to_owned()),
            (Pen::default(), run.command.clone()),
        ]);

        if !run.output.is_empty() {
            let mut line = Vec::new();

            for (pen, text) in pieces(&run.output) {
                let mut parts = text.split('\n');

                if let Some(first) = parts.next() {
                    line.push((pen, first.to_owned()));
                }

                for part in parts {
                    lines.push(std::mem::take(&mut line));
                    line.push((pen, part.to_owned()));
                }
            }

            lines.push(line);
        }
    }

    let columns = lines
        .iter()
        .map(|l| l.iter().map(|(_, t)| t.chars().count()).sum::<usize>())
        .max()
        .unwrap_or(0);
    let width = (columns as f64 * CELL + 2.0 * PAD).ceil();
    let height = lines.len() as f64 * LINE + 2.0 * PAD - (LINE - FONT);
    let label = runs
        .iter()
        .map(|r| r.command.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let mut out = String::new();

    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"Terminal: {}\">\n",
        escape(&label)
    ));
    out.push_str(&format!("<title>{}</title>\n", escape(&label)));
    out.push_str(&format!(
        "<style>\n:root{{{}}}\n@media (prefers-color-scheme:dark){{:root{{{}}}}}\n\
         rect{{fill:var(--bg);stroke:var(--border)}}\n\
         text{{font:{FONT}px ui-monospace,SFMono-Regular,Menlo,Consolas,'DejaVu Sans Mono',monospace;fill:var(--fg);white-space:pre}}\n\
         .b{{font-weight:700}}.i{{font-style:italic}}.u{{text-decoration:underline}}.dim{{fill:var(--dim)}}\n",
        variables(&LIGHT),
        variables(&DARK)
    ));

    for name in &COLOR_NAMES[1..7] {
        out.push_str(&format!(".{name}{{fill:var(--{name})}}"));
    }

    out.push_str("\n</style>\n");
    out.push_str(&format!(
        "<rect x=\"0.5\" y=\"0.5\" width=\"{}\" height=\"{}\" rx=\"6\"/>\n",
        width - 1.0,
        height - 1.0
    ));

    for (n, line) in lines.iter().enumerate() {
        if line.iter().all(|(_, t)| t.is_empty()) {
            continue;
        }

        let y = PAD + FONT + n as f64 * LINE - 2.0;
        let mut column = 0;

        out.push_str(&format!("<text y=\"{y}\" xml:space=\"preserve\">"));

        for (pen, text) in line {
            let len = text.chars().count();

            if len > 0 {
                let class = classes(*pen);
                let x = PAD + column as f64 * CELL;
                let attr = if class.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"{class}\"")
                };

                out.push_str(&format!("<tspan x=\"{x}\"{attr}>{}</tspan>", escape(text)));
            }

            column += len;
        }

        out.push_str("</text>\n");
    }

    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
#[path = "console_svg_tests.rs"]
mod tests;
