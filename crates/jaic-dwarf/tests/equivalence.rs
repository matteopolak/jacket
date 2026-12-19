//! Ours: the encoder's sections are byte for byte what the gimli-based writer it replaced made,
//! relocations included, for programs with every kind of type, scopes, several files, wasm's
//! 4-byte addresses and a frame local, enough functions for several compile units, and line
//! programs that jump back, far and not at all. `golden.txt` holds a digest of what that writer
//! made for each case (sections, bytes and relocations); the cases are `compare_named`'s names.
use std::sync::Arc;

use jaic::abi::Arch;
use jaic::ir::Program;
use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{TargetCpu, TargetOs};


const MAIN: &str = r#"
#load "other.jai";

Point :: struct { x: s32; y: float; }
Color :: enum u8 { RED; GREEN :: 5; BLUE; }
Wide :: enum s64 { LOW :: -3; HIGH :: 9; }
Flags :: enum_flags u16 { A; B; C; }
Pair :: union { i: s64; f: float64; }
Outer :: struct {
    Inner :: struct { a: s64; b: *Outer; }
    inner: Inner;
    name: string;
    list: [..] s64;
    view: [] Point;
    fixed: [3] Point;
    next: *Outer;
    flag: bool;
    ch: u8;
}

counter: s64 = 7;
ratio: float32 = 1.5;
origin: Point;

scale :: (v: Point, k: float) -> Point {
    r := v;
    r.y *= k;
    return r;
}

total_of :: (xs: [] $T) -> T {
    total: T;
    for xs {
        doubled := it * 2;
        total += doubled;
    }
    return total;
}

helper :: (o: *Outer, mode: Color, flags: Flags) -> s64 {
    n: s64 = 0;
    if o {
        inner := o.inner;
        n += inner.a;
        {
            deeper := n * 2;
            n += deeper;
        }
    }
    return n + cast(s64) mode + cast(s64) flags;
}

main :: () {
    p := Point.{3, 1.5};
    arr: [4] s64 = .[1, 2, 3, 4];
    w := Wide.HIGH;
    u: Pair;
    u.i = 4;
    q := scale(p, 2);
    s := total_of(arr);
    f := total_of(float.[1.5, 2.5]);
    counter += helper(null, .GREEN, .A | .C) + cast(s64) w + s + cast(s64) f + cast(s64) q.x;
    other_work(counter);
}
"#;

const OTHER: &str = r"
other_work :: (n: s64) {
    local := n + 1;
    if local > 3 {
        inner := local * 2;
        counter_copy = inner;
    }
}

counter_copy: s64;
";

