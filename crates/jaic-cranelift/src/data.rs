//! Module-level symbols: the program's functions, foreign symbols, globals and the C library
//! helpers lowering calls, declared before any function is compiled.
use std::borrow::Cow;

use cranelift_codegen::ir;
use cranelift_codegen::isa::CallConv;
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, ModuleRelocTarget};
use cranelift_object::ObjectModule;
use jaic::abi::Arch;
use jaic::fxhash::HashMap;
use jaic::ir::{
    ArmSha, Linkage as IrLinkage, Program, RelocTarget, Ty, X86Fence, X86Inst, X86Prefetch, X86Sha,
};
use jaic::target::Target;

use super::abi::{Lowered, lower_sig};
use super::record::{Ident, Idents};
use super::x86_inst;
use super::{Error, R, unsupported};

/// What a foreign symbol is to the code that uses it.
pub(crate) enum ForeignSym {
    Func(FuncId),
    Data(DataId),
    /// Data a Windows DLL exports: `__imp_<name>`, the import address table entry that holds
    /// its address (import libraries define no `<name>` for data).
    DllData(DataId),
    /// `#intrinsic "llvm.<name>"`: lowered as the operation it names (`intrinsics::llvm`).
    /// `#intrinsic "llvm.<name>"`: the operation it names, if this backend lowers it.
    Llvm {
        name: String,
        op: Option<jaic::ir::LlvmIntrinsic>,
    },
    /// Nothing refers to it (`Program::referenced_foreigns`), so the object does not declare it.
    Unreferenced,
}

/// A C library function lowering calls (`memcmp` for `Memcmp`, `write` for `CompilerWrite`...).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Helper {
    Memcmp,
    Write,
    Sin,
    Sinf,
    Cos,
    Cosf,
    Round,
    Roundf,
    /// Reports a failed null check and traps (`checks::null_fail_function`).
    NullFail,
    /// Reads the cycle counter: `rdtsc` on x86-64, the virtual counter on `AArch64` (the cycle
    /// counter itself is not readable from user code there).
    CycleCounter,
    /// A spin-wait hint: `pause`, or `yield`.
    Pause,
    /// x86-64: calls the C-variadic function whose address is in the pinned register `r15`
    /// after setting `%al`, which System V has a variadic call pass as an upper bound on the
    /// vector registers its arguments use, and which Cranelift does not set.
    VariadicCall,
    /// x86-64 `cpuid`: `jaic.cpuid(leaf, subleaf, out)` stores eax, ebx, ecx and edx at `out`
    /// (Cranelift has no `cpuid`, and it returns four values, one of them in `rbx`, which the
    /// code must keep).
    CpuId,
    /// x86-64 `xgetbv`: `jaic.xgetbv(index, out)` stores edx then eax at `out`.
    Xgetbv,
    /// x86-64 `rdtscp`: `jaic.rdtscp(out) -> timestamp` stores `IA32_TSC_AUX` as a 32-bit value
    /// at `out`.
    Rdtscp,
    /// x86-64 `lfence`, `sfence` or `mfence`.
    Fence(X86Fence),
    /// x86-64 `prefetcht0`, `prefetcht1`, `prefetcht2` or `prefetchnta` of the address given.
    Prefetch(X86Prefetch),
    /// x86-64 `rdrand` or `rdseed` of `bits` (16, 32 or 64): `jaic.rdrand32(out) -> value`
    /// stores the success flag (CF) as a byte at `out`; the value is the low `bits` of the
    /// result.
    Random {
        seed: bool,
        bits: u8,
    },
    /// x86-64 SHA extension instruction: `jaic.sha256rnds2(dst, a, b, wk)` stores the result on
    /// the 16-byte values at `a`, `b` (and `wk`) at `dst`.
    Sha(X86Sha),
    /// An x86-64 instruction an `#asm` block names, on operands of this size (`x86_inst`).
    X86Inst(X86Inst, Ty),
    /// arm64 SHA instruction: `jaic.arm_sha256h(dst, a, b, c)` stores the result on the values at
    /// `a`, `b` and `c` at `dst`.
    ArmSha(ArmSha),
    /// x86-64 `syscall`: `jaic.syscall(args) -> result` loads the number and six arguments from
    /// the seven 64-bit words at `args`.
    Syscall,
    /// `jaic::fiber`'s `jaic_fiber_switch(from, to)`.
    FiberSwitch,
    /// `jaic::fiber`'s `jaic_fiber_prepare(top, entry, arg) -> sp`.
    FiberPrepare,
    /// The runtime library's 128-bit routines (`wide_int`): signed and unsigned division and
    /// remainder, conversions between a 128-bit integer and a `float64` or `float32`.
    Divti3,
    Udivti3,
    Modti3,
    Umodti3,
    Floattidf,
    Floatuntidf,
    Floattisf,
    Floatuntisf,
    Fixdfti,
    Fixunsdfti,
}

impl Helper {
    fn name(self) -> Cow<'static, str> {
        if let Helper::X86Inst(op, ty) = self {
            return Cow::Owned(x86_inst::name(op, ty));
        }

