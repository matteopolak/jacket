//! Canonical body interception for called procedures in system and user modules.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::path::Path;
use std::sync::Arc;

use jaic::fxhash::{HashMap, HashSet};
use jaic::{
    records::{FieldRef, Item, Records},
    sema::{Compiler, Options, VirtualFs},
};

fn refs(records: &Records, id: i64, field: &str) -> Vec<i64> {
    match records.field(id, field) {
        Some(FieldRef::List(list)) => list
            .iter()
            .map(|item| match item {
                Item::Ref(id) => id,
                _ => panic!("expected reference"),
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn reference(records: &Records, id: i64, field: &str) -> i64 {
    match records.field(id, field) {
        Some(FieldRef::Ref(id)) => id,
        _ => panic!("missing {field}"),
    }
}

#[test]
fn retained_member_and_anonymous_bodies_have_canonical_ownership() {
    // Ownership is checked before the statements are looked at, so none are given.
    let modification = |body| jaic::sema::Modification {
        body,
        stmts: Vec::new(),
        source: "".into(),
    };

    let mut fs = VirtualFs::default();

    fs.insert("/lib/prelude/module.jai", "".as_bytes());
    fs.insert(
        "/app/main.jai",
        r"
R :: struct { touch :: (x:int)->int {return x+1;} }
main :: () {
    callback := (x:int)->int {return x+3;};
    result := R.touch(callback(4));
}
"
        .as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some("/lib/prelude/module.jai".into());
    let fs = Arc::new(fs);
    let mut compiler = Compiler::new(options.clone(), fs.clone());

    compiler
        .compile_program(Path::new("/app/main.jai"))
        .unwrap();
    let mut other = Compiler::new(options, fs);
    let mut records = Records::default();

    other.compile_program(Path::new("/app/main.jai")).unwrap();
    while other.export_typechecked(&mut records).is_some() {}
    let mut bodies = HashSet::default();
    let mut headers = HashSet::default();

    for _ in 0..10 {
        let Some(message) = compiler.export_typechecked(&mut records) else {
            break;
        };

        for typed in refs(&records, message, "procedure_bodies") {
            let body = reference(&records, typed, "expression");
            let header = reference(&records, body, "header");

            assert!(bodies.insert(body));
            assert!(headers.insert(header));
            assert_eq!(reference(&records, header, "body_or_null"), body);
            assert!(
                other.modify_procedure(modification(body)).is_err(),
                "foreign workspace body must be rejected"
            );
            let copy = records.add(records.get(body).unwrap().clone());

            assert!(
                compiler.modify_procedure(modification(copy)).is_err(),
                "copying fields cannot transfer canonical ownership"
            );
            compiler
                .modify_procedure(modification(body))
                .expect("retained body belongs to the actual canonical procedure");
        }
    }

    assert_eq!(
        bodies.len(),
        3,
        "main, member and callback each reported once"
    );
    compiler.relower_modified().unwrap();
    assert!(compiler.modify_procedure(modification(999_999)).is_err());
}

#[test]
fn called_library_bodies_have_canonical_headers_and_are_reported_once() {
    let mut fs = VirtualFs::default();

    fs.insert("/lib/prelude/module.jai", "".as_bytes());
    fs.insert(
        "/lib/Probe/module.jai",
        r"
ordinary :: (x:int) -> int { return hidden(x); }
alias :: ordinary;
generic :: (x:$T) -> T { return x; }
baked :: ($bias:int, x:$T) -> T { return x+bias; }
#scope_file
hidden :: (x:int) -> int { return x+1; }
unused :: () { unavailable_unused_body(); }
"
        .as_bytes(),
    );
    fs.insert("/app/main.jai", r#"#import "Probe"; main :: () { result := ordinary(1)+alias(2)+generic(3)+generic(4)+baked(2,4)+baked(2,5); }"#.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some("/lib/prelude/module.jai".into());
    options.import_paths.push("/lib".into());
    options.keep_expression_types = true;
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/app/main.jai"))
        .unwrap();
    let mut records = Records::default();
    let mut bodies: HashMap<String, Vec<i64>> = HashMap::default();
    let mut headers: HashMap<i64, usize> = HashMap::default();
    let mut calls = Vec::new();
    let mut body_headers = HashSet::default();

    for iteration in 0..20 {
        let Some(message) = compiler.export_typechecked(&mut records) else {
            break;
        };

        assert!(iteration < 19, "interception must reach quiescence");

        for tc in refs(&records, message, "procedure_headers") {
            *headers
                .entry(reference(&records, tc, "expression"))
                .or_default() += 1;
        }

        for tc in refs(&records, message, "procedure_bodies") {
            let body = reference(&records, tc, "expression");
            let header = reference(&records, body, "header");

            assert!(
                body_headers.insert(header),
                "duplicate body for canonical header {header}"
            );
            assert_eq!(reference(&records, header, "body_or_null"), body);

            // A generic source tree and its concrete instance are distinct records.
            if matches!(records.field(header, "procedure_flags"), Some(FieldRef::Int(flags)) if flags & 4 != 0)
            {
                continue;
            }

            let Some(FieldRef::Str(name)) = records.field(header, "name") else {
                panic!("header name");
            };

            bodies
                .entry(String::from_utf8_lossy(name).into_owned())
                .or_default()
                .push(header);

            for node in refs(&records, tc, "subexpressions") {
                if let Some(FieldRef::Ref(header)) =
                    records.field(node, "resolved_procedure_expression")
                {
                    calls.push(header);
                }
            }
        }
    }

    for name in ["main", "ordinary", "generic", "baked", "hidden"] {
        assert_eq!(
            bodies.get(name).map(Vec::len),
            Some(1),
            "{name}: {bodies:?}"
        );
        assert_eq!(headers.get(&bodies[name][0]), Some(&1));
    }

    assert!(!bodies.contains_key("unused"));
    let baked_args = refs(&records, bodies["baked"][0], "arguments");

    assert_eq!(baked_args.len(), 2);

    for arg in baked_args {
        assert_ne!(
            reference(&records, arg, "type"),
            0,
            "baked and runtime arguments retain their concrete types"
        );
    }

    assert!(
        calls
            .iter()
            .filter(|&&h| h == bodies["ordinary"][0])
            .count()
            >= 2
    );
    assert!(calls.iter().filter(|&&h| h == bodies["generic"][0]).count() >= 2);
    assert!(compiler.export_typechecked(&mut records).is_none());
    compiler
        .add_source(&jaic::sema::ProgramSource::String(
            "P :: #import \"Probe\"; #assert P.hidden(1)==2;".into(),
        ))
        .unwrap();
    let error = compiler
        .settle()
        .expect_err("interception must not change private member access");

    assert!(error.message.contains("hidden"), "{}", error.message);
}

fn typechecked_counts(contents: &[jaic::sema::Contents]) -> Vec<(usize, usize, usize)> {
    let program = r"
Pair :: struct { a: int; b: int; }
twice :: (x: int) -> int { return x * 2; }
generic :: (x: $T) -> T { return x; }
main :: () { result := twice(1) + generic(2); }
";
    let mut fs = VirtualFs::default();

    fs.insert("/lib/prelude/module.jai", "".as_bytes());
    fs.insert("/app/main.jai", program.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some("/lib/prelude/module.jai".into());
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/app/main.jai"))
        .unwrap();
    let mut records = Records::default();
    let mut sequence = Vec::new();

    for &level in contents {
        while let Some(message) = compiler.export_typechecked_with(&mut records, level) {
            let count = |field| refs(&records, message, field).len();

            sequence.push((
                count("declarations"),
                count("procedure_headers"),
                count("procedure_bodies"),
            ));
            assert!(sequence.len() < 10);
        }
    }

    sequence
}

#[test]
fn skipped_typechecked_contents_keep_the_message_sequence() {
    use jaic::sema::Contents::{Everything, Nothing, WithoutBodies};
    let full = typechecked_counts(&[Everything]);
    let skipped = typechecked_counts(&[Nothing]);

    assert!(
        full.iter()
            .any(|&(declarations, _, bodies)| declarations > 0 && bodies > 0)
    );
    assert_eq!(full.len(), skipped.len(), "the same messages are sent");
    assert!(skipped.iter().all(|&counts| counts == (0, 0, 0)));
    // Without bodies: the same messages with the same declarations and headers, no bodies.
    let bodiless = typechecked_counts(&[WithoutBodies]);

    assert_eq!(full.len(), bodiless.len());

    for (full, bodiless) in full.iter().zip(&bodiless) {
        assert_eq!((full.0, full.1), (bodiless.0, bodiless.1));
        assert_eq!(bodiless.2, 0);
    }
}

#[test]
fn bodies_left_out_of_typechecked_messages_follow_once_readable() {
    use jaic::sema::Contents::{Everything, WithoutBodies};
    let bodiless = typechecked_counts(&[WithoutBodies]);
    let later = typechecked_counts(&[WithoutBodies, Everything]);

    assert!(bodiless.iter().all(|&(_, _, bodies)| bodies == 0));
    assert!(
        later.len() > bodiless.len(),
        "a message carries the owed bodies"
    );
    assert!(
        later[bodiless.len()..]
            .iter()
            .any(|&(_, _, bodies)| bodies > 0)
    );
}

/// The records of each tag the TYPECHECKED message of a program built, for what checked code reads.
fn records_built(reads: &[&str]) -> HashMap<String, usize> {
    let program = r"
Pair :: struct { a: int; b: [4] float; c: *u8; }
twice :: (x: int, y: Pair) -> int { return x * 2; }
";
    let mut fs = VirtualFs::default();

    fs.insert("/lib/prelude/module.jai", "".as_bytes());
    fs.insert("/app/main.jai", program.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some("/lib/prelude/module.jai".into());
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/app/main.jai"))
        .unwrap();
    compiler.set_node_reads(jaic::source::NodeReads::of(reads));
    let mut records = Records::default();
    let last = compiler
        .export_typechecked_with(&mut records, jaic::sema::Contents::WithoutBodies)
        .unwrap();
    let mut built = HashMap::default();

    for record in (1..=last).filter_map(|id| records.get(id)) {
        *built.entry(format!("{:?}", record.tag)).or_default() += 1;
    }

    built
}

#[test]
fn a_message_builds_only_the_members_checked_code_reads() {
    let names_only = records_built(&["Code_Declaration.name", "Typechecked.expression"]);
    let count = |built: &HashMap<String, usize>, tag: &str| built.get(tag).copied().unwrap_or(0);

    assert_eq!(count(&names_only, "CodeTypeInstantiation"), 0);
    assert_eq!(
        count(&names_only, "CodeBlock"),
        0,
        "no struct body is built"
    );

    let with_types = records_built(&[
        "Code_Declaration.type_inst",
        "Code_Struct.block",
        "Code_Procedure_Header.arguments",
    ]);

    assert!(count(&with_types, "CodeTypeInstantiation") >= 6);

    let with_members = records_built(&["Code_Struct.block"]);

    assert!(count(&with_members, "CodeDeclaration") > count(&names_only, "CodeDeclaration"));
}

#[test]
fn reflection_over_a_code_record_reads_all_its_members() {
    let none = records_built(&[]);
    let reflected = records_built(&["Code_Declaration.*", "Code_Struct.*"]);
    let count = |built: &HashMap<String, usize>, tag: &str| built.get(tag).copied().unwrap_or(0);

    assert_eq!(count(&none, "CodeTypeInstantiation"), 0);
    assert!(count(&reflected, "CodeTypeInstantiation") >= 6);
    assert!(count(&reflected, "CodeDeclaration") > count(&none, "CodeDeclaration"));
}

#[test]
fn checked_code_is_noted_as_reading_the_members_it_names() {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&jaic::sema::NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(jaic::sema::NativeFs));

    compiler
        .compile_sources(&[jaic::sema::ProgramSource::String(
            r"
Code_Declaration :: struct { name: string; type_inst: s64; }
Code_Struct :: struct { block: s64; notes: s64; }
Other :: struct { name: string; }
read :: (d: *Code_Declaration, o: Other, s: Code_Struct) -> s64 { x := o.name; y := s; return d.name.count + y.notes; }
main :: () { d: Code_Declaration; _ := read(*d, .{}, .{}); info := type_info(Code_Struct); }
"
            .into(),
        )])
        .unwrap();
    let reads = compiler.src.sources.node_reads_here();

    assert!(reads.wants("Code_Declaration", "name"));
    assert!(
        !reads.wants("Code_Declaration", "type_inst"),
        "named by no access"
    );
    assert!(!reads.wants("Other", "name"), "only code records are noted");
    assert!(
        reads.wants("Code_Struct", "block"),
        "type_info reflects every member"
    );
}
