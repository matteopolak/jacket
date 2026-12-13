//! Module-level symbols: the program's functions, foreign symbols, globals and the C library
//! helpers lowering calls, declared before any function is compiled.
use std::borrow::Cow;

use cranelift_codegen::ir;
use cranelift_codegen::isa::CallConv;
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, ModuleRelocTarget};
use cranelift_object::ObjectModule;
use jaic::abi::Arch;
use jaic::fxhash::HashMap;
use jaic::ir::{Linkage as IrLinkage, Program, RelocTarget, X86Fence, X86Prefetch};
use jaic::target::Target;

use super::abi::{Lowered, lower_sig};
use super::{Error, R, unsupported};

/// What a foreign symbol is to the code that uses it.
pub(crate) enum ForeignSym {
    Func(FuncId),
    Data(DataId),
    /// Data a Windows DLL exports: `__imp_<name>`, the import address table entry that holds
    /// its address (import libraries define no `<name>` for data).
    DllData(DataId),
    /// `#intrinsic "llvm.<name>"`: lowered as the operation it names (`intrinsics::llvm`).
    Llvm(String),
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
    fn name(self) -> &'static str {
        match self {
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
        }
    }

    /// The machine code of a helper defined in the program as bytes: instructions Cranelift
    /// has no operation for.
    pub(crate) fn machine_code(self, arch: Arch) -> Option<Cow<'static, [u8]>> {
        const AARCH64_CYCLES: [u8; 8] = [
            0x40, 0xe0, 0x3b, 0xd5, // mrs x0, cntvct_el0
            0xc0, 0x03, 0x5f, 0xd6, // ret
        ];

        const AARCH64_YIELD: [u8; 8] = [
            0x3f, 0x20, 0x03, 0xd5, // yield
            0xc0, 0x03, 0x5f, 0xd6, // ret
        ];

        const X64_CYCLES: [u8; 10] = [
            0x0f, 0x31, // rdtsc
            0x48, 0xc1, 0xe2, 0x20, // shl rdx, 32
            0x48, 0x09, 0xd0, // or rax, rdx
            0xc3, // ret
        ];

        const X64_PAUSE: [u8; 3] = [0xf3, 0x90, 0xc3]; // pause; ret

        const X64_CPUID: [u8; 27] = [
            0x53, // push rbx
            0x89, 0xf8, // mov eax, edi
            0x89, 0xf1, // mov ecx, esi
            0x49, 0x89, 0xd0, // mov r8, rdx
            0x0f, 0xa2, // cpuid
            0x41, 0x89, 0x00, // mov [r8], eax
            0x41, 0x89, 0x58, 0x04, // mov [r8 + 4], ebx
            0x41, 0x89, 0x48, 0x08, // mov [r8 + 8], ecx
            0x41, 0x89, 0x50, 0x0c, // mov [r8 + 12], edx
            0x5b, // pop rbx
            0xc3, // ret
        ];

        const X64_XGETBV: [u8; 11] = [
            0x89, 0xf9, // mov ecx, edi
            0x0f, 0x01, 0xd0, // xgetbv
            0x89, 0x16, // mov [rsi], edx
            0x89, 0x46, 0x04, // mov [rsi + 4], eax
            0xc3, // ret
        ];

        // The Microsoft x64 versions: arguments in rcx, rdx, r8.
        const WIN64_CPUID: [u8; 24] = [
            0x53, // push rbx
            0x89, 0xc8, // mov eax, ecx
            0x89, 0xd1, // mov ecx, edx
            0x0f, 0xa2, // cpuid
            0x41, 0x89, 0x00, // mov [r8], eax
            0x41, 0x89, 0x58, 0x04, // mov [r8 + 4], ebx
            0x41, 0x89, 0x48, 0x08, // mov [r8 + 8], ecx
            0x41, 0x89, 0x50, 0x0c, // mov [r8 + 12], edx
            0x5b, // pop rbx
            0xc3, // ret
        ];

        const WIN64_XGETBV: [u8; 14] = [
            0x49, 0x89, 0xd0, // mov r8, rdx
            0x0f, 0x01, 0xd0, // xgetbv
            0x41, 0x89, 0x10, // mov [r8], edx
            0x41, 0x89, 0x40, 0x04, // mov [r8 + 4], eax
            0xc3, // ret
        ];

        const X64_VARIADIC_CALL: [u8; 8] = [
            0xb8, 8, 0, 0, 0, // mov eax, 8
            0x41, 0xff, 0xe7, // jmp r15
        ];

        use jaic::fiber::code;

        let aarch64 = arch.is_aarch64();
        let win64 = arch == Arch::Win64;

        match self {
            Helper::CycleCounter if aarch64 => Some(Cow::Borrowed(&AARCH64_CYCLES)),
            Helper::CycleCounter => Some(Cow::Borrowed(&X64_CYCLES)),
            Helper::Pause if aarch64 => Some(Cow::Borrowed(&AARCH64_YIELD)),
            Helper::Pause => Some(Cow::Borrowed(&X64_PAUSE)),
            Helper::CpuId if win64 => Some(Cow::Borrowed(&WIN64_CPUID)),
            Helper::CpuId if !aarch64 => Some(Cow::Borrowed(&X64_CPUID)),
            Helper::Xgetbv if win64 => Some(Cow::Borrowed(&WIN64_XGETBV)),
            Helper::Xgetbv if !aarch64 => Some(Cow::Borrowed(&X64_XGETBV)),
            // Only System V needs `%al` set (`Helper::VariadicCall`).
            Helper::Rdtscp
            | Helper::Fence(_)
            | Helper::Prefetch(_)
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
    /// is the Microsoft x64 convention (first argument in `rcx`, `rdi` and `rsi` kept) rather
    /// than System V (first argument in `rdi`).
    fn x86_code(self, win64: bool) -> Vec<u8> {
        // The ModRM `rm` field of the first argument register.
        let arg: u8 = if win64 {
            1
        } else {
            7
        };

        match self {
            // mov r8, <arg>; rdtscp; mov [r8], ecx; shl rdx, 32; or rax, rdx; ret
            Helper::Rdtscp => vec![
                0x49,
                0x89,
                0xc0 | arg << 3,
                0x0f,
                0x01,
                0xf9,
                0x41,
                0x89,
                0x08,
                0x48,
                0xc1,
                0xe2,
                0x20,
                0x48,
                0x09,
                0xd0,
                0xc3,
            ],
            // lfence, sfence or mfence; ret
            Helper::Fence(kind) => vec![
                0x0f,
                0xae,
                match kind {
                    X86Fence::Load => 0xe8,
                    X86Fence::Store => 0xf8,
                    X86Fence::Full => 0xf0,
                },
                0xc3,
            ],
            // prefetch<hint> [<arg>]; ret
            Helper::Prefetch(hint) => vec![
                0x0f,
                0x18,
                arg | (match hint {
                    X86Prefetch::NonTemporal => 0,
                    X86Prefetch::T0 => 1,
                    X86Prefetch::T1 => 2,
                    X86Prefetch::T2 => 3,
                } << 3),
                0xc3,
            ],
            // rdrand/rdseed eax (with the operand size prefix); setc dl; mov [<arg>], dl; ret
            Helper::Random {
                seed,
                bits,
            } => {
                let mut code = match bits {
                    16 => vec![0x66],
                    64 => vec![0x48],
                    _ => vec![],
                };

                code.extend([
                    0x0f,
                    0xc7,
                    if seed {
                        0xf8
                    } else {
                        0xf0
                    },
                    0x0f,
                    0x92,
                    0xc2,
                    0x88,
                    0x10 | arg,
                    0xc3,
                ]);
                code
            }
            // The words at <arg> are the number and the arguments of the kernel's convention
            // (rax; rdi, rsi, rdx, r10, r8, r9). The kernel keeps every register but rax, rcx
            // and r11; Microsoft x64 also wants rdi and rsi back.
            Helper::Syscall => {
                let mut code = Vec::new();

                if win64 {
                    code.extend([0x57, 0x56]); // push rdi; push rsi
                }

                code.extend([
                    0x49,
                    0x89,
                    0xc3 | arg << 3, // mov r11, <arg>
                    0x49,
                    0x8b,
                    0x7b,
                    0x08, // mov rdi, [r11 + 8]
                    0x49,
                    0x8b,
                    0x73,
                    0x10, // mov rsi, [r11 + 16]
                    0x49,
                    0x8b,
                    0x53,
                    0x18, // mov rdx, [r11 + 24]
                    0x4d,
                    0x8b,
                    0x53,
                    0x20, // mov r10, [r11 + 32]
                    0x4d,
                    0x8b,
                    0x43,
                    0x28, // mov r8, [r11 + 40]
                    0x4d,
                    0x8b,
                    0x4b,
                    0x30, // mov r9, [r11 + 48]
                    0x49,
                    0x8b,
                    0x03, // mov rax, [r11]
                    0x0f,
                    0x05, // syscall
                ]);

                if win64 {
                    code.extend([0x5e, 0x5f]); // pop rsi; pop rdi
                }

                code.push(0xc3);
                code
            }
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
            Helper::Fence(_) => (&[], &[]),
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
    pub(crate) globals: Vec<DataId>,
    pub(crate) helpers: HashMap<Helper, FuncId>,
    /// The path of each source file code is located in, as failed checks print it: a C string.
    pub(crate) check_files: Vec<Option<DataId>>,
    /// Whether the function or data id is defined in this module (a direct, PC-relative
    /// reference) rather than imported.
    local_funcs: Vec<bool>,
    /// COFF: every reference is PC-relative, since the linker resolves an imported function
    /// to a thunk in the image and imported data is reached through `__imp_` (`DllData`).
    pub(crate) coff: bool,
}

impl Symbols {
    pub(crate) fn declare(
        module: &mut ObjectModule,
        program: &Program,
        target: Target,
    ) -> R<Symbols> {
        let call_conv = module.isa().default_call_conv();
        let arch = super::isa::arch(target)?;
        let layout = target.data_layout();
        let apple = target.is_apple();
        let lower = |sig: &jaic::ir::Sig| lower_sig(sig, arch, apple, call_conv, &layout);
        let err = |e: cranelift_module::ModuleError| e.to_string();
        let mut by_name: HashMap<String, FuncId> = HashMap::default();
        let mut funcs = Vec::with_capacity(program.funcs.len());
        let mut func_sigs = Vec::with_capacity(program.funcs.len());

        for (i, func) in program.funcs.iter().enumerate() {
            let Some(func) = func else {
                funcs.push(None);
                func_sigs.push(None);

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
            let (name, linkage) = match &func.linkage {
                IrLinkage::Export(name) => (name.clone(), Linkage::Export),
                IrLinkage::Internal => (format!("{}.{i}", func.name), Linkage::Local),
            };
            let id = if let Some(&id) = by_name.get(&name) {
                id
            } else {
                let id = module
                    .declare_function(&name, linkage, &lowered.sig)
                    .map_err(err)?;

                by_name.insert(name, id);
                id
            };

            funcs.push(Some(id));
            func_sigs.push(Some(lowered));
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
                foreigns.push(ForeignSym::Llvm(name.to_string()));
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
                let sig = match &lowered {
                    Some(l) => l.sig.clone(),
                    None => ir::Signature::new(call_conv),
                };
                let id = module
                    .declare_function(name, Linkage::Import, &sig)
                    .map_err(err)?;

                by_name.insert(name.to_string(), id);
                id
            };

            foreigns.push(ForeignSym::Func(id));
            foreign_sigs.push(lowered);
        }

        let mut helpers = HashMap::default();

        for helper in helpers_used(program, arch) {
            let name = helper.name();
            let id = if let Some(&id) = by_name.get(name) {
                id
            } else {
                let linkage = if helper.is_local() {
                    Linkage::Local
                } else {
                    Linkage::Import
                };
                let id = module
                    .declare_function(name, linkage, &helper.signature(call_conv))
                    .map_err(err)?;

                by_name.insert(name.to_string(), id);
                id
            };

            helpers.insert(helper, id);
        }

        let mut globals = Vec::with_capacity(program.globals.len());

        for (i, g) in program.globals.iter().enumerate() {
            let (name, linkage) = match &g.export {
                Some(name) => (name.clone(), Linkage::Export),
                // A variable in a named section is the linker script's to place or drop: it
                // stays visible.
                None if g.section.is_some() => (format!("{}.g{i}", g.name), Linkage::Export),
                None => (format!("{}.g{i}", g.name), Linkage::Local),
            };
            let id = module
                .declare_data(&name, linkage, !g.read_only, false)
                .map_err(err)?;

            globals.push(id);
        }

        let mut check_files = vec![None; program.file_paths.len()];

        for func in program.funcs.iter().flatten() {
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
                    *slot = Some(module.declare_anonymous_data(false, false).map_err(err)?);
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
            helpers,
            check_files,
            local_funcs,
            coff: target.os == jaic::target::TargetOs::Windows,
        })
    }

    /// Whether function `id` is defined in this object.
    pub(crate) fn is_local(&self, id: FuncId) -> bool {
        self.coff || self.local_funcs[id.as_u32() as usize]
    }

    /// Give every program global and source file name its contents.
    pub(crate) fn define_data(
        &self,
        module: &mut ObjectModule,
        program: &Program,
        macho: bool,
    ) -> R<()> {
        for (i, g) in program.globals.iter().enumerate() {
            let mut d = DataDescription::new();
            let size = g.size.max(g.init.len() as u64).max(1) as usize;

            if g.relocs.is_empty() && g.init.iter().all(|&b| b == 0) {
                d.define_zeroinit(size);
            } else {
                let mut bytes = g.init.clone();

                bytes.resize(size, 0);
                d.define(bytes.into_boxed_slice());
            }

            for reloc in &g.relocs {
                let offset = u32::try_from(reloc.offset)
                    .map_err(|_| format!("global '{}' is too large", g.name))?;
                let func = |d: &mut DataDescription, id: FuncId| {
                    if reloc.addend != 0 {
                        return Err(unsupported(
                            "an offset from a procedure's address in a global",
                        ));
                    }

                    let f = d.import_function(ModuleRelocTarget::user(0, id.as_u32()));

                    d.write_function_addr(offset, f);
                    Ok(())
                };
                let data = |d: &mut DataDescription, id: DataId| {
                    let gv = d.import_global_value(ModuleRelocTarget::user(1, id.as_u32()));

                    d.write_data_addr(offset, gv, reloc.addend);
                };

                match reloc.target {
                    RelocTarget::Global(id) => data(&mut d, self.globals[id.0 as usize]),
                    RelocTarget::Func(id) => match self.funcs[id.0 as usize] {
                        Some(f) => func(&mut d, f)?,
                        None => {
                            return Err(format!(
                                "global '{}' refers to '{}', which was never lowered",
                                g.name, program.func_names[id.0 as usize]
                            )
                            .into());
                        }
                    },
                    RelocTarget::Foreign(id) => match &self.foreigns[id.0 as usize] {
                        ForeignSym::Func(f) => func(&mut d, *f)?,
                        ForeignSym::Data(id) => data(&mut d, *id),
                        ForeignSym::DllData(_) => {
                            return Err(unsupported(format!(
                                "the address of the DLL variable `{}` in a global",
                                program.foreigns[id.0 as usize].symbol
                            )));
                        }
                        ForeignSym::Llvm(name) => {
                            return Err(unsupported(format!(
                                "the address of the intrinsic `llvm.{name}`"
                            )));
                        }
                        ForeignSym::Unreferenced => return Err(unreferenced(program, id)),
                    },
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
        }

        for (file, id) in self.check_files.iter().enumerate() {
            let Some(id) = *id else {
                continue;
            };
            let path = program
                .file_paths
                .get(file)
                .map(|p| jaic::display_path(std::path::Path::new(p)))
                .unwrap_or_default();
            let mut bytes = path.into_bytes();

            bytes.push(0);
            let mut d = DataDescription::new();

            d.define(bytes.into_boxed_slice());
            module.define_data(id, &d).map_err(|e| e.to_string())?;
        }

        Ok(())
    }
}

/// The helpers some function's lowering calls, so that only those are declared: an undefined
/// symbol nothing refers to would still have to be found by the linker (`sin` is in `libm`).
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
                Intrinsic::Syscall if arch.is_x86_64() => add(Helper::Syscall),
                Intrinsic::WideInt(..) => {
                    for &helper in super::wide_int::helpers(call.op, arch) {
                        add(helper);
                    }
                }
                _ => {}
            }
        }
    }

    used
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
