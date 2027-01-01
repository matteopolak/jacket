//! A name used only in an `#if` arm the target skips is described the same however often, and
//! after whatever else, it is asked about.
use jai_language_server::Position;
use jaic::target::TargetOs;
use test_support::lsp::server::{Doc, Server, Setup};

const SOURCE: &str = r#"#import "Basic";

#if OS == .MACOS {
    I :: #import "Input";
}

main :: () {
    #if OS == .MACOS {
        for 1..3 {
            I.update_window_events();
        }
    }
}
"#;

/// The hover at the start of every identifier, in order.
fn hovers(server: &mut Server, main: &Doc) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();

    for (line, text) in SOURCE.lines().enumerate() {
        let mut from = None;

        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            let word = c.is_alphanumeric() || c == '_';

            match (from, word) {
                (None, true) => from = Some(i),
                (Some(start), false) => {
                    from = None;
                    let name = &text[start..i];
                    let quoted = text[..start].ends_with(['"', '#']);

                    if quoted || name == "for" || name.starts_with(|c: char| c.is_ascii_digit()) {
                        continue;
                    }

                    let at = Position {
                        line: line as u32,
                        character: start as u32,
                    };
                    let hover = server.try_hover(main, at);

                    server.definition(main, at);
                    out.push((name.to_owned(), hover.map(|h| h.text)));
                }
                _ => {}
            }
        }
    }

    out
}

#[test]
fn an_alias_in_a_skipped_arm_is_described_the_same_each_time() {
    // Linux skips the `.MACOS` arms; asking about the call's name looks the callee up, which
    // must not bind the alias before the hover on it is asked for.
    let mut server = Setup::modules(TargetOs::Linux)
        .without_auto_import()
        .start();

    server.open("jacket.toml", "[project]\nentry = [\"main.jai\"]\n");

    let main = server.open("main.jai", SOURCE);
    let _ = server.diagnostics(&main);

    let first = hovers(&mut server, &main);
    let alias: Vec<_> = first.iter().filter(|(name, _)| name == "I").collect();

    assert_eq!(alias.len(), 2);

    for (_, hover) in alias {
        let hover = hover.as_deref().unwrap_or_default();

        assert!(hover.starts_with("I :: #import \"Input\""), "{hover}");
    }

    assert_eq!(
        hovers(&mut server, &main),
        first,
        "a second pass over the same text"
    );
}
