//! Lowering procedure bodies stays within an allocation budget. The empty program still lowers
//! the standard library bodies it reaches at compile time, so it measures the shared cost.
use std::cell::RefCell;

use test_support::TempDir;

thread_local! {
    /// What the last `jaic` run printed on this thread, for the counters it reports (`stat`).
    static LAST_STDERR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The `jaic-stat` counter `name` of the last run of `counts`.
fn stat(name: &str) -> u64 {
    LAST_STDERR.with(|last| {
        last.borrow()
            .lines()
            .find_map(|line| line.strip_prefix(&format!("jaic-stat: {name} ")))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_else(|| panic!("no jaic-stat: {name} line"))
    })
}

/// Blocks allocated in the phase `phase` (`bodies` or `total`) while checking `source`, from
/// `-timings_raw`.
fn allocations(source: &str, phase: &str) -> u64 {
    counts(source, phase).0
}

/// Blocks and bytes allocated in the phase `phase` when checking `source`.
fn counts(source: &str, phase: &str) -> (u64, u64) {
    counts_beside(source, &[], phase)
}

/// `counts` with the files `beside` written next to the program.
fn counts_beside(source: &str, beside: &[(String, String)], phase: &str) -> (u64, u64) {
    counts_for(source, beside, phase, &[])
}

/// `counts_beside` with more arguments for `jaic` (`-os windows`).
fn counts_for(
    source: &str,
    beside: &[(String, String)],
    phase: &str,
    arguments: &[&str],
) -> (u64, u64) {
    // In a folder of its own: a rule looks for variants in the folders around a program, which in the system's
    // temporary folder are whatever other runs left there.
    let root = TempDir::new("body-allocations");
    let dir = root.join("program");
    let file = dir.join("main.jai");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, source).unwrap();

    for (name, text) in beside {
        std::fs::write(dir.join(name), text).unwrap();
    }

    let output = test_support::jaic!()
        .arg(&file)
        .args([
            "-check",
            "-serial_parse",
            "-threads",
            "1",
            "-timings_raw",
            "-no_color",
        ])
        .args(arguments)
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    LAST_STDERR.with(|last| *last.borrow_mut() = stderr.to_string());
    stderr
        .lines()
        .find_map(|line| line.strip_prefix(&format!("jaic-alloc: {phase} ")))
        .and_then(|rest| {
            let mut counts = rest.split_whitespace().map(|n| n.parse().ok());

            Some((counts.next()??, counts.next()??))
        })
        .unwrap_or_else(|| panic!("no {phase} allocation line in {stderr}"))
}

#[test]
fn the_empty_program_lowers_its_bodies_within_budget() {
    let blocks = allocations("main :: () {}\n", "bodies");

    println!("bodies: {blocks} blocks");
    // About 59 000 today; the budget leaves room for ordinary growth, not for a lost fix.
    assert!(blocks < 70_000, "lowering bodies took {blocks} blocks");
}

/// Procedures with a loop that calls an `inline` procedure, run once by a `#run`: the interpreter builds
/// each one's frame, with the call built in.
#[test]
fn running_procedures_with_loops_builds_their_frames_in_few_blocks() {
    let count = 300;
    let mut source =
        String::from("#import \"Basic\";\nadd_one :: inline (x: s64) -> s64 { return x + 1; }\n");

    for i in 0..count {
        source += &format!(
            "p{i} :: (n: s64) -> s64 {{ total: s64 = 0; i: s64 = 0; while i < n {{ if i % 3 == 0 {{ total = add_one(total); }} else {{ total += i; }} i += 1; }} return total; }}\n"
        );
    }

    source += "sum :: () -> s64 { t: s64 = 0;\n";

    for i in 0..count {
        source += &format!("    t += p{i}(4);\n");
    }

    source += "    return t; }\n#run sum();\nmain :: () {}\n";

    let with_runs = allocations(&source, "total");
    let without = allocations("#import \"Basic\";\nmain :: () {}\n", "total");
    let per_procedure = (with_runs - without) / count;

    println!("{per_procedure} blocks for each procedure");
    // About 340 today, 450 when each build walked the control flow, copied each block's ops and
    // cloned the body again for every one of them.
    assert!(
        per_procedure < 380,
        "a procedure with a loop took {per_procedure} blocks"
    );
}

