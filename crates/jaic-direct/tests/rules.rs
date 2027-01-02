//! Ours: every reason `direct` leaves a build to another code generator is a [`Rule`], with a
//! row in docs/maintainers/compiler/direct-backend.md. Each rule here has a build that meets it, refused by the
//! check, which runs before any code is made.
use jaic::ir::{
    AggLayout, Builder, CAbi, Callee, Conv, Foreign, ForeignId, Intrinsic, Program, Sig, Ty,
    WideArith, WideFloat, WideIntArith, WideIntOp, WideOp,
};
use jaic::target::Target;
use jaic_direct::{Error, Rule, check_build};
use jaic_native::{OptLevel, Options};

const X64: &str = "x86_64-unknown-linux-gnu";
const WASM: &str = "wasm64-unknown-wasi";

fn sig(params: Vec<Ty>) -> Sig {
    Sig {
        params,
        returns: Vec::new(),
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

/// A program of one procedure whose body `body` writes.
fn program(body: impl FnOnce(&mut Builder)) -> Program {
    let mut p = Program::default();
    let main = p.reserve_func_with_sig("main".into(), sig(Vec::new()), 1);
    let mut b = Builder::new("main".into(), sig(Vec::new()));

    body(&mut b);
    b.ret(Vec::new());
    p.funcs[main.0 as usize] = Some(b.finish());
    p
}

/// A procedure that uses `op` on the address of a slot.
fn intrinsic(op: Intrinsic, args: usize) -> Program {
    program(|b| {
        let slot = b.slot(48, 16);
        let at = b.slot_addr(slot);

        b.intrinsic(op, vec![at; args], &[]);
    })
}

/// A build that meets `rule`: the program, the target and the options.
fn build(rule: Rule) -> (Program, &'static str, Options) {
    let empty = || program(|_| {});
    let option = |set: fn(&mut Options)| {
        let mut options = Options::default();

        set(&mut options);
        (empty(), X64, options)
    };
    let on = |target, program| (program, target, Options::default());

    match rule {
        Rule::OptimizedBuild => option(|o| o.opt_level = OptLevel::O2),
        Rule::Sanitizers => option(|o| o.sanitize.address = true),
        Rule::EmitIr => option(|o| o.emit_ir = Some("out.ll".into())),
        Rule::TargetFeatures => option(|o| o.cpu = Some("x86-64-v3".into())),
        Rule::IrOutput => option(|o| o.codegen.bitcode_after = Some("out.bc".into())),
        Rule::LlvmPasses => option(|o| o.codegen.o0_passes = Some("default<O0>".into())),
        Rule::FramePointers => option(|o| o.codegen.frame_pointers = Some(false)),
        Rule::MachineLevel => option(|o| o.codegen.machine_level = Some(OptLevel::O2)),
        Rule::Target => on("i686-linux-gnu", empty()),
        Rule::ModuleAsm => {
            let mut p = empty();

            p.module_asm.push("nop".into());
            on(X64, p)
        }
        Rule::WideFloat => on(
            X64,
            intrinsic(
                Intrinsic::Wide(WideOp::Arith(WideArith::Add), WideFloat::Binary16),
                3,
            ),
        ),
        // Windows has no runtime routine for it, and this program no `Runtime_Support`.
        Rule::WideInt => on(
            "x86_64-pc-windows-msvc",
            intrinsic(
                Intrinsic::WideInt(WideIntOp::Arith(WideIntArith::Div), true),
                3,
            ),
        ),
        Rule::LlvmIntrinsic => {
            let mut p = program(|b| {
                b.call(Callee::Foreign(ForeignId(0)), Vec::new(), &[]);
            });

            p.foreigns.push(Foreign {
                symbol: "llvm.readcyclecounter".into(),
                library: None,
                sig: sig(Vec::new()),
                is_data: false,
            });
            on(X64, p)
        }
        Rule::OverAlignedArgument => {
            let wide = AggLayout {
                size: 32,
                align: 32,
                member_align: 8,
                fields: vec![(0, Ty::I64)],
            };
            let mut taking = sig(vec![Ty::Ptr]);

            taking.conv = Conv::C;
            taking.c_abi = Some(Box::new(CAbi {
                params: vec![Some(wide)],
                ..CAbi::default()
            }));

            let mut p = program(|b| {
                let slot = b.slot(32, 32);
                let at = b.slot_addr(slot);

                b.call(Callee::Foreign(ForeignId(0)), vec![at], &[]);
            });

            p.foreigns.push(Foreign {
                symbol: "take".into(),
                library: None,
                sig: taking,
                is_data: false,
            });
            on(X64, p)
        }
        Rule::FrameSize => on(
            "aarch64-linux-gnu",
            program(|b| {
                b.slot(16 << 20, 16);
            }),
        ),
        Rule::Section => {
            let mut p = program(|_| {});

            for func in p.funcs.iter_mut().flatten() {
                func.section = Some(".placed".into());
            }

            on(X64, p)
        }
        Rule::WasmStacks => on(WASM, intrinsic(Intrinsic::FiberFree, 1)),
        Rule::WasmCycleCounter => on(WASM, intrinsic(Intrinsic::CycleCounter, 0)),
    }
}

#[test]
fn each_rule_has_a_build_the_check_refuses() {
    for rule in Rule::ALL {
        let (mut program, target, mut options) = build(rule);

        options.target = Some(target.parse::<Target>().expect("a target"));

        match check_build(&mut program, &options) {
            Err(Error::Unsupported {
                rule: found, ..
            }) => assert_eq!(found, rule),
            other => panic!("{rule:?}: {other:?}"),
        }

        // Another code generator gets all of the program.
        assert!(program.funcs.iter().all(Option::is_some), "{rule:?}");
    }
}

#[test]
fn the_documented_table_lists_the_rules() {
    let page = test_support::repo::root().join("docs/maintainers/compiler/direct-backend.md");
    // A Windows checkout ends its lines with CRLF.
    let page = std::fs::read_to_string(&page)
        .expect("the page")
        .replace("\r\n", "\n");
    let (_, section) = page
        .split_once("\n## What `direct` leaves to LLVM\n")
        .expect("the section");
    let section = section.split("\n## ").next().unwrap_or(section);
    let listed: Vec<&str> = section
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(name, _)| name)
        .collect();

    assert_eq!(listed, Rule::ALL.map(Rule::name));
}
