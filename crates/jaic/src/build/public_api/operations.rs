//! Public compiler operations share the workspace engine and declaration-driven ABI.
use std::sync::Arc;

use super::abi::{put_string, put_view, string};
use super::{Binding, Operation, Schema};
use crate::shared::Borrow;
use crate::{
    build::{SharedWorkspaces, Workspaces, engine},
    fxhash::HashMap,
    interp::{Interp, Rets, Trap},
    ir,
    types::TypeId,
};

#[derive(Default)]
pub(crate) struct State {
    pub builder: Option<usize>,
    pub planned: crate::fxhash::HashSet<u64>,
    /// The schemas every record type of which is in `planned`, so building a record asks nothing
    /// of them again.
    pub planned_schemas: Vec<Arc<Schema>>,
    pub intercepted: Vec<i64>,
    pub cursor: usize,
    pub finished: Vec<i64>,
    pub link_phases: HashMap<i64, (u64, TypeId, Arc<Schema>)>,
    pub schemas: Vec<super::binding::Shared>,
}

pub(super) struct Call<'a> {
    pub binding: &'a Binding,
    pub args: &'a [u64],
    pub program: &'a ir::Program,
    pub shared: SharedWorkspaces,
}

impl Call<'_> {
    pub(super) fn arg(&self, index: usize) -> u64 {
        self.args[index + usize::from(self.binding.context)]
    }

    pub(super) fn schema(&self) -> &Schema {
        &self.binding.schema
    }

    pub(super) fn result(&self, index: usize) -> Result<(u64, TypeId), Trap> {
        let Some(&(ty, memory)) = self.binding.returns.get(index) else {
            return Err(Trap::new("compiler operation result signature mismatch"));
        };

        if !memory {
            return Err(Trap::new("compiler operation requires an aggregate result"));
        }

        let offset = usize::from(self.binding.context)
            + self.binding.parameters.len()
            + self.binding.returns[..index]
                .iter()
                .filter(|(_, memory)| *memory)
                .count();
        Ok((self.args[offset], ty))
    }

    pub(super) fn workspace(&self, index: usize) -> Result<i64, Trap> {
        let id = self.arg(index) as i64;
        let id = if id == -1 || id == 0 {
            self.shared.borrow().current_id()
        } else {
            id
        };

        self.shared.borrow_mut().ws(id).map_err(Trap::new)?;
        Ok(id)
    }

    /// The engine's registry.
    pub(super) fn registry(&self) -> Borrow<'_, Workspaces> {
        self.shared.borrow_mut()
    }

    /// The `string` argument `index`.
    pub(super) fn string(&self, interp: &Interp, index: usize) -> Result<String, Trap> {
        string(interp, self.arg(index))
    }

    pub(super) fn field(
        &self,
        record: TypeId,
        address: u64,
        path: &str,
    ) -> Result<(u64, TypeId), Trap> {
        let mut at = address;
        let mut ty = record;

        for name in path.split('.') {
            let (offset, field) = self.schema().field(ty, name)?;

            at += offset;
            ty = field;
        }

        Ok((at, ty))
    }

    /// Whether `record` has the field `path`, which a program's own copy of a compiler record
    /// lacks when it was written for a compiler that did not have the field yet.
    pub(super) fn has_field(&self, record: TypeId, path: &str) -> bool {
        self.field(record, 0, path).is_ok()
    }

    pub(super) fn number(
        &self,
        interp: &Interp,
        record: TypeId,
        address: u64,
        path: &str,
    ) -> Result<u64, Trap> {
        let (at, ty) = self.field(record, address, path)?;
        self.schema().read_number(interp, ty, at)
    }

    pub(super) fn set_number(
        &self,
        interp: &mut Interp,
        record: TypeId,
        address: u64,
        path: &str,
        value: u64,
    ) -> Result<(), Trap> {
        let (at, ty) = self.field(record, address, path)?;
        self.schema().write_number(interp, ty, at, value)
    }

    pub(super) fn text(
        &self,
        interp: &Interp,
        record: TypeId,
        address: u64,
        path: &str,
    ) -> Result<String, Trap> {
        string(interp, self.field(record, address, path)?.0)
    }

    pub(super) fn location_path(
        &self,
        interp: &Interp,
        index: usize,
        path: String,
    ) -> Result<String, Trap> {
        // As the host names it: a sandbox on a Windows host spells the files of drive `C:`
        // `/C:/...`.
        if path.is_empty()
            || interp.host.host_path(&path).is_absolute()
            || path.as_bytes().get(1) == Some(&b':')
        {
            return Ok(path);
        }

        let file = self.text(
            interp,
            self.binding.parameters[index],
            self.arg(index),
            "fully_pathed_filename",
        )?;

        Ok(std::path::Path::new(&file)
            .parent()
            .unwrap_or(std::path::Path::new(""))
            .join(path)
            .to_string_lossy()
            .into_owned())
    }
}

