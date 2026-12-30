//! The registry of workspaces: option setters, compiler creation and event construction.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::meta_op::TOP_LEVEL_WORKSPACE;
use super::output::shown_built;
use super::settings::{BuildEnv, BuildSettings};
use super::state::{EVENT_PHASE, Event, RunBuilt, SharedWorkspaces, Stage, Workspace, Workspaces};
use crate::builtin_keys::OutputType;
use crate::builtin_keys::{
    ArrayBoundsCheck, BackendSetting, BitcodeOptimization, CheckLevel, CpuTag, DeadCodeSetting,
    DebugInfoSetting, MachineCodeOptimization, OsTag, RuntimeSupport, Toggle, WorkspaceFlag,
    WorkspaceList, WorkspaceNumber, WorkspaceText,
};
use crate::interp::Host;
use crate::records::Records;
use crate::sema::{Compiler, DeadCode, ProgramSource, ProvidedImport};
use crate::shared::Shared;
use crate::target::{TargetCpu, TargetOs};

impl Workspaces {
    /// The first workspace a metaprogram creates.
    pub const FIRST_CREATED_WORKSPACE: i64 = TOP_LEVEL_WORKSPACE + 1;

    /// A registry whose workspace 1 is the top-level program.
    /// Compile-time code that can call `get_type_table` exists (see `type_table_used`).
    pub fn note_type_table_used(shared: &SharedWorkspaces) {
        if let Ok(mut reg) = shared.try_borrow_mut() {
            reg.type_table_used = true;
        }
    }

    /// Creates the workspace registry for `env`, holding only the top-level `Target Program` workspace (already `Checked`).
    pub fn new(env: BuildEnv) -> SharedWorkspaces {
        let mut top = Workspace::new("Target Program".into());

        // The embedder compiles the top-level program itself.
        top.stage = Stage::Checked;
        Shared::new(Workspaces {
            env,
            first_created: None,
            created_target: None,
            run_target: None,
            run_ready: false,
            run_built: None,
            top_has_entry: None,
            type_table_used: false,
            list: vec![
                Workspace::new(String::new()),
                Workspace::new(String::new()),
                top,
            ],
            current: vec![TOP_LEVEL_WORKSPACE],
            strings: Vec::new(),
            kept: Vec::new(),
            records: Records::default(),
            builders: Vec::new(),
            data_segments: Vec::new(),
            typechecked_use: Arc::default(),
            record_files: false,
            read_files: std::collections::BTreeSet::new(),
            opened_files: None,
            profile: super::profile::ProfileState::default(),
            reported: Vec::new(),
        })
    }

    /// How many messages compile-time code has reported without stopping so far: the start of
    /// what a run reports is where this stood before it.
    pub fn reported_count(shared: &SharedWorkspaces) -> usize {
        shared.try_borrow().map_or(0, |reg| reg.reported.len())
    }

    /// The messages reported without stopping from the `from`th on, taken out of the registry.
    pub fn take_reported(shared: &SharedWorkspaces, from: usize) -> Vec<super::settings::Reported> {
        let Ok(mut reg) = shared.try_borrow_mut() else {
            return Vec::new();
        };
        let from = from.min(reg.reported.len());

        reg.reported.split_off(from)
    }

    /// Keep the list of files the workspaces read and compile-time code opens, for
    /// [`Workspaces::source_files`]. Call it before a compiler is attached.
    pub fn record_source_files(shared: &SharedWorkspaces) {
        let mut reg = shared.borrow_mut();

        reg.record_files = true;
        reg.opened_files = Some(crate::interp::opened::OpenedFiles::default());
    }

    /// Make `settings` what the top-level program starts from, before any `set_build_options`:
    /// the options the command line asked for, which `get_build_options` then reports.
    pub fn start_from(shared: &SharedWorkspaces, settings: BuildSettings) {
        shared.borrow_mut().list[TOP_LEVEL_WORKSPACE as usize].settings = settings;
    }

    /// The same for the first workspace the metaprogram creates, which is the program the
    /// plugins of `jaic file.jai +Plugin` compile. Other workspaces start from the defaults.
    pub fn start_first_created_from(shared: &SharedWorkspaces, settings: BuildSettings) {
        shared.borrow_mut().first_created = Some(settings);
    }