#[test]
fn the_empty_program_checks_within_budget() {
    let blocks = allocations("main :: () {}\n", "total");

    println!("total: {blocks} blocks");
    // About 84 500 today, and 192 000 on Windows, whose standard library also loads the parts of the Windows
    // declarations that `Basic` names (`types`, `kernel`, `enums` and `shell-api`: 29 000 lines of the 64 000).
    // On x86-64 (macOS and Linux) the default allocator is the library's own heap (`default-heaps.jai` and
    // `default-records.jai`, 490 lines) and not the thin wrapper over the C allocator that other CPUs load
    // (`default-c.jai`, 131 lines): checking it costs about 6 800 blocks more, 91 300 today.
    // The standard library's `offset_of` calls are thousands, so a cost added to each one (recording where its
    // names are written for an editor) showed up in every compile as 20 000 blocks.
    let budget = if cfg!(windows) {
        200_000
    } else if cfg!(target_arch = "x86_64") {
        97_000
    } else {
        90_000
    };

    assert!(blocks < budget, "checking took {blocks} blocks");
}

/// The Windows declarations are parts that a program loads when it names them: the empty program for Windows parses
/// four of the twelve (it took 346 000 blocks when they were one file, 192 000 now), whatever the machine checks on.
#[test]
fn the_empty_program_checks_for_windows_within_budget() {
    let (blocks, _) = counts_for(
        "main :: () {}\n",
        &[],
        "total",
        &["-os", "windows", "-cpu", "x64"],
    );

    println!("total: {blocks} blocks");
    assert!(
        blocks < 200_000,
        "checking for Windows took {blocks} blocks"
    );
}

/// `jaic-alloc: units` counts what declaring the files of modules requested: some, and a part of
/// the front end's.
#[test]
fn declaring_units_is_counted_as_part_of_the_front_end() {
    let units = allocations("#import \"Basic\";\nmain :: () {}\n", "units");
    let front_end = allocations("#import \"Basic\";\nmain :: () {}\n", "front end");

    println!("units: {units} blocks of {front_end}");
    assert!(units > 1_000, "{units} blocks for the units");
    assert!(units < front_end, "{units} of {front_end} blocks");
}

/// Naming one overload set many times costs allocations in proportion to the calls, not to the
/// calls times the members: a set of 800 procedures, each called once, took 940 blocks per
/// procedure once the compile kept where each procedure is named.
#[test]
fn calls_to_a_large_overload_set_allocate_in_proportion_to_its_size() {
    const SIZE: usize = 800;

    let mut source = String::new();

    for i in 0..SIZE {
        source.push_str(&format!("Kind_{i} :: struct {{ v: s64; }}\n"));
        source.push_str(&format!(
            "area :: (x: Kind_{i}) -> s64 {{ return x.v + {i}; }}\n"
        ));
    }

    source.push_str("main :: () {\n");

    for i in 0..SIZE {
        source.push_str(&format!("    area(Kind_{i}.{{ v = {i} }});\n"));
    }

    source.push_str("}\n");

    let empty = allocations("main :: () {}\n", "total");
    let blocks = allocations(&source, "total");
    let per_procedure = blocks.saturating_sub(empty) / SIZE as u64;

    println!("{per_procedure} blocks per procedure");
    assert!(
        per_procedure < 400,
        "{per_procedure} blocks per procedure of a set of {SIZE}"
    );
}

