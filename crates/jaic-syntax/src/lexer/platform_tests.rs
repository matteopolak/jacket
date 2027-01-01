use super::api::{CPU_TAGS, OS_TAGS, PlatformTarget};

const PLATFORM: &str = include_str!("../../../../stdlib/prelude/platform.jai");

/// The member names of `name :: enum ... { ... }` in the prelude, in declaration order, leaving out a
/// member that is another name of an earlier one (`OUNCE :: NN_SWITCH2;`).
fn enum_members(name: &str) -> Vec<&'static str> {
    let header = format!("{name} :: enum");
    let body = &PLATFORM[PLATFORM.find(&header).expect("enum is declared")..];
    let body = &body[body.find('{').unwrap() + 1..];
    let body = &body[..body.find('}').unwrap()];

    body.lines()
        .filter_map(|line| line.split_once("::"))
        .filter(|(_, value)| !value.trim().starts_with(char::is_alphabetic))
        .map(|(member, _)| member.trim())
        .filter(|member| !member.is_empty())
        .collect()
}

#[test]
fn tag_tables_match_the_prelude_enums() {
    assert_eq!(OS_TAGS, enum_members("Operating_System_Tag"));
    assert_eq!(CPU_TAGS, enum_members("CPU_Tag"));
}

#[test]
fn compare_decides_known_tags_only() {
    let target = PlatformTarget {
        os: "LINUX",
        cpu: "X64",
        architecture: "X64",
    };

    assert_eq!(target.compare("OS", "LINUX", true), Some(true));
    assert_eq!(target.compare("OS", "LINUX", false), Some(false));
    assert_eq!(target.compare("CPU", "ARM64", true), Some(false));
    assert_eq!(target.compare("OS", "BOGUS", true), None);
    assert_eq!(target.compare("ARCHITECTURE", "X64", true), Some(true));
    assert_eq!(target.compare("ARCHITECTURE", "X86", true), Some(false));
    assert_eq!(target.compare("ARCHITECTURE", "BOGUS", true), None);
    assert_eq!(target.compare("ARCH", "X64", true), None);
}

thread_local! {
    /// Set to read every condition from its tokens.
    pub(super) static RAW_IF_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const LINUX_X64: PlatformTarget = PlatformTarget {
    os: "LINUX",
    cpu: "X64",
    architecture: "X64",
};

/// The identifiers of `text` lexed for Linux on x86-64.
fn idents(text: &str) -> Vec<String> {
    super::lex_for_target(crate::source::FileId(0), text, LINUX_X64)
        .unwrap()
        .into_iter()
        .filter_map(|token| match token.tok {
            super::Tok::Ident(name) => Some(name.as_str().to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_branch_the_platform_rules_out_is_stepped_over() {
    let found = idents("#if OS == .WINDOWS { dead :: 1; } else { live :: 2; } after :: 3;");

    assert!(!found.contains(&"dead".to_string()), "{found:?}");
    assert!(found.contains(&"live".to_string()), "{found:?}");
    assert!(found.contains(&"after".to_string()), "{found:?}");
}

/// A condition is read back at most 64 tokens from its `{`, so a longer one is left to the
/// compiler, and the tokens of its block stay.
#[test]
fn a_condition_longer_than_the_look_back_is_not_decided() {
    let clauses = |n: usize| vec!["OS == .WINDOWS"; n].join(" || ");
    let short = idents(&format!("#if {} {{ dead :: 1; }}", clauses(12)));
    let long = idents(&format!("#if {} {{ dead :: 1; }}", clauses(14)));

    assert!(!short.contains(&"dead".to_string()));
    assert!(long.contains(&"dead".to_string()));
}

/// The nearest `#if` before the brace is the one decided, however many came before it.
#[test]
fn only_the_latest_if_before_a_brace_counts() {
    let found = idents(
        "#if OS == .LINUX { a :: 1; } #if OS == .WINDOWS { dead :: 2; } #if OS == .LINUX { b :: 3; }",
    );

    assert!(found.contains(&"a".to_string()), "{found:?}");
    assert!(!found.contains(&"dead".to_string()), "{found:?}");
    assert!(found.contains(&"b".to_string()), "{found:?}");
}

#[test]
fn a_lazy_parse_reserves_far_less_than_a_token_for_every_few_bytes() {
    let text = "f :: (a: int) { return a; }\n".repeat(1000);

    assert!(super::LazyLexer::buffer(&text).capacity() * 8 < text.len());
}

/// Once an arm of an `#if` chain is the one the platform picks, the arms after it are dead too,
/// whatever their conditions say (a final `else` has none).
#[test]
fn the_arms_after_the_one_the_platform_picks_are_stepped_over() {
    let found = idents(
        "#if CPU == .X64 { live :: 1; } else #if CPU == .ARM64 { dead_a :: 1; } else { dead_b :: 2; } after :: 3;",
    );

    assert!(found.contains(&"live".to_string()), "{found:?}");
    assert!(!found.contains(&"dead_a".to_string()), "{found:?}");
    assert!(!found.contains(&"dead_b".to_string()), "{found:?}");
    assert!(found.contains(&"after".to_string()), "{found:?}");

    // The chain the platform enters at its second arm: the final `else` is dead, the first arm too.
    let found = idents(
        "#if CPU == .ARM64 { dead_a :: 1; } else #if CPU == .X64 { live :: 2; } else { dead_b :: 3; } after :: 4;",
    );

    assert!(!found.contains(&"dead_a".to_string()), "{found:?}");
    assert!(found.contains(&"live".to_string()), "{found:?}");
    assert!(!found.contains(&"dead_b".to_string()), "{found:?}");

    // Nothing decided before an `else` that is live.
    let found = idents("#if CPU == .ARM64 { dead :: 1; } else { live :: 2; } after :: 3;");

    assert!(found.contains(&"live".to_string()), "{found:?}");
}

/// An `else` that is not a block after the decided arm does not make the next block dead.
#[test]
fn an_else_without_a_block_does_not_hide_the_next_block() {
    let found = idents(
        "#if CPU == .X64 { live :: 1; } else other :: 2; f :: () { inside :: 3; } after :: 4;",
    );

    assert!(found.contains(&"inside".to_string()), "{found:?}");
    assert!(found.contains(&"after".to_string()), "{found:?}");
}

#[test]
fn a_quoted_part_of_a_note_is_one_piece_on_the_skipping_paths() {
    // A brace, a quote or a backslash inside a note's quoted text must not end the branch or the
    // body that is stepped over.
    let note = r#"@J(r="a\"b } {", s="\\") @k="a\"}b""#;

    let found = idents(&format!(
        "#if OS == .WINDOWS {{ dead: int; {note}\n }} else {{ live :: 2; }} after :: 3;"
    ));

    assert_eq!(found, ["false", "else", "live", "after"]);

    let body = format!("{{ dead: int; {note}\n }} after");
    let end = super::skip::skip_body(body.as_bytes(), 1, &[]).expect("the body is stepped over");

    assert_eq!(&body[end.close..], "} after");

    let text = format!("a: int; {note} b");
    let names = super::skip::identifier_counts(&text).expect("the names are counted");
    let names: Vec<&str> = names.iter().map(|&(name, _)| name).collect();

    assert!(
        names.contains(&"b") && !names.contains(&"dead"),
        "{names:?}"
    );

    // One that is never closed is not stepped over: the lexer reports it.
    assert!(super::skip::skip_body(b"{ x: int; @J(r=\"a\\\") }", 1, &[]).is_none());
    assert!(super::skip::identifier_counts(r#"a: int; @k="a\""#).is_none());
}
