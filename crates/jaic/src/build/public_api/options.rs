//! Public option records are decoded by their resolved field schema.
use super::abi::{Need, bytes, string, view, write};
use super::operations::{Call, put_strings};
use super::{Kind, Operation};
use crate::{
    build::{Snapshot, engine},
    builtin_keys::{
        BitcodeOptimization, DeadCodeSetting, DebugInfoSetting, MachineCodeOptimization,
        WorkspaceFlag as Flag, WorkspaceList as List, WorkspaceNumber as Number,
        WorkspaceText as Text,
    },
    interp::{Interp, Rets, Trap},
    ir,
    sema::DeadCode,
    types::TypeId,
};

const NUMBERS: &[(Number, &str)] = &[
    (Number::OutputType, "output_type"),
    (Number::OsTarget, "os_target"),
    (Number::CpuTarget, "cpu_target"),
    (Number::TemporaryStorageSize, "temporary_storage_size"),
    (Number::ArrayBoundsCheck, "array_bounds_check"),
    (Number::CastBoundsCheck, "cast_bounds_check"),
    (Number::NullPointerCheck, "null_pointer_check"),
    (Number::ArithmeticOverflowCheck, "arithmetic_overflow_check"),
    (Number::DeadCodeElimination, "dead_code_elimination"),
    (
        Number::RuntimeSupportDefinitions,
        "runtime_support_definitions",
    ),
    (Number::BacktraceOnCrash, "backtrace_on_crash"),
    (Number::EmitDebugInfo, "emit_debug_info"),
    (
        Number::BitcodeOptimization,
        "llvm_options.bitcode_optimization_setting",
    ),
    (
        Number::MachineCodeOptimization,
        "llvm_options.machine_code_optimization_setting",
    ),
];

const FLAGS: &[(Flag, &str)] = &[
    (Flag::StackTrace, "stack_trace"),
    (Flag::DisableRedzone, "disable_redzone"),
    (Flag::EnableFramePointers, "enable_frame_pointers"),
    (
        Flag::AppendExecutableFilenameExtension,
        "append_executable_filename_extension",
    ),
    (Flag::UseCustomLinkCommand, "use_custom_link_command"),
    (
        Flag::ShortenFilenamesInErrorMessages,
        "shorten_filenames_in_error_messages",
    ),
    (Flag::LlvmEnableTailCalls, "llvm_options.enable_tail_calls"),
    (
        Flag::LlvmEnableLoopUnrolling,
        "llvm_options.enable_loop_unrolling",
    ),
    (
        Flag::LlvmEnableSlpVectorization,
        "llvm_options.enable_slp_vectorization",
    ),
    (
        Flag::LlvmEnableLoopVectorization,
        "llvm_options.enable_loop_vectorization",
    ),
    (
        Flag::LlvmPreserveDebugInfo,
        "llvm_options.preserve_debug_info",
    ),
    (Flag::LlvmMergeFunctions, "llvm_options.merge_functions"),
    (Flag::LlvmDisableInlining, "llvm_options.disable_inlining"),
    (Flag::LlvmDisableMem2reg, "llvm_options.disable_mem2reg"),
    (
        Flag::LlvmEnableSplitModules,
        "llvm_options.enable_split_modules",
    ),
    (Flag::LlvmFunctionSections, "llvm_options.function_sections"),
    (Flag::OutputBitcode, "llvm_options.output_bitcode"),
    (Flag::OutputLlvmIr, "llvm_options.output_llvm_ir"),
    (
        Flag::OutputBitcodeBeforeOptimizations,
        "llvm_options.output_bitcode_before_optimizations",
    ),
    (
        Flag::OutputLlvmIrBeforeOptimizations,
        "llvm_options.output_llvm_ir_before_optimizations",
    ),
];

const TEXTS: &[(Text, &str)] = &[
    (Text::OutputExecutableName, "output_executable_name"),
    (Text::OutputPath, "output_path"),
    (Text::IntermediatePath, "intermediate_path"),
    (Text::EntryPointName, "entry_point_name"),
    (
        Text::LlvmTargetSystemTriple,
        "llvm_options.target_system_triple",
    ),
    (Text::LlvmTargetSystemCpu, "llvm_options.target_system_cpu"),
    (
        Text::LlvmTargetSystemFeatures,
        "llvm_options.target_system_features",
    ),
];