    /// Make `target`, the one the command line asked for, the triple every workspace compile-time code
    /// creates starts with, so it gets the target's runtime and `get_build_options` reports it.
    pub fn start_created_for(shared: &SharedWorkspaces, target: Option<crate::target::Target>) {
        shared.borrow_mut().created_target = target;
    }

    /// Have the program of workspace `id` kept for the embedder to run (`jaic -interp` with
    /// plugins) instead of written: the first workspace a metaprogram creates is the plugins'.
    pub fn run_instead_of_writing(shared: &SharedWorkspaces, id: i64) {
        shared.borrow_mut().run_target = Some(id);
    }

    /// `jacket run -interp` on a build file, `command` being that command line: when the
    /// top-level program declares no entry point, keep the executable a metaprogram builds (the
    /// one `--bin` names, or else the first) for the embedder to run instead of writing it.
    ///
    /// # Errors
    ///
    /// `--bin` without a name.
    pub fn run_built_program(
        shared: &SharedWorkspaces,
        command: Vec<std::ffi::OsString>,
    ) -> Result<(), String> {
        let (_, bin) = jacket_config::run_bin::take(&command)?;

        shared.borrow_mut().run_built = Some(RunBuilt {
            command,
            bin,
            built: Vec::new(),
        });
        Ok(())
    }

    /// After the build: that there was one program to run. Several without `--bin`, or a
    /// `--bin` that names none of them, is an error listing them.
    ///
    /// # Errors
    ///
    /// The choice `jacket run` asks for, in its words.
    pub fn check_built_choice(
        shared: &SharedWorkspaces,
        top: &crate::sema::Compiler,
    ) -> Result<(), String> {
        let reg = shared.borrow();
        let Some(run) = &reg.run_built else {
            return Ok(());
        };

        // A program with an entry of its own is the only one there is to run.
        let mut built = run.built.clone();

        if reg.top_has_entry == Some(true) && run.bin.is_some() {
            let settings = reg.list[TOP_LEVEL_WORKSPACE as usize].settings.clone();

            built = vec![super::output::output_path(&settings, top)];
        }

        if built.is_empty() {
            return Ok(());
        }

        jacket_config::run_bin::choose(built, run.bin.as_deref(), &run.command, shown_built)
            .map(|_| ())
    }

    /// Record whether the top-level program declares an entry point, which
    /// [`Workspaces::run_built_program`] asks.
    pub(crate) fn set_top_has_entry(&mut self, has_entry: bool) {
        self.top_has_entry = Some(has_entry);
    }

    /// The compiler of the workspace chosen with [`Workspaces::run_instead_of_writing`], once
    /// it compiled and wants output; `None` for a failure or a workspace without output.
    pub fn take_program_to_run(shared: &SharedWorkspaces) -> Option<Box<Compiler>> {
        let mut reg = shared.borrow_mut();
        let id = reg.run_target.filter(|_| reg.run_ready)?;
        let ws = reg.ws(id).ok()?;
        let mut compiler = ws.compiler.take()?;

        // The program runs as it would be written: without the checks its options turn off.
        super::profile::turn_off_checks(&mut compiler, &ws.settings);
        Some(compiler)
    }

    /// Settings of the top-level program (workspace 2).
    pub fn top_level_settings(&self) -> BuildSettings {
        self.list[TOP_LEVEL_WORKSPACE as usize].settings.clone()
    }

    /// How many workspaces compile-time code created (the top-level program is not one).
    pub fn created_workspaces(&self) -> usize {
        self.list
            .len()
            .saturating_sub(TOP_LEVEL_WORKSPACE as usize + 1)
    }

    /// The files the workspaces' compilers read and those compile-time code opened for reading,
    /// when [`Workspaces::record_source_files`] was asked for before the build.
    pub fn source_files(&self) -> Vec<PathBuf> {
        let live = self
            .list
            .iter()
            .filter_map(|w| w.compiler.as_deref())
            .flat_map(|c| c.src.sources.files().map(Path::to_path_buf));
        let opened = self
            .opened_files
            .iter()
            .flat_map(crate::interp::opened::OpenedFiles::inputs);

        self.read_files
            .iter()
            .cloned()
            .chain(live)
            .chain(opened)
            .collect()
    }