pub(crate) fn call(
    binding: &Binding,
    args: &[u64],
    program: &ir::Program,
    interp: &mut Interp,
) -> Result<Rets, Trap> {
    let shared = interp
        .workspaces()
        .ok_or_else(|| Trap::new("this build has no compiler workspaces (Compiler module)"))?;

    // Hooks reach the compiler, which only the thread holding the baton may touch.
    #[cfg(not(target_arch = "wasm32"))]
    debug_assert!(
        interp.holds_baton(),
        "{:?} called without the baton",
        binding.operation
    );

    if interp.in_host_twin && binding.operation.needs_target() {
        interp.twin_declined = true;
        return Err(Trap::new(
            "this operation needs the target program, not the host twin",
        ));
    }

    if binding.operation.is_effect() {
        interp.effects += 1;
    }

    binding.operation.note_unit_event(&mut interp.unit_events);

    let cx = Call {
        binding,
        args,
        program,
        shared,
    };

    use Operation::{
        AddDataSegment, AddFile, AddGlobalData, AddLibraryDirectory, AddString, AddStringToModule,
        BasePath, BeginIntercept, BuildSettingsApplied, CommandLine, CreateWorkspace,
        CurrentWorkspace, CustomLinkComplete, DestroyWorkspace, DeveloperDebug, EndIntercept,
        GetCode, GetNodes, GetOptions, GetType, LoadedSource, LoopVariable, MakeLive,
        MemoryBreakpoint, ModifyProcedure, Name, ProvideImport, ReadBuildSettings, RemapImport,
        Report, RootType, RuntimeInfo, SetOptions, SetOptionsDuringCompile, SetTypeInfoFlags,
        SetWorkspaceStatus, StructLocation, TypeTable, Version, WaitForMessage,
    };

    match binding.operation {
        CreateWorkspace => {
            let name = cx.string(interp, 0)?;
            Ok(Rets::one(cx.registry().create_workspace(name) as u64))
        }
        DestroyWorkspace => {
            let id = cx.workspace(0)?;

            cx.registry().destroy_workspace(id).map_err(Trap::new)?;
            Ok(Rets::default())
        }
        CurrentWorkspace => Ok(Rets::one(cx.shared.borrow().current_id() as u64)),
        Name => {
            let id = cx.workspace(0)?;
            let name = cx.registry().workspace(id)?.name.clone();

            put_string(interp, cx.result(0)?.0, name.as_bytes())?;
            Ok(Rets::default())
        }
        GetType => Ok(Rets::one(cx.arg(0))),
        LoopVariable => {
            // Any other code has no name of its own for `it`.
            let name = interp
                .loop_variables
                .get(&(cx.arg(0) as usize))
                .map_or("it", |name| name.as_str())
                .to_string();

            put_string(interp, cx.result(0)?.0, name.as_bytes())?;
            Ok(Rets::default())
        }
        GetOptions | SetOptions | SetOptionsDuringCompile => super::options::call(&cx, interp),
        AddFile => {
            let path = cx.location_path(interp, 2, cx.string(interp, 0)?)?;

            engine::add_source(&cx.shared, interp, cx.workspace(1)?, path, true)?;
            Ok(Rets::default())
        }
        AddString => {
            let ws = cx.workspace(1)?;
            let text = cx.string(interp, 0)?;

            if engine::code_is_null(interp, cx.arg(2)) {
                engine::add_source(&cx.shared, interp, ws, text, false)?;
            } else {
                if cx.arg(2) >= interp.codes.len() as u64 {
                    return Err(Trap::new("add_build_string: invalid Code scope"));
                }

                let code = crate::sema::value::CodeId(cx.arg(2) as u32);

                cx.registry().add_string_to_code(ws, text, code)?;
            }

            Ok(Rets::default())
        }
        AddStringToModule => super::records::add_string(&cx, interp),
        AddLibraryDirectory => {
            crate::interp::add_library_dir(interp.host.host_path(&cx.string(interp, 0)?));
            Ok(Rets::default())
        }
        RemapImport => {
            let ws = cx.workspace(0)?;
            let rule = (
                cx.string(interp, 1)?,
                cx.string(interp, 2)?,
                cx.string(interp, 3)?,
            );

            cx.registry().remap_import(ws, rule)?;
            Ok(Rets::default())
        }
        ProvideImport => super::records::provide_import(&cx, interp),
        SetTypeInfoFlags => {
            engine::set_type_info_flags(interp, cx.arg(0), cx.arg(1) as u32)?;
            Ok(Rets::default())
        }
        SetWorkspaceStatus => {
            let ws = cx.workspace(1)?;

            cx.registry().set_status(ws, cx.arg(0))?;
            Ok(Rets::default())
        }
        BeginIntercept => {
            let ws = cx.workspace(0)?;

            if ws == cx.shared.borrow().current_id() {
                return Err(Trap::new("a workspace cannot wait for its own compilation"));
            }

            if !interp.public_api_state.intercepted.contains(&ws) {
                interp.public_api_state.intercepted.push(ws);
            }

            interp.public_api_state.finished.retain(|&id| id != ws);
            cx.registry().begin_intercept(ws, cx.arg(1) as i64)?;
            Ok(Rets::default())
        }
        EndIntercept => {
            let ws = cx.workspace(0)?;

            interp.public_api_state.intercepted.retain(|&id| id != ws);
            cx.registry().end_intercept(ws)?;
            Ok(Rets::default())
        }
        WaitForMessage | CustomLinkComplete => super::messages::call(&cx, interp),
        GetNodes | GetCode | RootType | MakeLive | ModifyProcedure => {
            super::records::call(&cx, interp)
        }
        TypeTable => {
            let (table, count) = engine::type_table(&cx.shared, interp, cx.workspace(0)?)?;

            put_view(interp, cx.result(0)?.0, count, table)?;
            Ok(Rets::default())
        }
        RuntimeInfo => {
            let ws = cx.workspace(0)?;
            let (at, ty) = cx.result(0)?;
            let (table, count) = engine::type_table(&cx.shared, interp, ws)?;

            put_view(interp, cx.field(ty, at, "type_table")?.0, count, table)?;
            let data = engine::runtime_data(&cx.shared, interp, cx.program, ws)?;

            cx.set_number(interp, ty, at, "global_data_info", data)?;
            Ok(Rets::default())
        }
        AddDataSegment => {
            let name = bytes_of(interp, cx.arg(0))?;
            let handle = engine::data_segment(
                &cx.shared,
                interp,
                name,
                cx.arg(1) as u32,
                i64::from(cx.arg(2) as i32),
                cx.workspace(3)?,
            )?;

            Ok(vec![handle, 0].into())
        }
        AddGlobalData => {
            let ws = cx.workspace(3)?;
            let data = bytes_of(interp, cx.arg(0))?;
            let address =
                engine::global_data(&cx.shared, interp, ws, &data, cx.arg(1) as u16, cx.arg(2))?;

            put_view(interp, cx.result(0)?.0, data.len() as u64, address)?;
            Ok(Rets::default())
        }
        Report => {
            let (message, location, mode) = if binding.parameters.len() == 3 {
                let ty = binding.parameters[1];
                let at = cx.arg(1);
                let location = (
                    cx.text(interp, ty, at, "fully_pathed_filename")?,
                    cx.number(interp, ty, at, "line_number")?,
                    cx.number(interp, ty, at, "character_number")?,
                );

                (cx.string(interp, 0)?, location, cx.arg(2))
            } else {
                let location = (cx.string(interp, 0)?, cx.arg(1), cx.arg(2));
                (cx.string(interp, 3)?, location, cx.arg(4))
            };

            engine::report(&cx.shared, &message, location, mode)?;
            Ok(Rets::default())
        }
        Version => {
            let text = crate::build::compiler_version();

            keep_string(&cx, interp, cx.result(0)?.0, text.as_bytes())?;

            if cx.arg(0) != 0 {
                let ty = cx.schema().pointed(binding.parameters[0])?;
                let version = crate::build::LANGUAGE_VERSION;

                for (name, value) in ["major", "minor", "micro"]
                    .into_iter()
                    .zip([version.0, version.1, version.2])
                {
                    cx.set_number(interp, ty, cx.arg(0), name, u64::from(value))?;
                }
            }

            Ok(Rets::default())
        }
        LoadedSource => {
            let wanted = cx.string(interp, 0)?;
            let text = interp.sources.as_ref().and_then(|sources| {
                sources
                    .find_in_build(|path| crate::paths::program_path(&path.to_string()) == wanted)
            });

            // Empty for a file the build has not loaded.
            keep_string(
                &cx,
                interp,
                cx.result(0)?.0,
                text.as_deref().unwrap_or_default().as_bytes(),
            )?;
            Ok(Rets::default())
        }
        BasePath => {
            let base = cx.shared.borrow().base_path();

            keep_string(&cx, interp, cx.result(0)?.0, base.as_bytes())?;
            Ok(Rets::default())
        }
        CommandLine => {
            let values = cx.shared.borrow().env.command_line.clone();

            put_strings(interp, cx.result(0)?.0, &values)?;
            Ok(Rets::default())
        }
        ReadBuildSettings => build_settings(&cx, interp),
        BuildSettingsApplied => {
            Workspaces::note_build_settings_applied(&cx.shared);
            Ok(Rets::default())
        }
        StructLocation => {
            if cx.workspace(0)? != cx.shared.borrow().current_id() {
                return Err(Trap::new(
                    "foreign workspace struct locations require matching descriptors",
                ));
            }

            // An unknown struct's location is zero.
            let (at, ty) = cx.result(0)?;
            let (line, column) = match engine::struct_location(interp, cx.arg(1)) {
                Some((path, line, column)) => {
                    let file = cx.field(ty, at, "fully_pathed_filename")?.0;

                    keep_string(&cx, interp, file, path.as_bytes())?;
                    (u64::from(line), u64::from(column))
                }
                None => (0, 0),
            };

            cx.set_number(interp, ty, at, "line_number", line)?;
            cx.set_number(interp, ty, at, "character_number", column)?;
            Ok(Rets::default())
        }
        MemoryBreakpoint => Err(Trap::new(
            "compiler memory breakpoints are unavailable in this compiler",
        )),
        DeveloperDebug => Err(Trap::new(
            "developer_debug requires compiler debugger support, which is unavailable",
        )),
    }
}