        Cow::Borrowed(match self {
            Helper::Memcmp => "memcmp",
            Helper::Write => "write",
            Helper::Sin => "sin",
            Helper::Sinf => "sinf",
            Helper::Cos => "cos",
            Helper::Cosf => "cosf",
            Helper::Round => "round",
            Helper::Roundf => "roundf",
            Helper::NullFail => "jaic.null_fail",
            Helper::CycleCounter => "jaic.cycle_counter",
            Helper::Pause => "jaic.pause",
            Helper::CpuId => "jaic.cpuid",
            Helper::Xgetbv => "jaic.xgetbv",
            Helper::Rdtscp => "jaic.rdtscp",
            Helper::Fence(X86Fence::Load) => "jaic.lfence",
            Helper::Fence(X86Fence::Store) => "jaic.sfence",
            Helper::Fence(X86Fence::Full) => "jaic.mfence",
            Helper::Prefetch(X86Prefetch::T0) => "jaic.prefetcht0",
            Helper::Prefetch(X86Prefetch::T1) => "jaic.prefetcht1",
            Helper::Prefetch(X86Prefetch::T2) => "jaic.prefetcht2",
            Helper::Prefetch(X86Prefetch::NonTemporal) => "jaic.prefetchnta",
            Helper::Random {
                seed: false,
                bits: 16,
            } => "jaic.rdrand16",
            Helper::Random {
                seed: false,
                bits: 32,
            } => "jaic.rdrand32",
            Helper::Random {
                seed: false, ..
            } => "jaic.rdrand64",
            Helper::Random {
                seed: true,
                bits: 16,
            } => "jaic.rdseed16",
            Helper::Random {
                seed: true,
                bits: 32,
            } => "jaic.rdseed32",
            Helper::Random {
                seed: true, ..
            } => "jaic.rdseed64",
            Helper::Sha(op) => match op {
                X86Sha::Sha1Rnds4(0) => "jaic.sha1rnds4_0",
                X86Sha::Sha1Rnds4(1) => "jaic.sha1rnds4_1",
                X86Sha::Sha1Rnds4(2) => "jaic.sha1rnds4_2",
                X86Sha::Sha1Rnds4(_) => "jaic.sha1rnds4_3",
                X86Sha::Sha1Nexte => "jaic.sha1nexte",
                X86Sha::Sha1Msg1 => "jaic.sha1msg1",
                X86Sha::Sha1Msg2 => "jaic.sha1msg2",
                X86Sha::Sha256Rnds2 => "jaic.sha256rnds2",
                X86Sha::Sha256Msg1 => "jaic.sha256msg1",
                X86Sha::Sha256Msg2 => "jaic.sha256msg2",
            },
            Helper::ArmSha(op) => match op {
                ArmSha::Sha1c => "jaic.arm_sha1c",
                ArmSha::Sha1p => "jaic.arm_sha1p",
                ArmSha::Sha1m => "jaic.arm_sha1m",
                ArmSha::Sha1h => "jaic.arm_sha1h",
                ArmSha::Sha1su0 => "jaic.arm_sha1su0",
                ArmSha::Sha1su1 => "jaic.arm_sha1su1",
                ArmSha::Sha256h => "jaic.arm_sha256h",
                ArmSha::Sha256h2 => "jaic.arm_sha256h2",
                ArmSha::Sha256su0 => "jaic.arm_sha256su0",
                ArmSha::Sha256su1 => "jaic.arm_sha256su1",
                ArmSha::Sha512h => "jaic.arm_sha512h",
                ArmSha::Sha512h2 => "jaic.arm_sha512h2",
                ArmSha::Sha512su0 => "jaic.arm_sha512su0",
                ArmSha::Sha512su1 => "jaic.arm_sha512su1",
            },
            Helper::Syscall => "jaic.syscall",
            Helper::VariadicCall => "jaic.variadic_call",
            Helper::FiberSwitch => "jaic.fiber_switch",
            Helper::FiberPrepare => "jaic.fiber_prepare",
            Helper::Divti3 => "__divti3",
            Helper::Udivti3 => "__udivti3",
            Helper::Modti3 => "__modti3",
            Helper::Umodti3 => "__umodti3",
            Helper::Floattidf => "__floattidf",
            Helper::Floatuntidf => "__floatuntidf",
            Helper::Floattisf => "__floattisf",
            Helper::Floatuntisf => "__floatuntisf",
            Helper::Fixdfti => "__fixdfti",
            Helper::Fixunsdfti => "__fixunsdfti",
            Helper::X86Inst(..) => unreachable!("named above"),
        })
    }

    /// The machine code of a helper defined in the program as bytes: instructions Cranelift
    /// has no operation for.
    pub(crate) fn machine_code(self, arch: Arch) -> Option<Cow<'static, [u8]>> {
        const X64_VARIADIC_CALL: [u8; 8] = [
            0xb8, 8, 0, 0, 0, // mov eax, 8
            0x41, 0xff, 0xe7, // jmp r15
        ];

        use jaic::fiber::code;
        use jaic_native::machine_code;

        let aarch64 = arch.is_aarch64();
        let win64 = arch == Arch::Win64;

        match self {
            Helper::CycleCounter if aarch64 => Some(Cow::Borrowed(&machine_code::AARCH64_CYCLES)),
            Helper::CycleCounter => Some(Cow::Borrowed(&machine_code::X64_CYCLES)),
            Helper::ArmSha(op) if aarch64 => Some(Cow::Owned(machine_code::a64_sha(op))),
            Helper::Pause if aarch64 => Some(Cow::Borrowed(&machine_code::AARCH64_YIELD)),
            Helper::Pause => Some(Cow::Borrowed(&machine_code::X64_PAUSE)),
            Helper::CpuId if win64 => Some(Cow::Borrowed(&machine_code::WIN64_CPUID)),
            Helper::CpuId if !aarch64 => Some(Cow::Borrowed(&machine_code::X64_CPUID)),
            Helper::Xgetbv if win64 => Some(Cow::Borrowed(&machine_code::WIN64_XGETBV)),
            Helper::Xgetbv if !aarch64 => Some(Cow::Borrowed(&machine_code::X64_XGETBV)),
            // Only System V needs `%al` set (`Helper::VariadicCall`).
            Helper::Rdtscp
            | Helper::Fence(_)
            | Helper::Prefetch(_)
            | Helper::Sha(_)
            | Helper::X86Inst(..)
            | Helper::Random {
                ..
            }
            | Helper::Syscall
                if !aarch64 =>
            {
                Some(Cow::Owned(self.x86_code(win64)))
            }
            Helper::VariadicCall if arch == Arch::X86_64 => Some(Cow::Borrowed(&X64_VARIADIC_CALL)),
            Helper::FiberSwitch if aarch64 => Some(Cow::Borrowed(&code::AARCH64_SWITCH)),
            Helper::FiberSwitch if win64 => Some(Cow::Borrowed(&code::WIN64_SWITCH)),
            Helper::FiberSwitch => Some(Cow::Borrowed(&code::X86_64_SWITCH)),
            Helper::FiberPrepare if aarch64 => Some(Cow::Borrowed(&code::AARCH64_PREPARE)),
            Helper::FiberPrepare if win64 => Some(Cow::Borrowed(&code::WIN64_PREPARE)),
            Helper::FiberPrepare => Some(Cow::Borrowed(&code::X86_64_PREPARE)),
            _ => None,
        }
    }

    /// The bytes of an x86-64 helper whose code depends on its operands (`machine_code`); `win64`
    /// is the Microsoft x64 convention rather than System V.
    fn x86_code(self, win64: bool) -> Vec<u8> {
        use jaic_native::machine_code;

        match self {
            Helper::Rdtscp => machine_code::x64_rdtscp(win64),
            Helper::Fence(kind) => machine_code::x64_fence(kind),
            Helper::Prefetch(hint) => machine_code::x64_prefetch(hint, win64),
            Helper::Sha(op) => machine_code::x64_sha(op, win64),
            Helper::X86Inst(op, ty) => x86_inst::code(op, ty, win64),
            Helper::Random {
                seed,
                bits,
            } => machine_code::x64_random(seed, bits, win64),
            Helper::Syscall => machine_code::x64_syscall(win64),
            _ => unreachable!("`x86_code` is for the x86-64 helpers whose code has operands"),
        }
    }

    /// Defined in this object (by Cranelift or as machine code) rather than imported.
    pub(crate) fn is_local(self) -> bool {
        matches!(
            self,
            Helper::NullFail
                | Helper::CycleCounter
                | Helper::Pause
                | Helper::CpuId
                | Helper::Xgetbv
                | Helper::Rdtscp
                | Helper::Fence(_)
                | Helper::Prefetch(_)
                | Helper::Sha(_)
                | Helper::X86Inst(..)
                | Helper::ArmSha(_)
                | Helper::Random { .. }
                | Helper::Syscall
                | Helper::VariadicCall
                | Helper::FiberSwitch
                | Helper::FiberPrepare
        )
    }

    /// The C signature, as Cranelift types.
    pub(crate) fn signature(self, call_conv: CallConv) -> ir::Signature {
        use ir::types::{F32, F64, I32, I64, I128};
        let (params, returns): (&[ir::Type], &[ir::Type]) = match self {
            Helper::Memcmp => (&[I64, I64, I64], &[I32]),
            Helper::Write => (&[I32, I64, I64], &[I64]),
            Helper::Sin | Helper::Cos | Helper::Round => (&[F64], &[F64]),
            Helper::Sinf | Helper::Cosf | Helper::Roundf => (&[F32], &[F32]),
            Helper::NullFail => (&[I64, I64, I64], &[]),
            Helper::CycleCounter => (&[], &[I64]),
            Helper::CpuId => (&[I32, I32, I64], &[]),
            Helper::Xgetbv => (&[I32, I64], &[]),
            Helper::Rdtscp
            | Helper::Random {
                ..
            }
            | Helper::Syscall => (&[I64], &[I64]),
            Helper::Prefetch(_) => (&[I64], &[]),
            Helper::Sha(op) => (
                if op.sources() == 3 {
                    &[I64; 4]
                } else {
                    &[I64; 3]
                },
                &[],
            ),
            Helper::ArmSha(op) => (
                match op.sources() {
                    1 => &[I64; 2],
                    2 => &[I64; 3],
                    _ => &[I64; 4],
                },
                &[],
            ),
            Helper::Fence(_) => (&[], &[]),
            Helper::X86Inst(op, ty) => return x86_inst::signature(op, ty, call_conv),
            Helper::FiberSwitch => (&[I64, I64], &[]),
            Helper::FiberPrepare => (&[I64, I64, I64], &[I64]),
            Helper::Divti3 | Helper::Udivti3 | Helper::Modti3 | Helper::Umodti3 => {
                (&[I128, I128], &[I128])
            }
            Helper::Floattidf | Helper::Floatuntidf => (&[I128], &[F64]),
            Helper::Floattisf | Helper::Floatuntisf => (&[I128], &[F32]),
            Helper::Fixdfti | Helper::Fixunsdfti => (&[F64], &[I128]),
            // Declared bare: each call site gives the signature of the function it calls.
            Helper::Pause | Helper::VariadicCall => (&[], &[]),
        };
        let mut sig = ir::Signature::new(call_conv);

        sig.params
            .extend(params.iter().map(|&t| ir::AbiParam::new(t)));
        sig.returns
            .extend(returns.iter().map(|&t| ir::AbiParam::new(t)));
        sig
    }
}

