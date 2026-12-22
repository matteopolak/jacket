//! The public #compiler contract, independent of the selected standard library's bodies.
mod abi;
mod binding;
mod convert;
mod messages;
mod operations;
mod options;
mod records;

pub(crate) use abi::{Binding, Field, Kind, Layout, Schema};
pub(crate) use binding::bind;
pub(crate) use messages::read_by_filter;
pub(crate) use operations::{State, call};

use crate::macros::raw_enum;

raw_enum! {
pub enum Operation by name {
    CreateWorkspace = "compiler_create_workspace",
    DestroyWorkspace = "compiler_destroy_workspace",
    CurrentWorkspace = "get_current_workspace",
    Name = "get_name",
    GetOptions = "get_build_options" | "get_build_options_unowned",
    SetOptions = "set_build_options",
    SetOptionsDuringCompile = "set_build_options_dc",
    AddFile = "add_build_file",
    AddString = "add_build_string_scoped_by_code" | "add_build_string",
    AddStringToModule = "add_build_string_scoped_by_message",
    Report = "compiler_report",
    Version = "compiler_get_version_info",
    CommandLine = "get_toplevel_command_line",
    BasePath = "compiler_get_base_path",
    AddLibraryDirectory = "compiler_add_library_search_directory",
    SetTypeInfoFlags = "compiler_set_type_info_flags",
    StructLocation = "compiler_get_struct_location",
    RemapImport = "remap_import",
    ProvideImport = "provide_import",
    GetNodes = "compiler_get_nodes",
    GetCode = "compiler_get_code",
    RootType = "get_root_type",
    GetType = "get_type",
    TypeTable = "get_type_table",
    MakeLive = "compiler_make_procedure_live",
    ModifyProcedure = "compiler_modify_procedure",
    BeginIntercept = "compiler_begin_intercept",
    EndIntercept = "compiler_end_intercept",
    WaitForMessage = "compiler_wait_for_message",
    SetWorkspaceStatus = "compiler_set_workspace_status",
    CustomLinkComplete = "compiler_custom_link_command_is_complete",
    AddDataSegment = "add_data_segment",
    AddGlobalData = "add_global_data",
    RuntimeInfo = "get_runtime_info",
    MemoryBreakpoint = "compiler_set_memory_breakpoint",
    DeveloperDebug = "developer_debug",
    ReadBuildSettings = "jaic_build_settings",
    BuildSettingsApplied = "jaic_build_settings_applied",
}
}

impl Operation {
    /// Whether the operation changes something a compile-time run can observe, so the run
    /// cannot be repeated (`Interp::effects`). Waiting for a message counts only when it steps
    /// a workspace (`messages::call`).
    fn is_effect(self) -> bool {
        !matches!(
            self,
            Self::CurrentWorkspace
                | Self::Name
                | Self::GetType
                | Self::GetNodes
                | Self::GetCode
                | Self::RootType
                | Self::TypeTable
                | Self::RuntimeInfo
                | Self::Version
                | Self::BasePath
                | Self::CommandLine
                | Self::ReadBuildSettings
                | Self::StructLocation
                | Self::WaitForMessage
                | Self::MemoryBreakpoint
                | Self::DeveloperDebug
        )
    }

    /// Whether the operation reads the records it is given beyond the members the program names,
    /// or gives the program the descriptions of types it does not name: a tree handed back is
    /// spelled from every member, and a type table describes the records too.
    pub(crate) fn sees_whole_records(self) -> bool {
        matches!(
            self,
            Self::GetCode | Self::ModifyProcedure | Self::TypeTable | Self::RuntimeInfo
        )
    }

    /// Whether the operation reads or changes state that belongs to the program being built
    /// (its type table, the type info flags and the global data it is made of). A host twin
    /// holds its own copy of that state, so a run that needs it stays on the target compiler.
    pub(crate) fn needs_target(self) -> bool {
        matches!(
            self,
            Self::SetTypeInfoFlags
                | Self::AddDataSegment
                | Self::AddGlobalData
                | Self::RuntimeInfo
                | Self::TypeTable
        )
    }

    /// Tells the module cache's detector what the operation does to the module that called it:
    /// code handed out is `code-export`, any other operation outside the read-only list
    /// (`get_build_options` is on it) is `compiler-api`.
    fn note_unit_event(self, events: &mut crate::interp::unit_events::UnitEvents) {
        if matches!(self, Self::GetNodes | Self::GetCode) {
            events.code_export();
        } else if self.is_effect() && self != Self::GetOptions {
            events.compiler_api(self.name());
        }
    }

    fn records(self) -> bool {
        matches!(
            self,
            Self::GetNodes
                | Self::GetCode
                | Self::RootType
                | Self::MakeLive
                | Self::ModifyProcedure
                | Self::WaitForMessage
                | Self::ProvideImport
                | Self::AddStringToModule
        )
    }
}