/// Rendering a warning reads nothing of the file before it when the output is plain text: a file
/// with a block comment and 400 unused variables took 180 000 bytes for each warning, as each
/// one worked out how many comments were open at its line.
#[test]
fn warnings_in_plain_text_cost_the_same_however_far_into_the_file_they_are() {
    const WARNINGS: u64 = 400;

    let mut source = String::from("/* a comment */\n");

    for i in 0..WARNINGS {
        source.push_str(&format!("f{i} :: () {{\n    unused_{i} := {i};\n}}\n"));
    }

    source.push_str("main :: () {}\n");

    let (_, empty) = counts("main :: () {}\n", "total");
    let (_, bytes) = counts(&source, "total");
    let per_warning = bytes.saturating_sub(empty) / WARNINGS;

    println!("{per_warning} bytes per warning");
    assert!(per_warning < 40_000, "{per_warning} bytes per warning");
}

/// A rule that reads a procedure's body walks its tree without a list for each node: 300
/// statements of a procedure with an unused parameter took 6 700 blocks over the empty program,
/// 2 100 of them lists of children.
#[test]
fn a_rule_walking_a_body_allocates_nothing_for_each_node() {
    let mut source = String::from("f :: (x: s64, unused: s64) -> s64 {\n    a := x;\n");

    for i in 0..300 {
        source.push_str(&format!("    a = a + x * {i} - 1;\n"));
    }

    source.push_str("    return a;\n}\nmain :: () {}\n");

    let empty = allocations("main :: () {}\n", "total");
    let blocks = allocations(&source, "total").saturating_sub(empty);

    println!("{blocks} blocks over the empty program");
    assert!(blocks < 5_500, "{blocks} blocks over the empty program");
}

/// A field whose type is a name declared in the file is read without checking an expression: 400
/// fields of an aliased type took 10.6 blocks each over the empty program, 6.2 now.
#[test]
fn a_field_of_a_declared_type_allocates_no_thunk() {
    const FIELDS: u64 = 400;

    let mut source = String::from("Id :: u32;\nS :: struct {\n");

    for i in 0..FIELDS {
        source.push_str(&format!("    f{i}: Id;\n"));
    }

    source.push_str("}\nmain :: () { s: S; }\n");

    let empty = allocations("main :: () {}\n", "total");
    let per_field = allocations(&source, "total").saturating_sub(empty) * 10 / FIELDS;

    println!("{per_field} tenths of a block per field");
    assert!(per_field < 85, "{per_field} tenths of a block per field");
}

/// A procedure with an unused parameter looks for a variant in the files the program names and does
/// not load, and the files it does load are resolved once for the run: 30 files of 10
/// such procedures, with a variant of each beside them, took 201 000 blocks, 163 000 now.
#[test]
fn procedures_with_a_variant_beside_the_program_share_one_list_of_loaded_files() {
    const FILES: usize = 30;
    const PER_FILE: usize = 10;

    let mut main = String::from("#import \"Basic\";\n");
    let mut calls = String::new();
    let mut beside = Vec::new();
    let mut variants = String::new();

    for k in 0..FILES {
        let mut part = String::new();

        for i in 0..PER_FILE {
            let procedure =
                format!("f{k}_{i} :: (x: s64, y: s64) -> s64 {{ z := 1; return x; }}\n");

            part.push_str(&procedure);
            variants.push_str(&procedure);
            calls.push_str(&format!("    f{k}_{i}(1, 2);\n"));
        }

        main.push_str(&format!("#load \"part{k}.jai\";\n"));
        beside.push((format!("part{k}.jai"), part));
    }

    beside.push(("other.jai".to_string(), variants));
    main.push_str("#if false {\n    #load \"other.jai\";\n}\n");
    main.push_str(&format!("main :: () {{\n{calls}}}\n"));

    // Over the empty program, which on Windows loads declarations that the others do not.
    let empty = allocations("main :: () {}\n", "total");
    let (total, _) = counts_beside(&main, &beside, "total");
    let blocks = total.saturating_sub(empty);

    println!("{blocks} blocks over the empty program");
    assert!(blocks < 95_000, "{blocks} blocks over the empty program");
}