/// Scalars `set_build_options_dc` copies from its argument into the workspace's options.
const COPIED: &[&str] = &[
    "write_added_strings",
    "append_executable_filename_extension",
    "interactive_bytecode_debugger",
];

/// Texts `set_build_options_dc` sets when its argument has them.
const RENAMED: &[(Text, &str)] = &[
    (Text::OutputExecutableName, "output_executable_name"),
    (Text::OutputPath, "output_path"),
];

/// The fields an options record must have, checked when an operation is bound.
pub(super) fn fields(operation: Operation) -> Vec<(&'static str, Need)> {
    let renamed = RENAMED.iter().map(|&(_, name)| (name, Need::Text));
    let copied = COPIED.iter().map(|&name| (name, Need::Scalar));

    match operation {
        Operation::GetOptions => vec![("compile_time_command_line", Need::Texts)],
        Operation::SetOptions => NUMBERS
            .iter()
            .map(|&(_, name)| (name, Need::Scalar))
            .chain(FLAGS.iter().map(|&(_, name)| (name, Need::Scalar)))
            .chain(TEXTS.iter().map(|&(_, name)| (name, Need::Text)))
            .chain([
                ("interactive_bytecode_debugger", Need::Scalar),
                ("llvm_options.command_line", Need::Texts),
                ("minimum_os_version.major", Need::Scalar),
                ("minimum_os_version.minor", Need::Scalar),
                ("import_path", Need::TextList),
                ("additional_linker_arguments", Need::Texts),
            ])
            .collect(),
        // The workspace's options this operation updates.
        Operation::SetOptionsDuringCompile => copied
            .chain(renamed)
            .chain([("additional_linker_arguments", Need::Texts)])
            .collect(),
        _ => Vec::new(),
    }
}

/// The fields `set_build_options_dc` reads from its argument.
pub(super) fn during_compile() -> Vec<(&'static str, Need)> {
    COPIED
        .iter()
        .map(|&name| (name, Need::Scalar))
        .chain(RENAMED.iter().map(|&(_, name)| (name, Need::Text)))
        .chain([
            ("append_linker_arguments", Need::Texts),
            ("do_output", Need::Scalar),
        ])
        .collect()
}

pub(super) fn call(cx: &Call, interp: &mut Interp) -> Result<Rets, Trap> {
    let ws = cx.workspace(usize::from(cx.binding.operation != Operation::GetOptions))?;

    match cx.binding.operation {
        Operation::GetOptions => {
            get(cx, interp, ws, cx.result(0)?.0)?;
        }
        Operation::SetOptions => {
            {
                let mut reg = cx.shared.borrow_mut();
                let current = reg.current_id();
                let workspace = reg.workspace(ws)?;

                if ws != current && workspace.source_added {
                    return Err(Trap::new(format!(
                        "set_build_options: workspace `{}` already has source; set its build options before adding any",
                        workspace.name
                    )));
                }
            }

            set(cx, interp, ws, cx.arg(0), cx.binding.parameters[0])?;
            super::super::Workspaces::note_options_set(&cx.shared, ws);
        }
        Operation::SetOptionsDuringCompile => {
            let layout = cx.schema().get(options_record(cx)?.0)?;
            let options = interp.register_data_global(
                &vec![0; layout.size as usize],
                layout.align,
                false,
                1,
            )?;
            let ty = get(cx, interp, ws, options)?;
            let dc = cx.binding.parameters[0];
            let input = cx.arg(0);

            warn_without_debugger(
                cx,
                cx.number(interp, dc, input, "interactive_bytecode_debugger")?,
            )?;

            for &name in COPIED {
                cx.set_number(
                    interp,
                    ty,
                    options,
                    name,
                    cx.number(interp, dc, input, name)?,
                )?;
            }

            for &(key, name) in RENAMED {
                let value = cx.text(interp, dc, input, name)?;

                if !value.is_empty() {
                    super::abi::put_string(
                        interp,
                        cx.field(ty, options, name)?.0,
                        value.as_bytes(),
                    )?;
                }

                let value = cx.text(interp, ty, options, name)?;

                cx.registry().set_text(ws, key, &value).map_err(Trap::new)?;
            }

            let added = read_strings(interp, cx.field(dc, input, "append_linker_arguments")?.0)?;

            if !added.is_empty() {
                let destination = cx.field(ty, options, "additional_linker_arguments")?.0;
                let mut all = read_strings(interp, destination)?;

                for value in &added {
                    append(
                        cx,
                        interp,
                        ws,
                        List::AdditionalLinkerArgument,
                        value.clone(),
                    )?;
                }

                all.extend(added);
                put_strings(interp, destination, &all)?;
            }

            for (flag, name) in [
                (Flag::DoOutput, "do_output"),
                (
                    Flag::AppendExecutableFilenameExtension,
                    "append_executable_filename_extension",
                ),
            ] {
                let value = cx.number(interp, dc, input, name)? & 1 != 0;

                cx.registry().set_flag(ws, flag, value).map_err(Trap::new)?;
            }

            snapshot(cx, interp, ws, options, ty, true)?;
        }
        _ => unreachable!(),
    }

    Ok(Rets::default())
}

