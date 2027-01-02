//! Things marked `#deprecated` are struck through: the use's diagnostic, its completion item and
//! its semantic token.
use test_support::lsp::server::{Diagnostic, Setup};

const SOURCE: &str = "\
old_name :: () -> int #deprecated { return 1; }
fresh_name :: () -> int { return 2; }
with_option :: (a: int, stale := 2 #deprecated \"use fresh\") -> int { return a + stale; }
main :: () {
    x := old_name() + fresh_name();
    y := with_option(1, stale = 3);
}
";

/// The warning severity on the wire.
const WARNING: u8 = 2;

fn deprecated_uses(found: Vec<Diagnostic>) -> Vec<Diagnostic> {
    found
        .into_iter()
        .filter(|d| d.code == "deprecated_use")
        .collect()
}

#[test]
fn a_use_of_a_deprecated_declaration_is_a_tagged_warning() {
    let (mut server, main) = Setup::lean().open(SOURCE);
    let found = deprecated_uses(server.diagnostics(&main));

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|d| d.severity == WARNING), "{found:?}");
    // 2 is the protocol's `Deprecated` tag, which strikes the use through.
    assert!(found.iter().all(|d| d.tags == [2]), "{found:?}");

    for message in ["`old_name` is deprecated", "`stale` is deprecated"] {
        assert!(
            found.iter().any(|d| d.message.contains(message)),
            "no {message:?} in {found:?}"
        );
    }
}

#[test]
fn completion_marks_deprecated_names_and_parameters() {
    let (mut server, main) = Setup::lean().open(SOURCE);
    let list = server.completion(&main, "x := |old_name()");
    let flag = |label: &str| list.find(label).map(|i| i.deprecated);

    assert_eq!(flag("old_name"), Some(true), "{:?}", list.labels());
    assert_eq!(flag("fresh_name"), Some(false), "{:?}", list.labels());

    let (mut server, main) = Setup::lean().open(&SOURCE.replace("stale = 3", "sta"));
    let list = server.completion(&main, "sta|)");

    assert_eq!(
        list.find("stale").map(|i| i.deprecated),
        Some(true),
        "{:?}",
        list.labels()
    );
}

#[test]
fn semantic_tokens_carry_the_deprecated_modifier_on_uses() {
    let (mut server, main) = Setup::lean().open(SOURCE);
    let marked: Vec<(u32, u32)> = server
        .semantic_tokens(&main)
        .iter()
        .filter(|t| t.has("deprecated"))
        .map(|t| (t.position.line, t.position.character))
        .collect();

    // `old_name` on line 4 and `stale` on line 5; `fresh_name` and the declarations are plain.
    assert!(marked.contains(&(4, 9)), "{marked:?}");
    assert!(marked.contains(&(5, 24)), "{marked:?}");
    assert!(
        !marked.iter().any(|&(line, _)| line == 0 || line == 1),
        "{marked:?}"
    );
}

/// The `[lint]` levels of a `jacket.toml` apply to the rules `jaic` owns, as they do to `jaic`.
#[test]
fn a_jacket_toml_level_sets_how_a_deprecated_use_is_shown() {
    let deprecated = |setting: &str| {
        let toml = format!("[lint.rules]\n{setting}\n");
        let (mut server, main) = Setup::stdlib()
            .project(&[("main.jai", SOURCE), ("jacket.toml", &toml)])
            .open(SOURCE);

        deprecated_uses(server.diagnostics(&main))
            .into_iter()
            .map(|d| d.severity)
            .collect::<Vec<_>>()
    };
    let none: [u8; 0] = [];

    assert_eq!(deprecated("deprecated_use = \"allow\""), none);
    // Two errors.
    assert_eq!(deprecated("deprecated_use = \"deny\""), [1, 1]);
    // The name the rule had before the registry still sets it.
    assert_eq!(deprecated("\"deprecated-use\" = \"allow\""), none);
}