/// A pointer type is checked in a function context that the next constant or type reuses, so a
/// struct of 400 pointer fields took 11 blocks for each field over the empty program, 9 now.
#[test]
fn a_field_of_a_pointer_type_reuses_the_function_context_of_the_last_constant() {
    const FIELDS: u64 = 400;

    let mut source = String::from("S :: struct {\n");

    for i in 0..FIELDS {
        source.push_str(&format!("    p{i}: *u8;\n"));
    }

    source.push_str("}\nmain :: () { s: S; }\n");

    let empty = allocations("main :: () {}\n", "total");
    let per_field = allocations(&source, "total").saturating_sub(empty) / FIELDS;

    println!("{per_field} blocks per field");
    assert!(per_field < 10, "{per_field} blocks per field");
}

/// A procedure with an unused parameter looks only at the procedures of its file that share its name for a
/// variant, not at all of them: 300 procedures took 90 000 looks when each went through the whole list.
#[test]
fn looking_for_a_variant_does_not_go_through_every_procedure_of_the_file() {
    const PROCEDURES: u64 = 300;

    let mut source = String::new();
    let mut calls = String::new();

    for i in 0..PROCEDURES {
        source.push_str(&format!(
            "f{i} :: (x: s64, y: s64) -> s64 {{ z := 1; return x; }}\n"
        ));
        calls.push_str(&format!("    f{i}(1, 2);\n"));
    }

    source.push_str(&format!("main :: () {{\n{calls}}}\n"));
    counts(&source, "total");

    let probes = stat("variant-probes");

    println!("{probes} procedures looked at");
    assert!(
        probes <= PROCEDURES,
        "{probes} procedures looked at for {PROCEDURES}"
    );
}

/// Whether a procedure is overloaded is known at the second declaration of its name: 100 overloads took 10 000
/// looks when each went through all of them, and 400 took 160 000.
#[test]
fn asking_whether_a_procedure_is_overloaded_does_not_go_through_every_overload() {
    const OVERLOADS: u64 = 100;

    let mut source = String::new();
    let mut calls = String::new();

    for i in 0..OVERLOADS {
        source.push_str(&format!(
            "S{i} :: struct {{ a: s64; }}\nf :: (x: S{i}, y: s64) -> s64 {{ z := 1; return x.a; }}\n"
        ));
        calls.push_str(&format!("    v{i}: S{i}; f(v{i}, 2);\n"));
    }

    source.push_str(&format!("main :: () {{\n{calls}}}\n"));
    counts(&source, "total");

    let probes = stat("shared-name-probes");

    println!("{probes} declarations looked at");
    // The program's own, and those of the few procedures every program has.
    assert!(
        probes <= 3 * OVERLOADS,
        "{probes} declarations looked at for {OVERLOADS} overloads"
    );
}

/// What calls need to know about a large overload set is worked out again while a type in it is still to be
/// made, and then kept: 200 calls worked it out 403 times when the answer from before was the one found again.
#[test]
fn a_large_overload_set_asked_for_too_early_is_worked_out_once_more_and_kept() {
    const OVERLOADS: usize = 40;
    const CALLS: usize = 200;

    let mut source = String::from(
        "#insert #run make();\n\
         make :: () -> string { v: S0; f(v, 1); return \"Made :: struct { a: s64; }\"; }\n\
         f :: (x: Made, y: s64) -> s64 { return 1; }\n",
    );
    let mut calls = String::new();

    for i in 0..OVERLOADS {
        source.push_str(&format!(
            "S{i} :: struct {{ a: s64; }}\nf :: (x: S{i}, y: s64) -> s64 {{ return x.a + y; }}\n"
        ));
    }

    for i in 0..CALLS {
        calls.push_str(&format!("    v{i}: S{}; f(v{i}, 2);\n", i % OVERLOADS));
    }

    source.push_str(&format!("main :: () {{\n{calls}}}\n"));
    counts(&source, "total");

    let answers = stat("large-set-answers");

    println!("{answers} answers worked out");
    assert!(answers <= 10, "{answers} answers worked out");
}