    /// Whether any workspace compilation failed.
    pub fn any_failed(&self) -> bool {
        self.list.iter().any(|w| w.failed)
    }

    pub(super) fn ws(&mut self, id: i64) -> Result<&mut Workspace, String> {
        let id = if id == 0 {
            self.current_id()
        } else {
            id
        };

        self.list
            .get_mut(id as usize)
            .filter(|_| id > 0)
            .ok_or_else(|| format!("invalid workspace {id}"))
    }

    pub(super) fn current_id(&self) -> i64 {
        *self.current.last().unwrap_or(&TOP_LEVEL_WORKSPACE)
    }

    pub(super) fn workspace_settings(&mut self, id: i64) -> Result<&mut BuildSettings, String> {
        Ok(&mut self.ws(id)?.settings)
    }

    /// `compiler_destroy_workspace`: what was added is never compiled.
    pub(super) fn destroy_workspace(&mut self, id: i64) -> Result<(), String> {
        let actual = if id == 0 {
            self.current_id()
        } else {
            id
        };

        if self.current.contains(&actual) {
            return Err("cannot destroy an active compiler workspace".into());
        }

        let ws = self.ws(id)?;

        ws.pending.clear();
        ws.events.clear();
        ws.destroyed = true;
        // Whatever was still ahead of it, down to the program being written, does not happen.
        ws.stage = Stage::Done;
        ws.link = None;
        ws.awaiting_write = false;
        ws.failed_load = None;

        Ok(())
    }

    pub(super) fn set_text(
        &mut self,
        id: i64,
        option: WorkspaceText,
        value: &str,
    ) -> Result<(), String> {
        if option == WorkspaceText::OutputExecutableName && value.contains(['/', '\\']) {
            return Err(format!(
                "output_executable_name is a file name, and `{value}` has a path separator: put \
                 the folder in output_path"
            ));
        }

        let s = self.workspace_settings(id)?;

        match option {
            WorkspaceText::OutputExecutableName => s.output_executable_name = value.into(),
            WorkspaceText::OutputPath => s.output_path = value.into(),
            WorkspaceText::IntermediatePath => s.intermediate_path = value.into(),
            WorkspaceText::EntryPointName => s.entry_point_name = value.into(),
            WorkspaceText::LlvmTargetSystemTriple => {
                s.llvm_target = if value.is_empty() {
                    None
                } else {
                    Some(crate::target::Target::parse(value)?)
                }
            }
            WorkspaceText::LlvmTargetSystemCpu => s.llvm_cpu = value.into(),
            WorkspaceText::LlvmTargetSystemFeatures => s.llvm_features = value.into(),
            WorkspaceText::MinimumOsVersion => s.minimum_os_version = value.into(),
        }

        Ok(())
    }

    pub(super) fn set_flag(
        &mut self,
        id: i64,
        option: WorkspaceFlag,
        on: bool,
    ) -> Result<(), String> {
        let s = self.workspace_settings(id)?;

        match option {
            WorkspaceFlag::DoOutput => s.do_output = on,
            WorkspaceFlag::StackTrace => s.stack_trace = Some(on),
            WorkspaceFlag::DisableRedzone => s.disable_redzone = on,
            WorkspaceFlag::EnableFramePointers => s.frame_pointers = Some(on),
            WorkspaceFlag::AppendExecutableFilenameExtension => s.append_extension = on,
            WorkspaceFlag::UseCustomLinkCommand => s.use_custom_link_command = on,
            WorkspaceFlag::ShortenFilenamesInErrorMessages => jaic_syntax::set_short_file_names(on),
            WorkspaceFlag::OutputBitcode => s.output_bitcode = on,
            WorkspaceFlag::OutputLlvmIr => s.output_llvm_ir = on,
            WorkspaceFlag::OutputBitcodeBeforeOptimizations => {
                s.output_bitcode_before_optimizations = on;
            }
            WorkspaceFlag::OutputLlvmIrBeforeOptimizations => {
                s.output_llvm_ir_before_optimizations = on;
            }
            WorkspaceFlag::LlvmEnableTailCalls
            | WorkspaceFlag::LlvmEnableLoopUnrolling
            | WorkspaceFlag::LlvmEnableSlpVectorization
            | WorkspaceFlag::LlvmEnableLoopVectorization
            | WorkspaceFlag::LlvmPreserveDebugInfo
            | WorkspaceFlag::LlvmMergeFunctions
            | WorkspaceFlag::LlvmDisableInlining
            | WorkspaceFlag::LlvmDisableMem2reg
            | WorkspaceFlag::LlvmEnableSplitModules
            | WorkspaceFlag::LlvmFunctionSections => s.llvm_switches.push((option, on)),
        }

        Ok(())
    }

