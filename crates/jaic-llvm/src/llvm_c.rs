//! The crate's LLVM-C calls: the only code here that is `unsafe`, beside inkwell's safe API.
//!
//! inkwell does not cover everything lowering needs (debug-info builders, module splitting,
//! command-line options, optional backends, raw GEPs), so those calls live here behind safe
//! functions. Anything that takes an `LLVMValueRef`, `LLVMModuleRef`, `LLVMMetadataRef` or
//! `LLVMDIBuilderRef` requires a handle that is live: it came from LLVM and its owner (the
//! module, context or `DIBuilder`) has not been dropped or disposed, and no other thread is
//! changing the same module. Every function states anything more it needs.
//!
//! The functions run foreign code, so tests that reach them cannot run under Miri.
//!
//! New raw LLVM calls go here, with a `// SAFETY:` comment on each `unsafe` block; the rest of
//! the crate denies `unsafe_code`.
#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

pub(crate) mod debuginfo;
mod loaded_file;
pub(crate) mod modules;

use inkwell::builder::{Builder, BuilderError};
use inkwell::context::{AsContextRef, Context};
use inkwell::module::Module;
use inkwell::targets::TargetMachine;
use inkwell::types::{ArrayType, AsTypeRef, IntType};
use inkwell::values::{AsValueRef, FunctionValue, IntValue, PointerValue};

pub(crate) use self::loaded_file::shared_library;

/// Where the code of the LLVM this process calls is.
pub(crate) enum Llvm {
    /// Linked into the file that holds this crate.
    InThisFile,
    /// In this shared library.
    File(std::path::PathBuf),
    /// It cannot be told.
    Unknown,
}

/// The version of the LLVM that is loaded: major, minor and patch.
pub(crate) fn version() -> (u32, u32, u32) {
    let (mut major, mut minor, mut patch) = (0, 0, 0);

    // SAFETY: LLVM writes one number through each pointer.
    unsafe {
        inkwell::llvm_sys::core::LLVMGetVersion(&raw mut major, &raw mut minor, &raw mut patch);
    }
    (major, minor, patch)
}

/// An array of `count` elements of type `element`. inkwell's `array_type` takes a 32-bit count,
/// and a program's types and variables can be larger.
pub(crate) fn array_type(element: IntType<'_>, count: u64) -> ArrayType<'_> {
    // SAFETY: the element type is live, and so is the array type LLVM makes in its context.
    unsafe {
        ArrayType::new(inkwell::llvm_sys::core::LLVMArrayType2(
            element.as_type_ref(),
            count,
        ))
    }
}

/// Whether code generation for 32-bit x86 may need the register allocator of a level above `None`
/// for `module`: it has a 64-bit `atomicrmw` or `cmpxchg`, which become `cmpxchg8b` loops, or inline
/// assembly, whose operands the fast allocator places one at a time.
pub(crate) fn needs_spare_registers(module: &Module) -> bool {
    use inkwell::llvm_sys::LLVMTypeKind::LLVMIntegerTypeKind;
    use inkwell::llvm_sys::core;
    use inkwell::values::InstructionOpcode;

    let blocks = module
        .get_functions()
        .flat_map(FunctionValue::get_basic_block_iter);
    let mut instructions = blocks.flat_map(|block| {
        std::iter::successors(block.get_first_instruction(), |i| i.get_next_instruction())
    });

    instructions.any(|instruction| {
        let value = instruction.as_value_ref();

        match instruction.get_opcode() {
            // SAFETY: both instructions have the value they store as their second operand, and
            // every value has a type.
            InstructionOpcode::AtomicRMW | InstructionOpcode::AtomicCmpXchg => unsafe {
                let stored = core::LLVMTypeOf(core::LLVMGetOperand(value, 1));

                core::LLVMGetTypeKind(stored) == LLVMIntegerTypeKind
                    && core::LLVMGetIntTypeWidth(stored) == 64
            },
            // SAFETY: a call has a callee, and asking what it is only reads it.
            InstructionOpcode::Call => unsafe {
                !core::LLVMIsAInlineAsm(core::LLVMGetCalledValue(value)).is_null()
            },
            _ => false,
        }
    })
}

/// `base + offset` bytes: an `i8` GEP, which is plain pointer arithmetic.
pub(crate) fn byte_gep<'ctx>(
    builder: &Builder<'ctx>,
    ctx: &'ctx Context,
    base: PointerValue<'ctx>,
    offset: IntValue<'ctx>,
) -> Result<PointerValue<'ctx>, BuilderError> {
    // SAFETY: inkwell marks GEP construction unsafe because an index can leave the object; an
    // `i8` GEP without `inbounds` only computes an address and never faults or has undefined
    // behaviour by itself.
    unsafe { builder.build_gep(ctx.i8_type(), base, &[offset], "") }
}

/// `base + offset` bytes, as an `i8` GEP marked `inbounds`: the result stays inside the object
/// `base` points into (or one past its end), otherwise it is poison.
pub(crate) fn in_bounds_byte_gep<'ctx>(
    builder: &Builder<'ctx>,
    ctx: &'ctx Context,
    base: PointerValue<'ctx>,
    offset: IntValue<'ctx>,
) -> Result<PointerValue<'ctx>, BuilderError> {
    // SAFETY: building the instruction is always sound; the caller's `inbounds` promise is
    // what makes its result well defined, and the frontend only asks for it on an offset inside
    // a live allocation.
    unsafe { builder.build_in_bounds_gep(ctx.i8_type(), base, &[offset], "") }
}