/// Whether a block holds an `#insert` is looked up in the places the file's directives are written, not by going
/// through the block's tokens for each variable: 300 unused variables took 300 looks, as many as there are variables,
/// where a scan of the block takes one for each of its tokens.
#[test]
fn asking_whether_a_block_has_an_insert_does_not_go_through_its_tokens() {
    const VARIABLES: u64 = 300;

    let mut source = String::from("main :: () {\n");

    for i in 0..VARIABLES {
        source.push_str(&format!("    v{i} := {i};\n"));
    }

    source.push_str("}\n");
    counts(&source, "total");

    let probes = stat("insert-probes");

    println!("{probes} looks");
    assert!(
        (VARIABLES..=2 * VARIABLES).contains(&probes),
        "{probes} looks for {VARIABLES} variables"
    );
}

/// The rules that look at a body's variables read them from what the walk that finds the procedures noted, and do
/// not go through the body again: 300 variables of 4 nodes each were visited 20 times each over the empty program,
/// 16 now.
#[test]
fn the_rules_do_not_walk_a_procedures_body_again_for_its_variables() {
    const VARIABLES: u64 = 300;

    let mut source = String::from("main :: () {\n");

    for i in 0..VARIABLES {
        source.push_str(&format!("    v{i} := {i} + {i};\n"));
    }

    source.push_str("}\n");
    counts("main :: () {}\n", "total");

    let empty = stat("tree-nodes-visited");

    counts(&source, "total");

    let visited = stat("tree-nodes-visited").saturating_sub(empty);

    println!("{visited} nodes visited for {VARIABLES} variables");
    assert!(visited < 18 * VARIABLES, "{visited} nodes visited");
}

/// The empty program the imports of a module are measured against. It has a `#run`, as the
/// modules do, so a build for another processor, which makes a second compiler for the host
/// to run it in (`host-twins-built`), pays for that in both.
const EMPTY: &str = "main :: () {}\n#run { value := 1; };\n";

/// Importing `Extensions/System` does not declare the whole C library: it asks the system for the process id through
/// the file bindings that `Extensions/File` uses too, so it costs about what opening files does. With the `POSIX`
/// module it cost half as much again.
#[test]
fn importing_system_does_not_declare_the_whole_c_library() {
    // The host, and Windows, whose `System` asks for the kernel declarations it uses, not every Windows declaration.
    for arguments in [&[][..], &["-os", "windows", "-cpu", "x64"][..]] {
        let file = counts_for(
            "File :: #import \"Extensions/File\";\nmain :: () { File.exists(\"x\"); }\n",
            &[],
            "total",
            arguments,
        )
        .0;
        let system = counts_for(
            "System :: #import \"Extensions/System\";\nmain :: () { System.process_id(); }\n",
            &[],
            "total",
            arguments,
        )
        .0;

        println!("{arguments:?}: file {file} blocks, system {system} blocks");
        assert!(
            system * 10 < file * 11,
            "importing System {arguments:?} costs {system} blocks, a program that uses File {file}"
        );
    }
}

/// A module that calls only a few Windows procedures imports the parts of the Windows declarations that hold them
/// (`internal/bindings/windows-api/<part>`), not all twelve: the whole of them is about 140 000 blocks. The generated
/// declarations do the same, reading from their own text which parts they name (`dxgi` imports `types` and `com`).
/// Each limit is in tenths of the cost of an empty program, which on Windows already loads `kernel` and the parts it
/// uses.
#[test]
fn importing_a_module_does_not_declare_the_whole_windows_api() {
    let modules = [
        ("Print_Color", 12),
        ("Shared_Memory_Channel", 12),
        ("Unmapping_Allocator", 12),
        ("Extensions/Service", 12),
        ("File", 15),
        ("File_Utilities", 15),
        ("dxgi", 13),
        ("d3d12", 17),
        ("Vulkan", 25),
        ("GL", 21),
        ("SDL", 13),
    ];

    for cpu in ["x64", "arm64"] {
        let arguments = ["-os", "windows", "-cpu", cpu];
        let empty = counts_for(EMPTY, &[], "total", &arguments).0;

        for (module, tenths) in modules {
            let source = format!("M :: #import \"{module}\";\nmain :: () {{}}\n");
            let blocks = counts_for(&source, &[], "total", &arguments).0;

            println!("{cpu} {module}: empty {empty} blocks, module {blocks} blocks");
            assert!(
                blocks * 10 < empty * tenths,
                "importing {module} on Windows {cpu} costs {blocks} blocks, an empty program {empty}"
            );
        }
    }
}