fn options_record(cx: &Call) -> Result<(TypeId, ir::GlobalId), Trap> {
    cx.binding
        .options
        .ok_or_else(|| Trap::new("compiler operation has no build options record"))
}

/// Fill the options record at `at` with the workspace's options, returning its type.
fn get(cx: &Call, interp: &mut Interp, ws: i64, at: u64) -> Result<TypeId, Trap> {
    let (ty, defaults) = options_record(cx)?;
    let address = interp.global_addr(cx.program, defaults)?;
    let initial = bytes(interp, address, cx.schema().get(ty)?.size as usize)?;

    write(interp, at, &initial)?;
    let saved = snapshot(cx, interp, ws, at, ty, false)?;

    if !saved {
        // The record's defaults name the machine the code runs on, which is the host in a host
        // twin; the program's options describe the target.
        let (os, cpu) = {
            let mut registry = cx.shared.borrow_mut();
            let settings = registry.workspace_settings(ws).map_err(Trap::new)?;
            let (os, cpu) = (settings.os, settings.cpu);
            let options = &registry.env.options;

            (os.unwrap_or(options.os()), cpu.unwrap_or(options.cpu()))
        };
        let os = match os {
            crate::target::TargetOs::Windows => crate::builtin_keys::OsTag::Windows as u64,
            crate::target::TargetOs::Linux => crate::builtin_keys::OsTag::Linux as u64,
            crate::target::TargetOs::Android => crate::builtin_keys::OsTag::Android as u64,
            crate::target::TargetOs::MacOS => crate::builtin_keys::OsTag::MacOS as u64,
            crate::target::TargetOs::IOS => crate::builtin_keys::OsTag::IOS as u64,
            crate::target::TargetOs::Wasm => crate::builtin_keys::OsTag::Wasm as u64,
            crate::target::TargetOs::None => crate::builtin_keys::OsTag::None as u64,
        };
        let cpu = match cpu {
            crate::target::TargetCpu::X64 => crate::builtin_keys::CpuTag::X64 as u64,
            crate::target::TargetCpu::Arm64 => crate::builtin_keys::CpuTag::Arm64 as u64,
            crate::target::TargetCpu::X86
            | crate::target::TargetCpu::S390x
            | crate::target::TargetCpu::PowerPc64
            | crate::target::TargetCpu::Arm
            | crate::target::TargetCpu::Avr
            | crate::target::TargetCpu::Wasm => crate::builtin_keys::CpuTag::Custom as u64,
        };

        let folders: Vec<String> = {
            let mut registry = cx.shared.borrow_mut();
            let settings = registry.workspace_settings(ws).map_err(Trap::new)?.clone();

            crate::build::registry::import_search_path(
                &settings,
                registry.env.options.import_paths(),
            )
            .iter()
            .map(|folder| folder.display().to_string())
            .collect()
        };

        put_strings(interp, cx.field(ty, at, "import_path")?.0, &folders)?;
        cx.set_number(interp, ty, at, "os_target", os)?;
        cx.set_number(interp, ty, at, "cpu_target", cpu)?;
        // What the command line asked for (`-o`, `-O2`, `-no_debug_info`...).
        let asked = cx
            .registry()
            .workspace_settings(ws)
            .map_err(Trap::new)?
            .clone();
        let checks = [
            // `-shared`: a build that sets these options again must still write a library.
            ("output_type", Some(asked.output_type as u64)),
            (
                "backend",
                cx.has_field(ty, "backend").then_some(asked.backend as u64),
            ),
            (
                "array_bounds_check",
                asked.array_bounds_check.map(u64::from),
            ),
            (
                "null_pointer_check",
                asked.null_pointer_check.map(u64::from),
            ),
            (
                "arithmetic_overflow_check",
                asked.arithmetic_overflow_check.map(u64::from),
            ),
            ("cast_bounds_check", asked.cast_bounds_check.map(u64::from)),
            ("stack_trace", asked.stack_trace.map(u64::from)),
            (
                "backtrace_on_crash",
                asked.backtrace_on_crash.map(u64::from),
            ),
            (
                "emit_debug_info",
                asked.emit_debug_info.map(|on| {
                    if on {
                        DebugInfoSetting::Default as u64
                    } else {
                        DebugInfoSetting::None as u64
                    }
                }),
            ),
            (
                "dead_code_elimination",
                asked.dead_code_elimination.map(|mode| match mode {
                    DeadCode::None => DeadCodeSetting::None as u64,
                    DeadCode::All => DeadCodeSetting::All as u64,
                    DeadCode::ModulesOnly => DeadCodeSetting::ModulesOnly as u64,
                }),
            ),
            (
                "llvm_options.bitcode_optimization_setting",
                (asked.optimization != BitcodeOptimization::Unset)
                    .then_some(asked.optimization as u64),
            ),
        ];

        for (name, value) in checks {
            if let Some(value) = value {
                cx.set_number(interp, ty, at, name, value)?;
            }
        }

        // The folders the command line named (`-exe`, `-output_path`, `-intermediate_path`), and the
        // triple of the target it named.
        let triple = asked.llvm_target.map(|target| target.to_string());

        for (name, value) in [
            ("output_path", &asked.output_path),
            ("intermediate_path", &asked.intermediate_path),
            (
                "llvm_options.target_system_triple",
                triple.as_ref().unwrap_or(&String::new()),
            ),
        ] {
            if !value.is_empty() {
                super::abi::put_string(interp, cx.field(ty, at, name)?.0, value.as_bytes())?;
            }
        }
    }

    if !saved && ws == cx.shared.borrow().current_id() {
        let arguments = cx.shared.borrow().env.command_line.clone();

        put_strings(
            interp,
            cx.field(ty, at, "compile_time_command_line")?.0,
            &arguments,
        )?;
    }

    let bitcode = cx.number(interp, ty, at, "llvm_options.bitcode_optimization_setting")?;

    // Records written for an older compiler lack the two fields below and `backend`; they are
    // left out.
    if cx.has_field(ty, "optimization_level") {
        cx.set_number(
            interp,
            ty,
            at,
            "optimization_level",
            u64::from(optimizes(bitcode)),
        )?;
    }

    // `modules_search_path_array` only carries folders into the next `set_build_options`.
    if cx.has_field(ty, "modules_search_path_array") {
        let (list, list_ty) = cx.field(ty, at, "modules_search_path_array")?;
        let size = cx.schema().get(list_ty)?.size as usize;

        if !interp.write(list, &vec![0; size]) {
            return Err(Trap::new("unwritable build options"));
        }
    }

    Ok(ty)
}