/// Do not keep names on instructions, arguments and blocks: nothing reads them, and at `-O0`
/// uniquing and storing them was a visible share of lowering.
pub(crate) fn discard_value_names(context: &Context) {
    // SAFETY: `context` is live; the setting only affects values created afterwards.
    unsafe { inkwell::llvm_sys::core::LLVMContextSetDiscardValueNames(context.as_ctx_ref(), 1) };
}

/// Put a function or global in the section called `name`, as written. (inkwell's `set_section`
/// prepends a comma to a name without one when the host is macOS, which is for Mach-O sections
/// only.)
pub(crate) fn set_section_name(value: impl AsValueRef, name: &str) {
    let Ok(name) = std::ffi::CString::new(name) else {
        return;
    };

    // SAFETY: `value` is a live function or global of the module and `name` is a NUL-terminated
    // string that LLVM copies.
    unsafe { inkwell::llvm_sys::core::LLVMSetSection(value.as_value_ref(), name.as_ptr()) };
}

/// Adds `text` to the module's assembly (inkwell's `set_inline_assembly` replaces it).
pub(crate) fn append_module_asm(module: &Module<'_>, text: &str) {
    // SAFETY: the module is live and LLVM copies the text, whose length is passed.
    unsafe {
        inkwell::llvm_sys::core::LLVMAppendModuleInlineAsm(
            module.as_mut_ptr(),
            text.as_ptr().cast(),
            text.len(),
        );
    }
}

/// Sets LLVM's process-wide command-line options from `args`, the first being the program name.
///
/// Panics if an argument contains a NUL byte.
pub(crate) fn parse_command_line_options(args: &[&str]) {
    let args: Vec<std::ffi::CString> = args
        .iter()
        .map(|a| std::ffi::CString::new(*a).expect("no NUL in a command-line option"))
        .collect();
    let pointers: Vec<*const std::ffi::c_char> = args.iter().map(|a| a.as_ptr()).collect();

    // SAFETY: the strings outlive the call, which copies what it keeps.
    unsafe {
        inkwell::llvm_sys::support::LLVMParseCommandLineOptions(
            pointers.len() as i32,
            pointers.as_ptr(),
            std::ptr::null(),
        );
    }
}

/// Select instructions at -O0 with `FastISel` instead of `GlobalISel`.
///
/// LLVM turns `GlobalISel` on by default for unoptimized `AArch64` code, and it is the slowest
/// part of an unoptimized build there (about a third of codegen time, about 20% of the whole
/// build); `FastISel` is the default on x86-64 and produces code of the same quality at -O0.
/// `FastISel` hands any instruction it cannot select to `SelectionDAG`, so nothing is rejected.
pub(crate) fn use_fast_isel(machine: &TargetMachine) {
    use inkwell::llvm_sys::target_machine as tm;
    // SAFETY: `machine` owns a live target machine for the whole call.
    unsafe {
        tm::LLVMSetTargetMachineGlobalISel(machine.as_mut_ptr(), 0);
        tm::LLVMSetTargetMachineFastISel(machine.as_mut_ptr(), 1);
    }
}

/// Declares and calls LLVM's C initializers of one backend the bindings do not register: each
/// is only linked when the LLVM jaic links against was built with it (`build.rs` sets the
/// `llvm_backend` cfg from `llvm-config --targets-built`).
#[cfg(any(
    llvm_backend = "systemz",
    llvm_backend = "powerpc",
    llvm_backend = "avr"
))]
macro_rules! register_backend {
    ($($init:ident),+ $(,)?) => {{
        unsafe extern "C" {
            $(fn $init();)+
        }
        // SAFETY: each takes no arguments and only fills LLVM's target registry; the caller
        // holds the `Once` that serializes registration.
        unsafe {
            $($init();)+
        }
    }};
}

/// Registers the backends that some LLVM builds leave out, those this one has. Call it once,
/// from the `Once` that registers targets.
pub(crate) fn initialize_optional_backends() {
    #[cfg(llvm_backend = "systemz")]
    register_backend!(
        LLVMInitializeSystemZTargetInfo,
        LLVMInitializeSystemZTarget,
        LLVMInitializeSystemZTargetMC,
        LLVMInitializeSystemZAsmPrinter,
        LLVMInitializeSystemZAsmParser,
    );
    #[cfg(llvm_backend = "powerpc")]
    register_backend!(
        LLVMInitializePowerPCTargetInfo,
        LLVMInitializePowerPCTarget,
        LLVMInitializePowerPCTargetMC,
        LLVMInitializePowerPCAsmPrinter,
        LLVMInitializePowerPCAsmParser,
    );
    #[cfg(llvm_backend = "avr")]
    register_backend!(
        LLVMInitializeAVRTargetInfo,
        LLVMInitializeAVRTarget,
        LLVMInitializeAVRTargetMC,
        LLVMInitializeAVRAsmPrinter,
        LLVMInitializeAVRAsmParser,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_64_bit_atomic_exchange_or_inline_assembly_needs_spare_registers() {
        let needs = |body: &str| {
            let context = Context::create();
            let text = format!("define void @f(ptr %p) {{\n{body}\n  ret void\n}}\n");
            let buffer = inkwell::memory_buffer::MemoryBuffer::create_from_memory_range_copy(
                text.as_bytes(),
                "module",
            );
            let module = context.create_module_from_ir(buffer).unwrap();

            needs_spare_registers(&module)
        };

        assert!(!needs("  %v = load i64, ptr %p"));
        assert!(!needs("  %v = atomicrmw add ptr %p, i32 1 seq_cst"));
        assert!(needs("  %v = atomicrmw add ptr %p, i64 1 seq_cst"));
        assert!(needs("  %v = cmpxchg ptr %p, i64 0, i64 1 seq_cst seq_cst"));
        assert!(needs("  call void asm sideeffect \"nop\", \"\"()"));
    }
}
