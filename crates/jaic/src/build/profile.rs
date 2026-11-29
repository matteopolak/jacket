//! A build profile handed to jaic as data (`-build_profile`): what reaches which workspace, and
//! the warning for a profile that reached none (`docs/tools/build-profiles.md`).
//!
//! The top-level program gets the profile when its code is generated, so a metaprogram (whose
//! own output is off by then) never builds with it. A workspace a metaprogram creates gets it
//! through `apply_build_profile` (`stdlib/Extensions/Build_Profile`), which marks it applied.
use jacket_config::profile::Data;

use super::{BuildSettings, SharedWorkspaces, Workspaces};
use crate::builtin_keys::BitcodeOptimization;
use crate::diagnostics::{Code, Diagnostic};
use crate::ir;
use crate::source::Span;

/// The profile of this build and whether it reached a workspace.
#[derive(Default)]
pub(crate) struct ProfileState {
    pub(crate) data: Option<Data>,
    /// `apply_build_profile` ran, or the profile went into a workspace that writes output.
    pub(crate) applied: bool,
    /// Outputs the created workspaces wrote.
    pub(crate) outputs: usize,
}

impl Workspaces {
    /// Makes `data` the build's profile, which `build_profile()` reports.
    pub fn set_build_profile(shared: &SharedWorkspaces, data: Option<Data>) {
        shared.borrow_mut().profile.data = data;
    }

    /// The build's profile, if one was given.
    pub fn build_profile(&self) -> Option<&Data> {
        self.profile.data.as_ref()
    }

    /// Records that the profile reached a workspace.
    pub fn mark_build_profile_applied(shared: &SharedWorkspaces) {
        shared.borrow_mut().profile.applied = true;
    }

    /// The warning for a profile that changes the settings, when created workspaces wrote output
    /// and none of them received it (`unapplied-build-profile`). Call it once the top-level
    /// program is known to write nothing.
    pub fn unapplied_build_profile(&self) -> Option<Diagnostic> {
        let state = &self.profile;
        let data = state.data.as_ref()?;

        if state.applied || state.outputs == 0 || !data.changes_settings() {
            return None;
        }

        Some(
            Diagnostic::new(
                Code::UnappliedBuildProfile,
                Span::NONE,
                format!(
                    "build profile `{}` reached no workspace that wrote output",
                    data.name
                ),
            )
            .with_note(
                Span::NONE,
                "the metaprogram turned its own output off, so the program it builds starts from the default settings",
            )
            .with_help(
                "call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`",
            ),
        )
    }
}

/// `settings` with what `data` asks for in each field they leave unset; the fields already set
/// (by the command line or the program itself) stay. Returns the runtime checks the profile turned
/// off, and whether it turned off stack traces.
pub fn fill_unset(settings: &mut BuildSettings, data: &Data) -> (ir::Checks, bool) {
    let mut off = ir::Checks::default();
    let mut traces = false;

    if settings.optimization == BitcodeOptimization::Unset {
        settings.optimization = level(data);
    }

    if !data.runtime_checks {
        if settings.array_bounds_check.is_none() {
            settings.array_bounds_check = Some(false);
            off.bounds = true;
        }

        if settings.null_pointer_check.is_none() {
            settings.null_pointer_check = Some(false);
            off.null_pointer = true;
        }

        if settings.cast_bounds_check.is_none() {
            settings.cast_bounds_check = Some(0);
            off.cast = true;
        }

        if settings.arithmetic_overflow_check.is_none() {
            settings.arithmetic_overflow_check = Some(0);
            off.overflow = true;
        }

        if settings.stack_trace.is_none() {
            settings.stack_trace = Some(false);
            traces = true;
        }
    }

    if !data.debug_info && settings.emit_debug_info.is_none() {
        settings.emit_debug_info = Some(false);
    }

    for (slot, value) in [
        (&mut settings.output_path, &data.output_path),
        (&mut settings.intermediate_path, &data.intermediate_path),
    ] {
        if slot.is_empty()
            && let Some(value) = value
        {
            slot.clone_from(value);
        }
    }

    (off, traces)
}

/// `settings` with every setting of `data`, as `apply_build_profile` gives a workspace.
pub fn apply(settings: &mut BuildSettings, data: &Data) {
    settings.optimization = level(data);
    let on = data.runtime_checks;

    settings.array_bounds_check = Some(on);
    settings.null_pointer_check = Some(on);
    settings.cast_bounds_check = Some(if on {
        2
    } else {
        0
    });
    settings.stack_trace = Some(on);

    if !on {
        settings.arithmetic_overflow_check = Some(0);
    }

    settings.emit_debug_info = Some(data.debug_info);

    if let Some(path) = &data.output_path {
        settings.output_path.clone_from(path);
    }

    if let Some(path) = &data.intermediate_path {
        settings.intermediate_path.clone_from(path);
    }
}

fn level(data: &Data) -> BitcodeOptimization {
    match data.opt_level.0 {
        0 => BitcodeOptimization::O0,
        1 => BitcodeOptimization::O1,
        2 => BitcodeOptimization::O2,
        _ => BitcodeOptimization::O3,
    }
}