/// Whether a bitcode optimization setting optimizes, which is what `optimization_level` reports.
fn optimizes(bitcode: u64) -> bool {
    bitcode > BitcodeOptimization::O0 as u64
}

/// The LLVM settings that `optimization_level` asks for when a program changes the level and not the
/// LLVM settings themselves.
fn level_change(
    cx: &Call,
    interp: &Interp,
    ws: i64,
    at: u64,
    ty: TypeId,
) -> Result<Option<(BitcodeOptimization, MachineCodeOptimization)>, Trap> {
    if !cx.has_field(ty, "optimization_level") {
        return Ok(None);
    }

    let released = cx.number(interp, ty, at, "optimization_level")? != 0;
    let before = cx
        .registry()
        .workspace_settings(ws)
        .map_err(Trap::new)?
        .optimization as u64;
    let recorded = cx.number(interp, ty, at, "llvm_options.bitcode_optimization_setting")?;

    Ok(if released == optimizes(before) || recorded != before {
        None
    } else if released {
        Some((BitcodeOptimization::O2, MachineCodeOptimization::Default))
    } else {
        Some((BitcodeOptimization::O0, MachineCodeOptimization::None))
    })
}

/// Warns when a build asks for the interactive bytecode debugger; jaic has none and builds normally.
fn warn_without_debugger(cx: &Call, requested: u64) -> Result<(), Trap> {
    if requested == 0 {
        return Ok(());
    }

    let note = "jaic has no bytecode debugger; building without it";

    engine::report(&cx.shared, note, (String::new(), 0, 0), 2)
}