/// What `Symbols::globals` holds for a global that output leaves out
/// (`Program::output_globals`); nothing refers to one.
pub(crate) fn omitted() -> DataId {
    DataId::from_u32(u32::MAX - 1)
}

/// Every symbol of the program, by IR id.
pub(crate) struct Symbols {
    pub(crate) call_conv: CallConv,
    pub(crate) funcs: Vec<Option<FuncId>>,
    /// The signature lowering of each function with a body (`None`: never lowered).
    pub(crate) func_sigs: Vec<Option<Lowered>>,
    pub(crate) foreigns: Vec<ForeignSym>,
    /// The signature lowering of each foreign function (`None` for data, intrinsics and
    /// C-variadic functions, whose call sites lower their own).
    pub(crate) foreign_sigs: Vec<Option<Lowered>>,
    /// The data object of each global: its own, or the shared one of the constants.
    pub(crate) globals: Vec<DataId>,
    /// Where each global that lives in the shared read-only object sits in it.
    pub(crate) offsets: Vec<Option<u32>>,
    /// The shared objects, in the order their bytes are kept.
    shared: Vec<DataId>,
    /// The bytes of each shared object, kept to the point it is defined.
    merged: std::sync::Mutex<Vec<Vec<u8>>>,
    pub(crate) helpers: HashMap<Helper, FuncId>,
    /// The path of each source file code is located in, as failed checks print it: a C string.
    pub(crate) check_files: Vec<Option<DataId>>,
    /// Whether the function or data id is defined in this module (a direct, PC-relative
    /// reference) rather than imported.
    local_funcs: Vec<bool>,
    /// Each program global's key (`Program::global_keys`), kept after the program frees them.
    pub(crate) global_keys: Vec<u64>,
    /// What each declared function and data object is, for keeping compiled code (`record`);
    /// empty when nothing is kept.
    pub(crate) idents: Idents,
    /// COFF: every reference is PC-relative, since the linker resolves an imported function
    /// to a thunk in the image and imported data is reached through `__imp_` (`DllData`).
    pub(crate) coff: bool,
}