    pub(super) fn set_number(
        &mut self,
        id: i64,
        option: WorkspaceNumber,
        name: &str,
        raw: u64,
    ) -> Result<(), String> {
        // `name` is the `Build_Options` field the value came from.
        fn member<T>(name: &str, raw: u64, decode: fn(u64) -> Option<T>) -> Result<T, String> {
            decode(raw).ok_or_else(|| format!("`{name}` has no value {raw}"))
        }

        let current_cpu = self.env.options.cpu();
        let s = self.workspace_settings(id)?;

        match option {
            WorkspaceNumber::OutputType => {
                s.output_type = member(name, raw, OutputType::from_raw)?;
            }
            WorkspaceNumber::OsTarget => {
                s.os = Some(match member(name, raw, OsTag::from_raw)? {
                    OsTag::Windows => TargetOs::Windows,
                    OsTag::MacOS => TargetOs::MacOS,
                    OsTag::IOS => TargetOs::IOS,
                    OsTag::Linux => TargetOs::Linux,
                    OsTag::Android => TargetOs::Android,
                    OsTag::Wasm => TargetOs::Wasm,
                    OsTag::None => TargetOs::None,
                });
            }
            WorkspaceNumber::CpuTarget => {
                s.cpu = Some(match member(name, raw, CpuTag::from_raw)? {
                    CpuTag::X64 => TargetCpu::X64,
                    CpuTag::Arm64 => TargetCpu::Arm64,
                    // `.CUSTOM` names every CPU the enum lacks: keep the one this build has
                    // when it is one of them, so setting the options back changes nothing.
                    CpuTag::Custom => match s.cpu.unwrap_or(current_cpu) {
                        cpu @ (TargetCpu::X86
                        | TargetCpu::S390x
                        | TargetCpu::PowerPc64
                        | TargetCpu::Arm
                        | TargetCpu::Avr
                        | TargetCpu::Wasm) => cpu,
                        _ => TargetCpu::Wasm,
                    },
                });
            }
            WorkspaceNumber::TemporaryStorageSize => s.temporary_storage_size = Some(raw as i64),
            WorkspaceNumber::ArrayBoundsCheck => {
                s.array_bounds_check =
                    Some(member(name, raw, ArrayBoundsCheck::from_raw)? != ArrayBoundsCheck::Off);
            }
            WorkspaceNumber::NullPointerCheck => {
                s.null_pointer_check = Some(member(name, raw, Toggle::from_raw)? != Toggle::Off);
            }
            WorkspaceNumber::ArithmeticOverflowCheck => {
                s.arithmetic_overflow_check = Some(member(name, raw, CheckLevel::from_raw)? as u8);
            }
            WorkspaceNumber::CastBoundsCheck => {
                s.cast_bounds_check = Some(member(name, raw, CheckLevel::from_raw)? as u8);
            }
            WorkspaceNumber::EmitDebugInfo => {
                s.emit_debug_info =
                    Some(member(name, raw, DebugInfoSetting::from_raw)? != DebugInfoSetting::None);
            }
            WorkspaceNumber::DeadCodeElimination => {
                s.dead_code_elimination =
                    Some(match member(name, raw, DeadCodeSetting::from_raw)? {
                        DeadCodeSetting::None => DeadCode::None,
                        DeadCodeSetting::All => DeadCode::All,
                        DeadCodeSetting::ModulesOnly => DeadCode::ModulesOnly,
                    });
            }
            WorkspaceNumber::RuntimeSupportDefinitions => {
                s.runtime_support_definitions = Some(member(name, raw, RuntimeSupport::from_raw)?);
            }
            WorkspaceNumber::BacktraceOnCrash => {
                s.backtrace_on_crash = Some(member(name, raw, Toggle::from_raw)? == Toggle::On);
            }
            WorkspaceNumber::BitcodeOptimization => {
                s.optimization = member(name, raw, BitcodeOptimization::from_raw)?;
            }
            WorkspaceNumber::MachineCodeOptimization => {
                s.machine_code_optimization = member(name, raw, MachineCodeOptimization::from_raw)?;
            }
            WorkspaceNumber::Backend => s.backend = member(name, raw, BackendSetting::from_raw)?,
        }

        Ok(())
    }