fn set(cx: &Call, interp: &mut Interp, ws: i64, at: u64, ty: TypeId) -> Result<(), Trap> {
    warn_without_debugger(
        cx,
        cx.number(interp, ty, at, "interactive_bytecode_debugger")?,
    )?;

    let command = cx.field(ty, at, "llvm_options.command_line")?.0;

    if view(interp, command)?.0 != 0 {
        return Err(Trap::new(
            "raw LLVM command-line options are unavailable; use explicit build settings",
        ));
    }

    if cx.number(interp, ty, at, "llvm_options.disable_mem2reg")? != 0 {
        return Err(Trap::new(
            "llvm_options.disable_mem2reg is not implemented by the current backend",
        ));
    }

    let level_change = level_change(cx, interp, ws, at, ty)?;

    if let Some((bitcode, machine)) = level_change {
        for (name, value) in [
            ("llvm_options.bitcode_optimization_setting", bitcode as u64),
            (
                "llvm_options.machine_code_optimization_setting",
                machine as u64,
            ),
        ] {
            cx.set_number(interp, ty, at, name, value)?;
        }
    }

    for &(option, name) in NUMBERS {
        let mut value = cx.number(interp, ty, at, name)?;

        if let Some((bitcode, machine)) = level_change {
            match option {
                Number::BitcodeOptimization => value = bitcode as u64,
                Number::MachineCodeOptimization => value = machine as u64,
                _ => {}
            }
        }

        if matches!(option, Number::OsTarget | Number::CpuTarget) {
            let field = cx.field(ty, at, name)?.1;
            let member = cx
                .schema()
                .enums
                .get(&field)
                .and_then(|members| members.iter().find(|(_, v)| *v as u64 == value))
                .map(|(n, _)| n.as_str());

            value = match (option, member) {
                (Number::OsTarget, Some("WINDOWS")) => crate::builtin_keys::OsTag::Windows as u64,
                (Number::OsTarget, Some("LINUX")) => crate::builtin_keys::OsTag::Linux as u64,
                (Number::OsTarget, Some("ANDROID")) => crate::builtin_keys::OsTag::Android as u64,
                (Number::OsTarget, Some("MACOS")) => crate::builtin_keys::OsTag::MacOS as u64,
                (Number::OsTarget, Some("IOS")) => crate::builtin_keys::OsTag::IOS as u64,
                (Number::OsTarget, Some("WASM")) => crate::builtin_keys::OsTag::Wasm as u64,
                (Number::OsTarget, Some("NONE")) => crate::builtin_keys::OsTag::None as u64,
                (Number::CpuTarget, Some("X64")) => crate::builtin_keys::CpuTag::X64 as u64,
                (Number::CpuTarget, Some("ARM64")) => crate::builtin_keys::CpuTag::Arm64 as u64,
                (Number::CpuTarget, Some("CUSTOM")) => crate::builtin_keys::CpuTag::Custom as u64,
                (_, member) => {
                    return Err(Trap::new(format!(
                        "jaic cannot build for `{name} = .{}`",
                        member.map_or_else(|| value.to_string(), str::to_owned)
                    )));
                }
            };
        }

        cx.registry()
            .set_number(ws, option, name, value)
            .map_err(Trap::new)?;
    }

    if cx.has_field(ty, "backend") {
        let value = cx.number(interp, ty, at, "backend")?;

        cx.registry()
            .set_number(ws, Number::Backend, "backend", value)
            .map_err(Trap::new)?;
    }

    for &(option, name) in FLAGS {
        let value = cx.number(interp, ty, at, name)? & 1 != 0;

        cx.registry()
            .set_flag(ws, option, value)
            .map_err(Trap::new)?;
    }

    for &(option, name) in TEXTS {
        let value = cx.text(interp, ty, at, name)?;

        cx.registry()
            .set_text(ws, option, &value)
            .map_err(Trap::new)?;
    }

    let major = cx.number(interp, ty, at, "minimum_os_version.major")?;
    let minor = cx.number(interp, ty, at, "minimum_os_version.minor")?;
    let version = if major == 0 && minor == 0 {
        String::new()
    } else {
        format!("{major}.{minor}")
    };

    cx.registry()
        .set_text(ws, Text::MinimumOsVersion, &version)
        .map_err(Trap::new)?;

    for (list, name) in [
        (List::ImportPath, "import_path"),
        (
            List::AdditionalLinkerArgument,
            "additional_linker_arguments",
        ),
    ] {
        cx.registry().clear_list(ws, list).map_err(Trap::new)?;

        let mut values = read_strings(interp, cx.field(ty, at, name)?.0)?;
        let listed = values.len();

        if list == List::ImportPath && cx.has_field(ty, "modules_search_path_array") {
            values.extend(read_strings(
                interp,
                cx.field(ty, at, "modules_search_path_array")?.0,
            )?);
        }

        for value in &mut values {
            if list == List::ImportPath {
                *value = cx.location_path(interp, 2, std::mem::take(value))?;
            }

            append(cx, interp, ws, list, value.clone())?;
        }

        // The folders from `modules_search_path_array` join `import_path` in the record.
        if list == List::ImportPath && listed < values.len() {
            put_strings(interp, cx.field(ty, at, name)?.0, &values)?;
        }
    }

    snapshot(cx, interp, ws, at, ty, true)?;
    Ok(())
}