impl Symbols {
    pub(crate) fn declare(
        module: &mut ObjectModule,
        program: &Program,
        target: Target,
        keep_code: Option<&[u64]>,
    ) -> R<Symbols> {
        let mut idents = Idents::default();
        let call_conv = module.isa().default_call_conv();
        let arch = super::isa::arch(target)?;
        let layout = target.data_layout();
        let apple = target.is_apple();
        let lower = |sig: &jaic::ir::Sig| lower_sig(sig, arch, apple, call_conv, &layout);
        let err = |e: cranelift_module::ModuleError| e.to_string();
        // The module keeps a copy of each declaration's signature that nothing reads: calls are
        // lowered from `func_sigs` and `foreign_sigs`, so a declaration carries none.
        let declared = ir::Signature::new(call_conv);
        let mut by_name: HashMap<String, FuncId> = HashMap::default();
        let mut funcs = vec![None; program.funcs.len()];
        let mut func_sigs: Vec<_> = program.funcs.iter().map(|_| None).collect();
        // Functions, and the file names they mention, are declared in the order of their keys,
        // for the same bytes from a build that took code from a cache and so numbers them
        // differently.
        let mut by_key: Vec<usize> = (0..program.funcs.len()).collect();

        by_key.sort_unstable_by_key(|&i| (program.func_keys[i], i));

        for &number in &by_key {
            let Some(func) = &program.funcs[number] else {
                continue;
            };

            if func.section.is_some() {
                return Err(unsupported(format!(
                    "placing procedure '{}' in a section (`@Section`)",
                    func.name
                )));
            }

            // `#target_features` only permits instructions; without vector operations this
            // backend has none to use, so the procedure is compiled for the baseline.
            let lowered = lower(&func.sig).map_err(|e| e.at(|| format!("in '{}'", func.name)))?;
            // An internal function is declared without a name, which the module would keep twice
            // beside the object's copy; `Symbols::name_internal` gives it its own once the
            // object is made.
            let id = match &func.linkage {
                IrLinkage::Export(name) => {
                    if let Some(&id) = by_name.get(name) {
                        id
                    } else {
                        let id = module
                            .declare_function(name, Linkage::Export, &declared)
                            .map_err(err)?;

                        by_name.insert(name.clone(), id);
                        id
                    }
                }
                IrLinkage::Internal => module.declare_anonymous_function(&declared).map_err(err)?,
            };

            if let Some(funcs) = keep_code {
                idents.func(id, Ident::Func(funcs[number]));
            }

            funcs[number] = Some(id);
            func_sigs[number] = Some(lowered);
        }

        let mut data_by_name: HashMap<String, DataId> = HashMap::default();
        let mut foreigns = Vec::with_capacity(program.foreigns.len());
        let mut foreign_sigs = Vec::with_capacity(program.foreigns.len());

        let referenced = program.referenced_foreigns();

        for (foreign, referenced) in program.foreigns.iter().zip(referenced) {
            let symbol = foreign.symbol.as_str();

            if !referenced {
                foreigns.push(ForeignSym::Unreferenced);
                foreign_sigs.push(None);

                continue;
            }

            if let Some(name) = symbol.strip_prefix("llvm.") {
                foreigns.push(ForeignSym::Llvm {
                    name: name.to_string(),
                    op: jaic::ir::LlvmIntrinsic::parse(symbol),
                });
                foreign_sigs.push(None);

                continue;
            }

            if foreign.is_data {
                // The toolchain says which libraries are DLLs.
                let dll = foreign
                    .library
                    .and_then(|l| program.libraries.get(l))
                    .is_some_and(|l| target.toolchain().imports_data(&l.name, l.system));
                let name = if dll {
                    format!("__imp_{symbol}")
                } else {
                    symbol.to_string()
                };
                let id = if let Some(&id) = data_by_name.get(&name) {
                    id
                } else {
                    let id = module
                        .declare_data(&name, Linkage::Import, !dll, false)
                        .map_err(err)?;

                    if keep_code.is_some() {
                        idents.data(id, Ident::ForeignData(name.clone()));
                    }

                    data_by_name.insert(name, id);
                    id
                };

                foreigns.push(if dll {
                    ForeignSym::DllData(id)
                } else {
                    ForeignSym::Data(id)
                });
                foreign_sigs.push(None);

                continue;
            }

            // A runtime may export a function under another name (`Toolchain::renames`).
            let name = target.toolchain().rename(symbol).unwrap_or(symbol);
            let lowered = if foreign.sig.c_varargs {
                None
            } else {
                Some(lower(&foreign.sig).map_err(|e| e.at(|| format!("calling '{symbol}'")))?)
            };
            // A `#program_export` of the same name is what the linker would bind the reference
            // to: the declaration merges into it.
            let id = if let Some(&id) = by_name.get(name) {
                id
            } else {
                let id = module
                    .declare_function(name, Linkage::Import, &declared)
                    .map_err(err)?;

                by_name.insert(name.to_string(), id);
                id
            };

            if keep_code.is_some() {
                idents.func(id, Ident::ForeignFunc(name.to_string()));
            }

            foreigns.push(ForeignSym::Func(id));
            foreign_sigs.push(lowered);
        }

        let mut helpers = HashMap::default();

        for helper in helpers_used(program, arch) {
            let name = helper.name();
            let id = if let Some(&id) = by_name.get(&*name) {
                id
            } else {
                let linkage = if helper.is_local() {
                    Linkage::Local
                } else {
                    Linkage::Import
                };
                let id = module
                    .declare_function(&name, linkage, &helper.signature(call_conv))
                    .map_err(err)?;

                by_name.insert(name.to_string(), id);
                id
            };

            if keep_code.is_some() {
                idents.func(id, Ident::Helper(name.to_string()));
            }

            helpers.insert(helper, id);
        }

        let mut offsets = vec![None; program.globals.len()];
        let described: jaic::fxhash::HashSet<usize> = program
            .debug_globals
            .iter()
            .map(|g| g.global.0 as usize)
            .collect();
        // The shared objects are made at their size, with room for each constant's alignment:
        // growing one by doubling would hold up to twice the constants.
        let mut room: usize = program
            .globals
            .iter()
            .enumerate()
            .filter(|&(i, g)| mergeable(g) && !described.contains(&i))
            .map(|(_, g)| g.init.len() + g.align.max(1) as usize - 1)
            .sum();
        // Equal objects: the section they are appended to grows by doubling, so a small one
        // after a large one would hold up to the large one's size again.
        let limit = room.div_ceil(room.div_ceil(SHARED_LIMIT).max(1));
        let mut shared: Vec<DataId> = Vec::new();
        let mut merged: Vec<Vec<u8>> = Vec::new();

        // By global number; one that output leaves out is never declared nor referred to.
        let order = program.output_globals();
        let mut globals = vec![omitted(); program.globals.len()];

        for &i in &order {
            let g = &program.globals[i];

            if mergeable(g) && !described.contains(&i) {
                let align = g.align.max(1) as usize;
                let fits = merged
                    .last()
                    .is_some_and(|m| m.len().next_multiple_of(align) + g.init.len() <= limit);

                // A constant that would end past the limit starts the next object, so no offset
                // in one reaches it.
                if !fits {
                    let name = match shared.len() {
                        0 => "jaic.constants".to_string(),
                        n => format!("jaic.constants.{n}"),
                    };

                    shared.push(
                        module
                            .declare_data(&name, Linkage::Local, false, false)
                            .map_err(err)?,
                    );
                    merged.push(Vec::with_capacity(room.min(limit.max(g.init.len()))));
                }

                let bytes = merged.last_mut().expect("an object was just made");

                bytes.resize(bytes.len().next_multiple_of(align), 0);
                offsets[i] = u32::try_from(bytes.len()).ok();

                if offsets[i].is_some() {
                    room = room.saturating_sub(g.init.len() + align - 1);
                    bytes.extend_from_slice(&g.init);
                    globals[i] = *shared.last().expect("an object was just made");

                    continue;
                }
            }

            let (name, linkage) = match &g.export {
                Some(name) => (name.clone(), Linkage::Export),
                // A variable in a named section is the linker script's to place or drop: it
                // stays visible.
                None if g.section.is_some() => (program.global_symbol(i), Linkage::Export),
                None => (program.global_symbol(i), Linkage::Local),
            };
            let id = module
                .declare_data(&name, linkage, !g.read_only, false)
                .map_err(err)?;

            globals[i] = id;
        }

        let mut check_files = vec![None; program.file_paths.len()];

        for func in by_key.iter().filter_map(|&i| program.funcs[i].as_ref()) {
            let locs = func
                .blocks
                .iter()
                .flat_map(|b| &b.insts)
                .filter_map(|i| match i {
                    jaic::ir::Inst::Loc {
                        file, ..
                    } => Some(*file),
                    _ => None,
                });

            for file in std::iter::once(func.source_file).chain(locs) {
                if let Some(slot @ None) = check_files.get_mut(file as usize) {
                    let id = module.declare_anonymous_data(false, false).map_err(err)?;

                    if keep_code.is_some() {
                        idents.data(
                            id,
                            Ident::CheckFile(program.file_paths[file as usize].clone()),
                        );
                    }

                    *slot = Some(id);
                }
            }
        }

        let decls = module.declarations();
        let local_funcs = decls
            .get_functions()
            .map(|(_, d)| d.linkage.is_final())
            .collect();

        Ok(Symbols {
            call_conv,
            funcs,
            func_sigs,
            foreigns,
            foreign_sigs,
            globals,
            offsets,
            shared,
            merged: std::sync::Mutex::new(merged),
            helpers,
            check_files,
            local_funcs,
            global_keys: if keep_code.is_some() {
                program.global_keys.clone()
            } else {
                Vec::new()
            },
            idents,
            coff: target.os == jaic::target::TargetOs::Windows,
        })
    }

