//! Declarations pasted, replaced, renamed and taken out of a file of a program a metaprogram
//! built (a project built from `first.jai`, as Focus is) are made in the kept compile when the
//! metaprogram does not read what they hold, and the server answers as a fresh one does after
//! each. What the metaprogram reads of its messages decides: a metaprogram that reads
//! declarations checks the program again for an edit to one that is not a procedure.
use jai_language_server::{DeclarationFallback, DiagnosticCode, DocumentUri, Session, TextChange};
use test_support::lsp::{open_from_disk, project, workspace_session};

/// A build program with a message loop that reads the names of the typechecked declarations of
/// what it builds.
const FIRST: &str = "#import \"Compiler\";\n#import \"Basic\";\n#run build();\n\
    build :: () {\n    w := compiler_create_workspace(\"app\");\n    \
    options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
    set_build_options(options, w);\n    compiler_begin_intercept(w);\n    \
    add_build_file(\"src/main.jai\", w);\n\n    done := false;\n    \
    while !done {\n        message := compiler_wait_for_message();\n        \
    if message.workspace != w continue;\n\n        if message.kind == {\n            \
    case .TYPECHECKED;\n                typechecked := cast(*Message_Typechecked) message;\n                \
    for typechecked.declarations {\n                    \
    if it.expression.name == \"ADDED\" print(\"added\\n\");\n                }\n\n            \
    case .COMPLETE;\n                done = true;\n        }\n    }\n\n    \
    compiler_end_intercept(w);\n}\n";

const MAIN: &str = "#import \"Basic\";\n#load \"buffer.jai\";\nmain :: () {\n    \
    print(\"%\\n\", insert(1, 2) + count_lines(\"a\\nb\"));\n}\n";

const BUFFER: &str = "insert :: (a: int, b: int) -> int {\n    return a + b;\n}\n\n\
    count_lines :: (text: string) -> int {\n    n := 1;\n    for 0..text.count - 1 {\n        \
    if text[it] == #char \"\\n\" n += 1;\n    }\n\n    return n;\n}\n\n\
    clamp_to :: (n: int, high: int) -> int {\n    if n > high return high;\n    return n;\n}\n";

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;

        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

/// Every diagnostic of the open file, as text.
fn shown(s: &Session, uri: &DocumentUri) -> Vec<String> {
    let mut all: Vec<String> = s
        .diagnostics(uri)
        .unwrap()
        .into_iter()
        .map(|d| format!("{:?} {:?} {}", d.range, d.code, d.message))
        .collect();

    all.sort();
    all
}

fn check_errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect()
}

fn project_with(name: &str) -> test_support::TempDir {
    project(
        name,
        &[
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
            ("first.jai", FIRST),
            ("src/main.jai", MAIN),
            ("src/buffer.jai", BUFFER),
        ],
    )
}

/// The byte ranges of the procedures of `text`: each starts at a line that begins a
/// declaration and ends after the `}` that closes it.
fn procedures(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    let mut at = 0;

    for line in text.split_inclusive('\n') {
        if start.is_none() && line.contains(" :: (") && !line.starts_with(' ') {
            start = Some(at);
        }

        at += line.len();

        if line.starts_with('}')
            && let Some(first) = start.take()
        {
            found.push((first, at));
        }
    }

    found
}

#[test]
fn a_procedure_pasted_into_a_file_of_a_built_program_is_added_in_place() {
    let dir = project_with("built-paste");
    let mut s = workspace_session(dir.path());
    let (uri, _) = open_from_disk(&mut s, dir.path(), "src/buffer.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let first = BUFFER.replace("a + b", "a + b + 0");

    replace(&mut s, &uri, 2, &first);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let (compiled, replaced) = (s.compile_counts().0, s.compile_work().declarations);
    let pasted = format!(
        "{first}\nclamp_twice :: (n: int) -> int {{\n    return clamp_to(clamp_to(n, 5), 3);\n}}\n"
    );

    replace(&mut s, &uri, 3, &pasted);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(s.compile_work().declarations, replaced + 1);

    // A declaration that is not a procedure is one the build program reads: the program is
    // checked again, and the work says why.
    replace(&mut s, &uri, 4, &format!("{pasted}ADDED :: 1;\n"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert!(s.compile_counts().0 > compiled);
    assert!(
        s.compile_work()
            .fallbacks
            .count(DeclarationFallback::ReadByMetaprogram)
            > 0,
        "{:?}",
        s.compile_work().fallbacks
    );
}

/// Random additions, replacements, renames and removals of the procedures of a file of the
/// built program, each compared with a server opened on the text it ends up with.
#[test]
fn random_declaration_edits_in_a_built_program_agree_with_a_fresh_server() {
    let dir = project_with("built-random");
    let mut replaced_total = 0;

    for seed in 0..4u64 {
        let mut rng = Rng(seed);
        let mut s = workspace_session(dir.path());
        let (uri, mut text) = open_from_disk(&mut s, dir.path(), "src/buffer.jai");
        let (main_uri, main_text) = open_from_disk(&mut s, dir.path(), "src/main.jai");
        let mut version = 2;

        let _ = shown(&s, &uri);

        // The first edit may still compile the program the file belongs to.
        text = text.replace("a + b", "a + b + 0");
        replace(&mut s, &uri, version, &text);
        let _ = shown(&s, &uri);

        for step in 0..10 {
            let all = procedures(&text);
            let Some(&(a, b)) = all.get(rng.below(all.len().max(1))) else {
                break;
            };
            let clip = text[a..b].to_string();
            let name: String = clip
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();

            match rng.below(5) {
                0 => text.insert_str(
                    b,
                    &format!("\n{}", clip.replacen(&name, &format!("{name}_{step}"), 1)),
                ),
                1 => text.replace_range(a..b, &clip.replace("return", "return 0 +")),
                2 => text.replace_range(a..a + name.len(), &format!("{name}_r{step}")),
                3 => text.replace_range(a..b, ""),
                _ => text.replace_range(a..b, &clip.replacen("-> int", "-> s64", 1)),
            }

            version += 1;
            replace(&mut s, &uri, version, &text);

            let mut fresh = workspace_session(dir.path());

            fresh.open(uri.clone(), 1, text.clone()).unwrap();
            fresh.open(main_uri.clone(), 1, main_text.clone()).unwrap();
            assert_eq!(
                shown(&s, &uri),
                shown(&fresh, &uri),
                "seed {seed} step {step}: {text}"
            );
            assert_eq!(
                shown(&s, &main_uri),
                shown(&fresh, &main_uri),
                "seed {seed} step {step} (main): {text}"
            );
        }

        replaced_total += s.compile_work().declarations;
        assert_eq!(
            s.compile_work()
                .fallbacks
                .count(DeclarationFallback::Placement),
            0,
            "{:?}",
            s.compile_work().fallbacks
        );
    }

    assert!(
        replaced_total > 0,
        "no declaration was replaced in the built program"
    );
}