fn compile(sources: &[(&str, String)], os: TargetOs) -> Program {
    let mut options = Options::host();

    options.os = os;
    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    options.stack_trace = false;
    options.debug_info = true;
    let mut fs = VirtualFs::default();

    for (name, text) in sources {
        fs.insert(name, text.as_bytes());
    }

    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(error) = c.compile_sources(&[ProgramSource::File(sources[0].0.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }

    c.collect_debug_types();
    c.out.program.clone()
}

/// A record per function with debug information: lines in several scopes, a gap, variables in
/// frame slots (every third by address), and some with no home.
fn records(program: &Program, wasm: bool) -> Vec<jaic_dwarf::FuncDebug> {
    records_with(program, wasm, None)
}

/// [`records`], or with `seed` lines and addresses that jump about: back, far and not at all.
fn records_with(program: &Program, wasm: bool, seed: Option<u64>) -> Vec<jaic_dwarf::FuncDebug> {
    let mut state = seed.unwrap_or(0);
    let mut next = move |n: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % n
    };

    use jaic_dwarf::{FuncDebug, SrcLoc, first_line};

    let mut out = Vec::new();

    for (index, func) in program.funcs.iter().enumerate() {
        let (Some(func), Some(debug)) = (
            func.as_ref(),
            func.as_ref().and_then(|f| f.debug.as_deref()),
        ) else {
            continue;
        };
        let first = first_line(func).unwrap_or(debug.line);
        let scopes = debug.scopes.len().max(1) as u32;
        let loc = |line: u32, col: u32, scope: u32| SrcLoc {
            file: func.source_file,
            line,
            col,
            scope: scope % scopes,
        };
        let mut size = 100 + index as u32 % 7 * 16;
        let mut locs = vec![
            loc(first, 1, 0),
            loc(first + 1, 5, 1),
            loc(first + 1, 9, 1),
            loc(first + 2, 3, scopes - 1),
            loc(first + 4, 1, 0),
        ];
        let mut ranges = vec![
            (12, 20, 0),
            (20, 40, 1),
            (40, 52, 2),
            (60, 80, 3),
            (80, size, 4),
        ];

        if seed.is_some() {
            locs.clear();
            ranges.clear();
            let mut at = next(40) as u32;
            let mut line = first;

            for i in 0..(2 + next(30)) {
                line = match next(5) {
                    0 => line.saturating_sub(next(60) as u32),
                    1 => line + next(400) as u32,
                    2 => line,
                    _ => line + next(6) as u32,
                };
                let mut l = loc(line, next(80) as u32, next(4) as u32);

                if next(7) == 0 {
                    l.file = (l.file + 1) % program.file_paths.len().max(1) as u32;
                }

                locs.push(l);
                let len = [0, 1, 3, 17, 18, 40, 200, 300][next(8) as usize] as u32 + 1;
                let gap = [0, 0, 0, 5, 90, 700][next(6) as usize] as u32;

                ranges.push((at + gap, at + gap + len, i as u32));
                at += gap + len;
            }

            size = at + next(20) as u32;
        }

        out.push(FuncDebug {
            index,
            name: debug.name.clone(),
            first_line: Some(first),
            locs,
            ranges,
            vars: debug
                .vars
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    (i % 5 != 4).then_some((
                        -8 * (i as i64 + 1) - 1000 * (i as i64 / 40),
                        v.arg > 0 || i % 3 == 2,
                    ))
                })
                .collect(),
            size,
            frame_size: 48,
            frame_local: wasm.then_some(index as u32 % 3),
        });
    }

    out
}

/// A section's name, bytes and relocations as comparable values.
type Flat = Vec<(String, Vec<u8>, Vec<(usize, u8, String, i64)>)>;

fn flat_new(e: &jaic_dwarf::Encoded<u32>) -> Flat {
    e.sections
        .iter()
        .map(|(id, data, relocs)| {
            (
                id.name().to_string(),
                data.clone(),
                relocs
                    .iter()
                    .map(|r| {
                        let target = match r.target {
                            jaic_dwarf::RelocationTarget::Symbol(i) => {
                                format!("sym {}", e.symbols[i])
                            }
                            jaic_dwarf::RelocationTarget::Section(s) => format!("sec {}", s.name()),
                        };

                        (r.offset, r.size, target, r.addend)
                    })
                    .collect(),
            )
        })
        .collect()
}

/// FNV-1a over everything a comparison looks at.
#[allow(
    clippy::disallowed_methods,
    reason = "a digest of host bytes, not program data: the golden values fix its byte order"
)]
fn digest(flat: &Flat) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };

    for (name, data, relocs) in flat {
        eat(name.as_bytes());
        eat(&(data.len() as u64).to_le_bytes());
        eat(data);

        for (offset, size, target, addend) in relocs {
            eat(format!("{offset} {size} {target} {addend};").as_bytes());
        }
    }

    h
}

fn compare_named(
    name: &str,
    program: &Program,
    arch: Arch,
    address_size: u8,
    wasm: bool,
    seed: Option<u64>,
) {
    let funcs: Vec<_> = records_with(program, wasm, seed)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            // Symbol numbers stand for the functions, so a swapped symbol shows.
            (
                jaic_dwarf::Symbol {
                    symbol: i as u32 + 100,
                    external: i % 2 == 0,
                },
                r,
            )
        })
        .collect();
    let globals: Vec<_> = (0..program.globals.len())
        .map(|i| {
            (i % 4 != 3).then_some(jaic_dwarf::Symbol {
                symbol: 5000 + i as u32,
                external: i % 2 == 1,
            })
        })
        .collect();
    let new =
        jaic_dwarf::describe_sized(program, arch, address_size, "jaic (test)", &funcs, &globals)
            .unwrap();
    let got = digest(&flat_new(&new));
    let golden = include_str!("golden.txt");
    let want = golden
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no golden digest for `{name}`"));

    assert_eq!(
        format!("{got:016x}"),
        want,
        "the sections of `{name}` are not what the gimli-based writer made"
    );
}