    /// Gives each internal function the symbol name `Program::func_symbol` says, in the object
    /// the module made.
    pub(crate) fn name_internal(
        &self,
        product: &mut cranelift_object::ObjectProduct,
        program: &Program,
    ) {
        for (i, id) in self.funcs.iter().enumerate() {
            let (Some(id), Some(func)) = (id, program.funcs[i].as_ref()) else {
                continue;
            };

            if func.linkage == IrLinkage::Internal {
                product.object.symbol_mut(product.function_symbol(*id)).name =
                    program.func_symbol(i).into_bytes();
            }
        }
    }

    /// Frees the signatures lowering read, once every function is compiled.
    pub(crate) fn release_signatures(&mut self) {
        self.func_sigs = Vec::new();
        self.foreign_sigs = Vec::new();
    }

    /// Makes a relocation that names a program global (`function::GLOBAL_NAMESPACE`) one against
    /// the data object the global lives in, with the global's place in a shared object added to
    /// its addend. The addend is the only thing that depends on the other constants.
    pub(crate) fn place_global(&self, reloc: &mut cranelift_module::ModuleReloc) {
        if let cranelift_module::ModuleRelocTarget::User {
            namespace: super::function::GLOBAL_NAMESPACE,
            index,
        } = reloc.name
        {
            let global = index as usize;

            reloc.name =
                cranelift_module::ModuleRelocTarget::user(1, self.globals[global].as_u32());
            reloc.addend += i64::from(self.offsets[global].unwrap_or(0));
        }
    }