    pub(super) fn clear_list(&mut self, id: i64, option: WorkspaceList) -> Result<(), String> {
        let s = self.workspace_settings(id)?;

        match option {
            WorkspaceList::ImportPath => s.import_paths = Some(Vec::new()),
            WorkspaceList::AdditionalLinkerArgument => s.additional_linker_arguments.clear(),
        }

        Ok(())
    }

    pub(super) fn append_list(
        &mut self,
        id: i64,
        option: WorkspaceList,
        value: &str,
    ) -> Result<(), String> {
        let s = self.workspace_settings(id)?;

        match option {
            WorkspaceList::ImportPath => s
                .import_paths
                .get_or_insert_with(Vec::new)
                .push(PathBuf::from(value)),
            WorkspaceList::AdditionalLinkerArgument => {
                s.additional_linker_arguments.push(value.into());
            }
        }

        Ok(())
    }

    pub(super) fn keep_string(
        &mut self,
        interp: &mut crate::interp::Interp,
        bytes: &[u8],
    ) -> (u64, u64) {
        if let Some(data) = interp.keep_narrow(bytes) {
            return (bytes.len() as u64, data);
        }

        let boxed: Box<[u8]> = bytes.into();
        let ptr = boxed.as_ptr() as u64;

        self.strings.push(boxed);
        (bytes.len() as u64, ptr)
    }
}

/// The source jaic compiles before the main file of a build without `+Plugin`: it writes the
/// build's settings into the main file's workspace with `write_build_settings`
/// (`internal/build-settings`), before the program's own compile-time code runs
/// (`docs/tools/build-profiles.md#where-the-settings-go`).
pub const SETTINGS_PRELUDE: &str = "#scope_file
__jaic_compiler :: #import \"Compiler\";
__jaic_settings :: #import \"internal/build-settings\";
__jaic_basic :: #import \"Basic\";
#run {
    options := __jaic_compiler.get_build_options();
    __jaic_settings.write_build_settings(*options);
    __jaic_compiler.set_build_options(options);
    __jaic_basic.array_free(options.import_path);
}
";

/// The module that makes a wasm program a WASI command (`_start`, the C library subset the
/// stdlib calls, an allocator); see `docs/targets/wasm-target.md`.
pub const WASI_RUNTIME_IMPORT: &str =
    "#import \"internal/wasi-runtime\"; #import \"internal/wasi-numeric\";";

/// [`WASI_RUNTIME_IMPORT`] for a program a web page runs: the runtime leaves the page procedures
/// (`jai_host_provides`, the asset and WebSocket calls) to the page instead of stubbing them.
pub const WEB_RUNTIME_IMPORT: &str =
    "#import \"internal/wasi-runtime\"(PAGE = true); #import \"internal/wasi-numeric\";";

/// The embedder's host provider for the machine running the compiler, for the host twin
/// (`sema::host_twin`), which shares `parent`'s workspaces instead of owning a registry.
pub(crate) fn host_provider(parent: &SharedWorkspaces, os: TargetOs) -> Box<dyn Host> {
    (parent.borrow().env.make_host)(os, false)
}

/// Whether a build for `target` is a WASI program or a web page's, which gets the runtime added to
/// its sources. Other wasm builds supply their own runtime.
pub fn wants_wasi_runtime(target: Option<crate::target::Target>) -> bool {
    wasi_runtime_import(target).is_some()
}

