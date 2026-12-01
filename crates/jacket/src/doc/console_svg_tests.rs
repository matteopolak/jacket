use super::*;

fn luminance(hex: &str) -> f64 {
    let channel = |i: usize| {
        let v = f64::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap()) / 255.0;

        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };

    0.2126 * channel(0) + 0.7152 * channel(1) + 0.0722 * channel(2)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));

    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn palettes_are_readable() {
    for (scheme, palette) in [("light", &LIGHT), ("dark", &DARK)] {
        let colors = [palette.fg, palette.dim]
            .into_iter()
            .chain(palette.hues.iter().copied());

        for color in colors {
            let ratio = contrast(color, palette.bg);

            assert!(
                ratio >= 4.5,
                "{scheme}: {color} on {}: {ratio:.2}",
                palette.bg
            );
        }
    }
}

fn run(output: &str) -> Run {
    Run {
        command: "jacket test".into(),
        output: output.into(),
    }
}

#[test]
fn text_keeps_its_colours_and_columns() {
    let svg = render(&[run("\u{1b}[1;32m    PASS\u{1b}[0m [ 0.1s] a<b")]);

    assert!(
        svg.contains(
            "<tspan x=\"16\" class=\"dim\">$ </tspan><tspan x=\"32.8\">jacket test</tspan>"
        )
    );
    assert!(svg.contains("<tspan x=\"16\" class=\"b green\">    PASS</tspan>"));
    assert!(svg.contains("<tspan x=\"83.2\"> [ 0.1s] a&lt;b</tspan>"));
    assert!(svg.contains("prefers-color-scheme:dark"));
    assert!(svg.contains("<title>jacket test</title>"));
}

#[test]
fn lines_and_height_follow_the_output() {
    let svg = render(&[run("one\n\ntwo")]);

    assert_eq!(
        svg.matches("<text ").count(),
        3,
        "the blank line draws nothing"
    );
    assert!(svg.contains("height=\"106\""), "{svg}");
}

#[test]
fn a_colour_continues_across_lines() {
    let svg = render(&[run("\u{1b}[31mone\ntwo\u{1b}[0m")]);

    assert!(svg.contains("<tspan x=\"16\" class=\"red\">one</tspan>"));
    assert!(svg.contains("<tspan x=\"16\" class=\"red\">two</tspan>"));
}

#[test]
fn rendering_is_stable() {
    let runs = [run("\u{1b}[36mx\u{1b}[0m")];

    assert_eq!(render(&runs), render(&runs));
}