    /// Whether function `id` is defined in this object.
    pub(crate) fn is_local(&self, id: FuncId) -> bool {
        self.coff || self.local_funcs[id.as_u32() as usize]
    }

    /// What the pointer in a global at `reloc` is, or why this backend cannot write it. Both
    /// [`Symbols::check_data`] and [`Symbols::define_data`] ask, so what the first accepts the
    /// second writes.
    fn reloc_target(
        &self,
        program: &Program,
        g: &jaic::ir::Global,
        reloc: &jaic::ir::Reloc,
    ) -> R<RelocTo> {
        let func = |id: FuncId| {
            if reloc.addend != 0 {
                return Err(unsupported(
                    "an offset from a procedure's address in a global",
                ));
            }

            Ok(RelocTo::Func(id))
        };
        let data = |id: DataId, base: i64| RelocTo::Data(id, reloc.addend + base);

        match reloc.target {
            RelocTarget::Global(id) => Ok(data(
                self.globals[id.0 as usize],
                i64::from(self.offsets[id.0 as usize].unwrap_or(0)),
            )),
            RelocTarget::Func(id) => match self.funcs[id.0 as usize] {
                Some(f) => func(f),
                None => Err(format!(
                    "global '{}' refers to '{}', which was never lowered",
                    g.name, program.func_names[id.0 as usize]
                )
                .into()),
            },
            RelocTarget::Foreign(id) => match &self.foreigns[id.0 as usize] {
                ForeignSym::Func(f) => func(*f),
                ForeignSym::Data(id) => Ok(data(*id, 0)),
                ForeignSym::DllData(_) => Err(unsupported(format!(
                    "the address of the DLL variable `{}` in a global",
                    program.foreigns[id.0 as usize].symbol
                ))),
                ForeignSym::Llvm {
                    name, ..
                } => Err(unsupported(format!(
                    "the address of the intrinsic `llvm.{name}`"
                ))),
                ForeignSym::Unreferenced => Err(unreferenced(program, id)),
            },
        }
    }