/// The source that adds the runtime to a build for `target`: [`WEB_RUNTIME_IMPORT`] for a web
/// page's program, [`WASI_RUNTIME_IMPORT`] for a WASI command, none for any other target.
pub fn wasi_runtime_import(target: Option<crate::target::Target>) -> Option<&'static str> {
    use crate::target::TargetAbi;

    match target.filter(|t| t.is_wasm())?.abi {
        TargetAbi::Wasi => Some(WASI_RUNTIME_IMPORT),
        TargetAbi::Web => Some(WEB_RUNTIME_IMPORT),
        _ => None,
    }
}

/// `dead_code_elimination` as compile-time code last set it for workspace `id`, which may be
/// the workspace being compiled (`set_build_options` without a workspace).
pub fn dead_code_setting(shared: &SharedWorkspaces, id: i64) -> Option<DeadCode> {
    let reg = shared.borrow();
    reg.list.get(id as usize)?.settings.dead_code_elimination
}

/// `llvm_options.target_system_cpu` and `_features` of workspace `id`, as compile-time code last
/// set them.
pub fn processor_setting(shared: &SharedWorkspaces, id: i64) -> Option<(String, String)> {
    let reg = shared.borrow();
    let settings = &reg.list.get(id as usize)?.settings;

    Some((settings.llvm_cpu.clone(), settings.llvm_features.clone()))
}

/// `entry_point_name` as compile-time code last set it for workspace `id` (possibly the one
/// being compiled), when it set one.
pub fn entry_point_setting(shared: &SharedWorkspaces, id: i64) -> Option<String> {
    let reg = shared.borrow();
    let name = &reg.list.get(id as usize)?.settings.entry_point_name;

    (!name.is_empty()).then(|| name.clone())
}

/// Target runtime storage settings, including changes made by the compiling
/// workspace itself. `NO_OUTPUT` workspaces have no target runtime to initialize.
pub(crate) fn runtime_storage_setting(
    shared: &SharedWorkspaces,
    id: i64,
    default_size: i64,
) -> Option<(bool, i64)> {
    let reg = shared.borrow();
    let settings = &reg.list.get(id as usize)?.settings;

    Some((
        settings.output_type != OutputType::NoOutput,
        settings.temporary_storage_size.unwrap_or(default_size),
    ))
}

/// The `remap_import` and `provide_import` rules of workspace `id`, for the compiler that is
/// resolving its imports.
pub fn import_rules(
    shared: &SharedWorkspaces,
    id: i64,
) -> (Vec<(String, String, String)>, Vec<ProvidedImport>) {
    let reg = shared.borrow();

    match reg.list.get(id as usize) {
        Some(ws) => (ws.remaps.clone(), ws.provided.clone()),
        None => (Vec::new(), Vec::new()),
    }
}

/// Header records `compiler_make_procedure_live` named for workspace `id` since last asked.
pub fn take_live_requests(shared: &SharedWorkspaces, id: i64) -> Vec<i64> {
    let mut reg = shared.borrow_mut();

    match reg.list.get_mut(id as usize) {
        Some(ws) => std::mem::take(&mut ws.live),
        None => Vec::new(),
    }
}

/// Sources added to workspace `id` by its own compile-time code, for the
/// compiler that is building it (`Compiler::pull_workspace_sources`).
pub fn take_own_sources(shared: &SharedWorkspaces, id: i64) -> Vec<ProgramSource> {
    let mut reg = shared.borrow_mut();
    let running = reg.current_id() == id;

    match reg.list.get_mut(id as usize) {
        Some(ws) if running && ws.stage != Stage::Done => std::mem::take(&mut ws.pending),
        _ => Vec::new(),
    }
}

/// The module search path of a workspace: the folders its build program set (`Build_Options.import_path`), then
/// those of `defaults` they do not name, or `defaults` alone when the program set none.
pub(super) fn import_search_path(settings: &BuildSettings, defaults: &[PathBuf]) -> Vec<PathBuf> {
    let Some(set) = &settings.import_paths else {
        return defaults.to_vec();
    };
    let mut paths = set.clone();

    for default in defaults {
        if !paths.contains(default) {
            paths.push(default.clone());
        }
    }

    paths
}