fn append(cx: &Call, interp: &Interp, ws: i64, list: List, value: String) -> Result<(), Trap> {
    let value = if list == List::ImportPath {
        engine::import_folder(interp, value)
    } else {
        value
    };

    cx.registry()
        .append_list(ws, list, &value)
        .map_err(Trap::new)
}

pub(super) fn read_strings(interp: &Interp, at: u64) -> Result<Vec<String>, Trap> {
    let (count, data) = view(interp, at)?;
    let size = interp.data_layout().builtins().view.size;

    if count > crate::sema::value::MAX_IMAGE / size {
        return Err(Trap::new("invalid string array count"));
    }

    (0..count)
        .map(|i| string(interp, data + i * size))
        .collect()
}

fn snapshot(
    cx: &Call,
    interp: &mut Interp,
    ws: i64,
    at: u64,
    ty: TypeId,
    save: bool,
) -> Result<bool, Trap> {
    fn offsets(
        cx: &Call,
        ty: TypeId,
        base: u64,
        strings: &mut Vec<u64>,
        arrays: &mut Vec<u64>,
        lists: &mut Vec<u64>,
    ) -> Result<(), Trap> {
        match &cx.schema().get(ty)?.kind {
            Kind::String => strings.push(base),
            Kind::Record(fields) => {
                for field in fields {
                    offsets(cx, field.ty, base + field.offset, strings, arrays, lists)?;
                }
            }
            Kind::Array {
                element,
                count: Some(count),
                ..
            } => {
                for i in 0..*count {
                    offsets(
                        cx,
                        *element,
                        base + i * cx.schema().get(*element)?.size,
                        strings,
                        arrays,
                        lists,
                    )?;
                }
            }
            Kind::Array {
                element,
                count: None,
                resizable: false,
            } if matches!(cx.schema().get(*element)?.kind, Kind::String) => arrays.push(base),
            // A list a metaprogram grows (`import_path`, `modules_search_path_array`) lives in heap
            // memory the metaprogram may free: the copy keeps the folders, not the array.
            Kind::Array {
                element,
                count: None,
                resizable: true,
            } if matches!(cx.schema().get(*element)?.kind, Kind::String) => lists.push(base),
            // Other lists a metaprogram grows are not kept.
            Kind::Array {
                count: None,
                resizable: true,
                ..
            } => {}
            Kind::Array {
                count: None, ..
            } => {
                return Err(Trap::new("unsupported build option view schema"));
            }
            _ => {}
        }

        Ok(())
    }

    let (mut strings, mut arrays, mut lists) = (Vec::new(), Vec::new(), Vec::new());

    offsets(cx, ty, 0, &mut strings, &mut arrays, &mut lists)?;
    let size = cx.schema().get(ty)?.size as usize;

    if save {
        let snapshot = Snapshot::capture(interp, at, size, &strings, &arrays, &lists)?;

        cx.registry().save_options(ws, snapshot)?;

        return Ok(true);
    }

    let Some(snapshot) = cx.registry().options_snapshot(ws)? else {
        return Ok(false);
    };

    snapshot.restore(interp, at, size)?;
    Ok(true)
}
