//! A build profile handed to jaic as data (`-build_settings`): which workspaces received it, and
//! the warning for a profile that reached no output (`docs/tools/build-profiles.md`).
//!
//! jaic applies none of the profile's settings itself. `apply_build_profile`
//! (`stdlib/Extensions/Build_Settings`) writes them into a `Build_Options`: jaic's settings prelude
//! for the main file, the `+Plugin` metaprogram and `Default_Metaprogram` for their target, and a
//! build metaprogram for the workspaces it creates. A workspace received the profile when its
//! options were set from a workspace that called `apply_build_profile`.
use jacket_config::profile::Data;

use super::{BuildSettings, SharedWorkspaces, Workspaces};
use crate::diagnostics::{Code, Diagnostic};
use crate::fxhash::HashSet;
use crate::ir;
use crate::sema::Compiler;
use crate::source::Span;

/// The profile of this build and where it went.
#[derive(Default)]
pub(crate) struct ProfileState {
    pub(crate) data: Option<Data>,
    /// The workspaces whose compile-time code called `apply_build_profile`.
    appliers: HashSet<i64>,
    /// The workspaces whose options one of `appliers` set.
    received: HashSet<i64>,
    /// Outputs the created workspaces wrote.
    outputs: usize,
    /// Of those, the outputs of workspaces in `received`.
    reached: usize,
}

impl Workspaces {
    /// Makes `data` the build's profile, which `build_settings()` reports.
    pub fn set_build_settings(shared: &SharedWorkspaces, data: Option<Data>) {
        shared.borrow_mut().profile.data = data;
    }

    /// The build's profile, if one was given.
    pub fn build_settings(&self) -> Option<&Data> {
        self.profile.data.as_ref()
    }

    /// Records that the running workspace called `apply_build_profile`.
    pub(crate) fn note_build_settings_applied(shared: &SharedWorkspaces) {
        let mut reg = shared.borrow_mut();
        let id = reg.current_id();

        reg.profile.appliers.insert(id);
    }

    /// Records that the running workspace set the options of `target`.
    pub(crate) fn note_options_set(shared: &SharedWorkspaces, target: i64) {
        let mut reg = shared.borrow_mut();

        if reg.profile.appliers.contains(&reg.current_id()) {
            reg.profile.received.insert(target);
        }
    }

    /// Records that workspace `id` wrote its output.
    pub(crate) fn note_output_written(shared: &SharedWorkspaces, id: i64) {
        let state = &mut shared.borrow_mut().profile;

        state.outputs += 1;

        if state.received.contains(&id) || state.appliers.contains(&id) {
            state.reached += 1;
        }
    }

    /// The warning for a profile that changes the settings, when workspaces wrote output and
    /// none of them received the profile (`unapplied-build-profile`). Call it once every
    /// workspace has written its output.
    pub fn unapplied_build_profile(&self) -> Option<Diagnostic> {
        let state = &self.profile;
        let data = state.data.as_ref()?;

        if state.reached > 0 || state.outputs == 0 || !data.changes_settings() {
            return None;
        }

        Some(
            Diagnostic::new(
                Code::UnappliedBuildProfile,
                Span::NONE,
                if data.profile.is_empty() {
                    "the build settings the command line chose reached no workspace that wrote output".to_string()
                } else {
                    format!(
                        "build profile `{}` reached no workspace that wrote output",
                        data.profile
                    )
                },
            )
            .with_note(
                Span::NONE,
                "the workspaces that wrote output had their options set by a metaprogram that did not call `apply_build_profile`, so they built with its settings",
            )
            .with_help(
                "call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`",
            ),
        )
    }
}

/// Takes the runtime checks and stack traces `settings` turn off out of the program `compiler`
/// lowered, before it is written or run as the program. Lowering keeps every check, so
/// compile-time code always runs with them; only the code a workspace writes out goes without.
pub fn turn_off_checks(compiler: &mut Compiler, settings: &BuildSettings) {
    let off = ir::Checks {
        bounds: settings.array_bounds_check == Some(false),
        null_pointer: settings.null_pointer_check == Some(false),
        cast: settings.cast_bounds_check == Some(0),
        overflow: settings.arithmetic_overflow_check == Some(0),
    };

    compiler.turn_off_runtime_checks(off, settings.stack_trace == Some(false));
}