fn program_of_the_fixture(os: TargetOs) -> Program {
    compile(
        &[
            ("/app/main.jai", MAIN.into()),
            ("/app/other.jai", OTHER.into()),
        ],
        os,
    )
}

#[test]
fn x86_64_programs_are_byte_for_byte_the_same() {
    compare_named(
        "x86_64",
        &program_of_the_fixture(TargetOs::Linux),
        Arch::X86_64,
        8,
        false,
        None,
    );
}

#[test]
fn arm64_programs_are_byte_for_byte_the_same() {
    compare_named(
        "arm64",
        &program_of_the_fixture(TargetOs::Linux),
        Arch::Aarch64,
        8,
        false,
        None,
    );
}

#[test]
fn wasm_programs_are_byte_for_byte_the_same() {
    let program = program_of_the_fixture(TargetOs::Linux);

    compare_named("wasm32", &program, Arch::Wasm, 4, true, None);
    compare_named("wasm64", &program, Arch::Wasm, 8, true, None);
}

#[test]
fn a_large_program_with_several_units_is_the_same() {
    let mut source = String::new();

    for i in 0..1300 {
        source.push_str(&format!(
            "step_{i} :: (x: s64) -> s64 {{ y := x + {i}; if y > 3 {{ z := y * 2; return z; }} return y; }}\n"
        ));
    }

    source.push_str("main :: () { total := 0;\n");

    for i in 0..1300 {
        source.push_str(&format!("total += step_{i}(total);\n"));
    }

    source.push_str("}\n");
    compare_named(
        "large",
        &compile(&[("/app/main.jai", source)], TargetOs::Linux),
        Arch::X86_64,
        8,
        false,
        None,
    );
}


#[test]
fn line_programs_with_big_and_backward_steps_are_the_same() {
    let program = program_of_the_fixture(TargetOs::Linux);

    for seed in 1..400 {
        compare_named(
            &format!("lines-{seed}"),
            &program,
            Arch::X86_64,
            8,
            false,
            Some(seed),
        );
    }
}

/// A program of many small procedures and its records, for counting instructions.
fn cost_program() -> (Program, usize) {
    let mut source = String::new();

    for i in 0..1500 {
        source.push_str(&format!(
            "step_{i} :: (x: s64, p: *s64) -> s64 {{ y := x + {i}; if y > 3 {{ z := y * 2; w := z + 1; return w; }} for 1..3 {{ y += it; }} return y; }}\n"
        ));
    }

    source.push_str("main :: () { total := 0;\n");

    for i in 0..1500 {
        source.push_str(&format!("total += step_{i}(total, null);\n"));
    }

    source.push_str("}\n");
    let program = compile(&[("/app/main.jai", source)], TargetOs::Linux);
    let insts = program
        .funcs
        .iter()
        .flatten()
        .map(|f| f.blocks.iter().map(|b| b.insts.len() + 1).sum::<usize>())
        .sum();

    (program, insts)
}

fn cost_funcs(program: &Program) -> Vec<(jaic_dwarf::Symbol<u32>, jaic_dwarf::FuncDebug)> {
    records(program, false)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            (
                jaic_dwarf::Symbol {
                    symbol: i as u32,
                    external: false,
                },
                r,
            )
        })
        .collect()
}

/// `valgrind --tool=cachegrind <this test binary> --ignored --exact cost_built` (release), then
/// the same for `cost_new` and `cost_old`: the difference of instructions over the IR
/// instructions printed is what describing the program costs per IR instruction.
#[test]
#[ignore = "run under cachegrind: see the doc comment"]
fn cost_built() {
    let (program, insts) = cost_program();
    let funcs = cost_funcs(&program);

    println!("IR instructions {insts}, functions {}", funcs.len());
}

#[test]
#[ignore = "run under cachegrind: see the doc comment of `cost_built`"]
fn cost_new() {
    let (program, insts) = cost_program();
    let funcs = cost_funcs(&program);
    let e = jaic_dwarf::describe(&program, Arch::X86_64, "jaic (test)", &funcs, &[]).unwrap();

    println!(
        "IR instructions {insts}, bytes {}",
        e.sections.iter().map(|s| s.1.len()).sum::<usize>()
    );
}