/// The bytes of the `string` at `at`.
fn bytes_of(interp: &Interp, at: u64) -> Result<Vec<u8>, Trap> {
    let (count, data) = super::abi::view(interp, at)?;
    let count = usize::try_from(count).map_err(|_| Trap::new("invalid string size"))?;

    super::abi::bytes(interp, data, count)
}

/// Store `text` as a `string` at `at`, its bytes owned by the registry for the whole build.
/// `jaic_build_settings`: fills the `Build_Profile` record with the build's profile and returns
/// whether there is one (`stdlib/Extensions/Build_Profile`).
fn build_settings(cx: &Call, interp: &mut Interp) -> Result<Rets, Trap> {
    let Some(data) = cx.shared.borrow().build_settings().cloned() else {
        return Ok(Rets::one(0));
    };
    let at = cx.arg(0);
    let ty = cx.schema().pointed(cx.binding.parameters[0])?;
    let backend = match data.backend {
        jacket_config::profile::Backend::Auto => 0,
        jacket_config::profile::Backend::Llvm => 1,
        jacket_config::profile::Backend::Cranelift => 2,
        jacket_config::profile::Backend::Direct => 3,
    };

    for (name, text) in [
        ("profile", Some(&data.profile)),
        ("output_path", data.output_path.as_ref()),
        ("intermediate_path", data.intermediate_path.as_ref()),
    ] {
        if let Some(text) = text {
            keep_string(cx, interp, cx.field(ty, at, name)?.0, text.as_bytes())?;
        }
    }

    cx.set_number(interp, ty, at, "opt_level", u64::from(data.opt_level.0))?;
    cx.set_number(
        interp,
        ty,
        at,
        "runtime_checks",
        u64::from(data.runtime_checks),
    )?;
    cx.set_number(interp, ty, at, "debug_info", u64::from(data.debug_info))?;
    cx.set_number(interp, ty, at, "strip", u64::from(data.strip))?;
    cx.set_number(interp, ty, at, "backend", backend)?;
    put_strings(interp, cx.field(ty, at, "jaic_flags")?.0, &data.jaic_flags)?;
    Ok(Rets::one(1))
}

fn keep_string(cx: &Call, interp: &mut Interp, at: u64, text: &[u8]) -> Result<(), Trap> {
    let (count, data) = cx.registry().keep_string(interp, text);
    put_view(interp, at, count, data)
}

pub(super) fn put_strings(interp: &mut Interp, at: u64, strings: &[String]) -> Result<(), Trap> {
    let view = interp.data_layout().builtins().view;
    let array = interp.register_data_global(
        &vec![0; strings.len() * view.size as usize],
        view.align,
        false,
        1,
    )?;

    for (index, text) in strings.iter().enumerate() {
        put_string(interp, array + index as u64 * view.size, text.as_bytes())?;
    }

    put_view(interp, at, strings.len() as u64, array)
}