    /// Finds what [`Symbols::define_data`] would reject as unsupported, before any function is
    /// compiled and before anything of the program is freed, so another backend can write it.
    pub(crate) fn check_data(&self, program: &Program) -> R<()> {
        for g in &program.globals {
            for reloc in &g.relocs {
                self.reloc_target(program, g, reloc)?;
            }
        }

        Ok(())
    }

    /// Give every program global and source file name its contents. A global's bytes and
    /// relocations are taken from the program as they are defined, so the object is the only
    /// holder of them.
    pub(crate) fn define_data(
        &self,
        module: &mut ObjectModule,
        program: &mut Program,
        macho: bool,
    ) -> R<()> {
        for i in program.output_globals() {
            if self.offsets[i].is_some() {
                // Its bytes are in the shared object.
                program.globals[i].init = Vec::new();

                continue;
            }

            let mut d = DataDescription::new();
            let g = &program.globals[i];
            let size = g.size.max(g.init.len() as u64).max(1) as usize;

            if g.relocs.is_empty() && g.init.iter().all(|&b| b == 0) {
                d.define_zeroinit(size);
            } else {
                let mut bytes = std::mem::take(&mut program.globals[i].init);

                bytes.resize(size, 0);
                d.define(bytes.into_boxed_slice());
            }

            let g = &program.globals[i];

            for reloc in &g.relocs {
                let offset = u32::try_from(reloc.offset)
                    .map_err(|_| format!("global '{}' is too large", g.name))?;

                match self.reloc_target(program, g, reloc)? {
                    RelocTo::Func(id) => {
                        let f = d.import_function(ModuleRelocTarget::user(0, id.as_u32()));

                        d.write_function_addr(offset, f);
                    }
                    RelocTo::Data(id, addend) => {
                        let gv = d.import_global_value(ModuleRelocTarget::user(1, id.as_u32()));

                        d.write_data_addr(offset, gv, addend);
                    }
                }
            }

            d.set_align(g.align.max(1));

            if let Some(section) = &g.section {
                // Mach-O names `segment,section`; ELF only the section.
                let (segment, name) = if macho {
                    section.split_once(',').unwrap_or(("__DATA", section))
                } else {
                    ("", section.as_str())
                };

                d.set_segment_section(segment, name, 0);
            }

            module
                .define_data(self.globals[i], &d)
                .map_err(|e| format!("global '{}': {e}", g.name))?;
            program.globals[i].init = Vec::new();
            program.globals[i].relocs = Vec::new();
        }

        for (file, id) in self.check_files.iter().enumerate() {
            let Some(id) = *id else {
                continue;
            };
            let path = program
                .file_paths
                .get(file)
                .map_or_default(|p| jaic::display_path(std::path::Path::new(p)));
            let mut bytes = path.into_bytes();

            bytes.push(0);
            let mut d = DataDescription::new();

            d.define(bytes.into_boxed_slice());
            module.define_data(id, &d).map_err(|e| e.to_string())?;
        }

        // Last: the object grows its section by doubling when something is appended after the
        // largest constant, which would hold up to the size of the constants again.
        let merged = std::mem::take(
            &mut *self
                .merged
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );

        for (&shared, bytes) in self.shared.iter().zip(merged) {
            let mut d = DataDescription::new();

            d.define(bytes.into_boxed_slice());
            d.set_align(MERGED_ALIGN);
            module
                .define_data(shared, &d)
                .map_err(|e| format!("the constants: {e}"))?;
        }

        Ok(())
    }
}

/// What a pointer in a global's bytes points at.
enum RelocTo {
    Func(FuncId),
    /// A data object and the offset from it.
    Data(DataId, i64),
}

/// The alignment of the objects that hold the constants.
const MERGED_ALIGN: u64 = 16;

/// The most a shared object of constants holds, unless one constant is larger and has an object
/// of its own. A reference to a constant is the object plus its offset, and arm64 macOS keeps
/// that addend in 24 signed bits (8 MiB): past it the linker reads an address 16 MiB off.
const SHARED_LIMIT: usize = 6 << 20;

/// Whether `g` is a constant nothing names: bytes read only, with no pointers in them, no export
/// and no section. Such globals (string literals, mostly) share one data object, so a program
/// with a hundred thousand of them does not carry a symbol for each.
fn mergeable(g: &jaic::ir::Global) -> bool {
    g.read_only
        && g.relocs.is_empty()
        && g.export.is_none()
        && g.section.is_none()
        && g.align <= MERGED_ALIGN
        && !g.init.is_empty()
        && g.size == g.init.len() as u64
}