/// A compiler for workspace `id` with its build settings applied.
pub(super) fn new_compiler(shared: &SharedWorkspaces, id: i64) -> Result<Box<Compiler>, String> {
    let (settings, mut options, fs, host) = {
        let mut reg = shared.borrow_mut();
        let settings = reg.ws(id)?.settings.clone();
        let options = reg.env.options.clone();
        let os = settings.os.unwrap_or(options.os());
        let host = (reg.env.make_host)(os, options.layout().is_foreign_memory());

        (settings, options, reg.env.fs.clone(), host)
    };

    // A metaprogram sees its workspace's checked bodies (intercepted messages) and may run what
    // it builds: only the editor's own program leaves library bodies unchecked.
    options.defer_library_bodies = false;

    options.import_paths = import_search_path(&settings, options.import_paths());

    if let Some(os) = settings.os {
        options.os = os;
    }

    if let Some(cpu) = settings.cpu {
        options.cpu = cpu;
    }

    // The triple says the OS, CPU and data layout, and wins over `os_target` and `cpu_target`,
    // which a metaprogram that only read the options back still holds at the host's values.
    if let Some(target) = settings.llvm_target {
        target.apply(&mut options);
    }

    if let Some(size) = settings.temporary_storage_size {
        options.temporary_storage_size = size;
    }

    // Compile-time code always runs with the runtime checks and stack traces: a check the
    // options turn off is taken out of the written code only (`profile::turn_off_checks`). A
    // check level the options raise or keep on is lowered as asked.
    if settings.array_bounds_check == Some(true) {
        options.array_bounds_check = true;
    }

    if settings.null_pointer_check == Some(true) {
        options.null_pointer_check = true;
    }

    if let Some(check) = settings.arithmetic_overflow_check.filter(|&c| c != 0) {
        options.arithmetic_overflow_check = check;
    }

    if let Some(check) = settings.cast_bounds_check.filter(|&c| c != 0) {
        options.cast_bounds_check = check;
    }

    if settings.stack_trace == Some(true) {
        options.stack_trace = true;
    }

    if let Some(debug) = settings.emit_debug_info {
        options.debug_info &= debug;
    }

    if let Some(mode) = settings.dead_code_elimination {
        options.dead_code = mode;
    }

    if !settings.entry_point_name.is_empty() {
        options.entry_point.clone_from(&settings.entry_point_name);
    }

    if let Some(which) = &settings.runtime_support_definitions {
        if options.os() == TargetOs::None && *which == RuntimeSupport::EntryPointAndInit {
            return Err("`runtime_support_definitions = .ENTRY_POINT_AND_INIT` defines a system entry point, and a freestanding target (`os_target = .NONE`) has none\nhelp: use `.ONLY_INIT` (or `.AUTO`), or `.OMIT` to write the start-up code yourself".into());
        }

        // AUTO and ENTRY_POINT_AND_INIT: both; ONLY_INIT: the program has its own entry point.
        options.runtime_entry_point =
            !matches!(which, RuntimeSupport::OnlyInit | RuntimeSupport::Omit);
        options.runtime_initialization = *which != RuntimeSupport::Omit;
    }

    if let Some(on) = settings.backtrace_on_crash {
        // WebAssembly has no signals to catch (`docs/spec/modules/build-system.md`).
        options.backtrace_on_crash = on && options.os() != TargetOs::Wasm;
    }

    let mut compiler = Box::new(Compiler::new(options, fs));

    compiler.ct.interp.set_host(host);
    compiler.meta.workspace = id;
    compiler.attach_workspaces(shared);
    let observer = shared.borrow_mut().env.observer.take();

    if let Some(mut o) = observer {
        o.created(&mut compiler);
        shared.borrow_mut().env.observer = Some(o);
    }

    Ok(compiler)
}

pub(super) fn record_event(kind: i64, record: i64) -> Event {
    Event {
        kind,
        ints: vec![record],
        strings: Vec::new(),
    }
}

pub(super) fn phase(p: i64) -> Event {
    Event {
        kind: EVENT_PHASE,
        ints: vec![p, 0],
        strings: Vec::new(),
    }
}