/// Deflate takes its checksums from `Digest.crc32` and `Digest.adler32`, not from a hasher of `Digest.checksum`: a
/// hasher brings the code of every algorithm along, which cost the examples that compress 10 percent of a compile.
#[test]
fn a_deflate_checksum_does_not_make_a_hasher() {
    let direct = allocations(
        "#import \"Basic\";\nDeflate :: #import \"Extensions/Deflate\";\nmain :: () { print(\"%\\n\", Deflate.crc32(cast([] u8) \"abc\")); }\n",
        "bodies",
    );
    let hasher = allocations(
        "#import \"Basic\";\nDigest :: #import \"Extensions/Digest\";\nmain :: () { print(\"%\\n\", Digest.checksum(.CRC32, \"abc\")); }\n",
        "bodies",
    );

    println!("direct {direct} blocks, hasher {hasher} blocks");
    assert!(
        direct < hasher,
        "a CRC-32 from Deflate costs {direct} blocks in bodies, from a hasher {hasher}"
    );
}

/// A file that names no suppression is not walked to find them: 300 variables of 4 nodes each are visited once more
/// when a comment names one.
#[test]
fn a_file_without_suppressions_is_not_walked_for_them() {
    const VARIABLES: u64 = 300;

    let mut source = String::from("main :: () {\n");

    for i in 0..VARIABLES {
        source.push_str(&format!("    v{i} := {i} + {i};\n"));
    }

    source.push_str("}\n");
    counts(&source, "total");

    let plain = stat("tree-nodes-visited");

    counts(
        &format!("{source}// jailint: allow(unused_variable)\n"),
        "total",
    );

    let with_comment = stat("tree-nodes-visited");

    println!("{plain} nodes visited, {with_comment} with a suppression");
    assert!(
        with_comment >= plain + 2 * VARIABLES,
        "{plain} nodes visited, {with_comment} with a suppression"
    );
}

/// A file the program loads is not read for variants, though a `#load` names it: 300 procedures
/// of a loaded file were walked once for the rules and once more for the variants.
#[test]
fn a_loaded_file_is_not_read_again_for_variants() {
    const PROCEDURES: u64 = 300;

    let mut part = String::from("f :: (a: s64, b: s64) -> s64 { return a; }\n");

    for i in 0..PROCEDURES {
        part.push_str(&format!(
            "g{i} :: (x: s64) -> s64 {{ return x + x + x; }}\n"
        ));
    }

    let main = "#load \"part.jai\";\nmain :: () { f(1, 2); }\n";
    let beside = [("part.jai".to_string(), part)];

    counts_beside("main :: () { }\n", &[], "total");

    let empty = stat("tree-nodes-visited");

    counts_beside(main, &beside, "total");

    let visited = stat("tree-nodes-visited").saturating_sub(empty);

    println!("{visited} nodes visited for {PROCEDURES} procedures");
    assert!(visited < 12 * PROCEDURES, "{visited} nodes visited");
}

/// Whether `a - b` makes a float is found by trying it, which runs no `#modify`: a try that finds
/// no operator is no error, so nothing looks through the standard library for a module to suggest.
#[test]
fn trying_an_operator_does_not_read_the_standard_librarys_index() {
    let source = "Vec :: struct (T: Type) { x: T; }
operator - :: (a: Vec($T), b: Vec(T)) -> Vec(T) #modify { return T == float; } { return .{a.x - b.x}; }
main :: () { v: Vec(float); w := v - v; if w.x != 0 return; }
";

    counts_beside(source, &[], "total");
    assert_eq!(stat("stdlib-index-reads"), 0);
}