/// The helpers some function's lowering calls, so that only those are declared: an undefined
/// symbol nothing refers to would still have to be found by the linker (`sin` is in `libm`).
/// Sorted by what each helper is, not by the function that first called it, so the declarations
/// do not follow the order the program numbered its functions in.
fn helpers_used(program: &Program, arch: Arch) -> Vec<Helper> {
    use jaic::ir::{Inst, Intrinsic, Ty};
    let mut used = Vec::new();
    let mut add = |h: Helper| {
        if !used.contains(&h) {
            used.push(h);
        }
    };

    for func in program.funcs.iter().flatten() {
        if func.null_checks {
            add(Helper::NullFail);
        }

        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Inst::Call(call) = inst
                && arch == Arch::X86_64
                && callee_is_variadic(program, &call.callee)
            {
                add(Helper::VariadicCall);
            }

            let Inst::Intrinsic(call) = inst else {
                continue;
            };
            let f32 = call
                .args
                .first()
                .is_some_and(|a| func.vals[a.0 as usize] == Ty::F32);

            match call.op {
                Intrinsic::Memcmp => add(Helper::Memcmp),
                Intrinsic::FiberSwitch => add(Helper::FiberSwitch),
                Intrinsic::FiberInit => add(Helper::FiberPrepare),
                Intrinsic::CompilerWrite => add(Helper::Write),
                Intrinsic::Sin => add(if f32 {
                    Helper::Sinf
                } else {
                    Helper::Sin
                }),
                Intrinsic::Cos => add(if f32 {
                    Helper::Cosf
                } else {
                    Helper::Cos
                }),
                Intrinsic::Round => add(if f32 {
                    Helper::Roundf
                } else {
                    Helper::Round
                }),
                Intrinsic::CycleCounter => add(Helper::CycleCounter),
                Intrinsic::Pause => add(Helper::Pause),
                Intrinsic::CpuId if arch.is_x86_64() => add(Helper::CpuId),
                Intrinsic::X86Xgetbv if arch.is_x86_64() => add(Helper::Xgetbv),
                Intrinsic::X86Timestamp {
                    aux,
                } if arch.is_x86_64() => add(if aux {
                    Helper::Rdtscp
                } else {
                    Helper::CycleCounter
                }),
                Intrinsic::X86Random {
                    seed,
                    width,
                } if arch.is_x86_64() => add(Helper::Random {
                    seed,
                    bits: match width {
                        Ty::I16 => 16,
                        Ty::I32 => 32,
                        _ => 64,
                    },
                }),
                Intrinsic::X86Fence(kind) if arch.is_x86_64() => add(Helper::Fence(kind)),
                Intrinsic::X86Pause if arch.is_x86_64() => add(Helper::Pause),
                Intrinsic::X86Prefetch(hint) if arch.is_x86_64() => add(Helper::Prefetch(hint)),
                Intrinsic::X86Sha(op, named)
                    if arch.is_x86_64() && (named || has_feature(func, op.feature())) =>
                {
                    add(Helper::Sha(op));
                }
                Intrinsic::ArmSha(op) if arch.is_aarch64() && has_feature(func, op.feature()) => {
                    add(Helper::ArmSha(op));
                }
                Intrinsic::Syscall if arch.is_x86_64() => add(Helper::Syscall),
                Intrinsic::X86Inst(op, ty) if arch.is_x86_64() => add(Helper::X86Inst(op, ty)),
                Intrinsic::WideInt(..) => {
                    for &helper in super::wide_int::helpers(call.op, arch) {
                        add(helper);
                    }
                }
                _ => {}
            }
        }
    }

    used.sort_by_cached_key(|h| format!("{h:?}"));
    used
}

/// Whether `func` may use the instructions of the target feature `name`: its `#target_features`
/// name it, the last mention deciding. `sha3` includes `sha2`.
pub(crate) fn has_feature(func: &jaic::ir::Func, name: &str) -> bool {
    let mentions = |wanted: &str| {
        func.target_features.as_deref().and_then(|list| {
            list.split(',')
                .map(str::trim)
                .rfind(|f| f.trim_start_matches(['+', '-']) == wanted)
                .map(|f| !f.starts_with('-'))
        })
    };

    match mentions(name) {
        Some(on) => on,
        None => name == "sha2" && mentions("sha3") == Some(true),
    }
}

/// Whether a call to `callee` is a C-variadic one.
/// A reference to a foreign symbol that `Program::referenced_foreigns` missed: a fault, since the
/// symbol was never declared.
pub(crate) fn unreferenced(program: &Program, id: jaic::ir::ForeignId) -> Error {
    format!(
        "'{}' is referenced but was not declared",
        program.foreigns[id.0 as usize].symbol
    )
    .into()
}

pub(crate) fn callee_is_variadic(program: &Program, callee: &jaic::ir::Callee) -> bool {
    match callee {
        jaic::ir::Callee::Foreign(id) => program.foreigns[id.0 as usize].sig.c_varargs,
        jaic::ir::Callee::Indirect(_, sig) => sig.c_varargs,
        jaic::ir::Callee::Func(_) => false,
    }
}
