//! Starting a child process that must not open a console window.
//!
//! A Windows program with no console of its own (the editor's language server, the detached
//! update check) makes every console program it starts open a new window for it, which shows as
//! a flash. [`hidden`] starts the child with a hidden console instead, which the child's own
//! children share, so nothing opens. A child that should use the user's console (`jacket run`)
//! is started without it. Other systems have no such windows and keep the command as it is,
//! except that [`detached`] still gives the child its own process group.
use std::process::Command;

/// Makes `command`'s child run without a visible console window.
///
/// ```
/// let mut command = std::process::Command::new("curl");
/// jacket_config::console::hidden(&mut command).arg("--version");
/// ```
pub fn hidden(command: &mut Command) -> &mut Command {
    imp::apply(command, false)
}

/// Makes `command`'s child run without a console window and in its own process group, so a
/// Ctrl-C sent to this process or the terminal's does not stop it.
///
/// ```
/// let mut command = std::process::Command::new("jacket");
/// jacket_config::console::detached(&mut command).arg("internal-update-check");
/// ```
pub fn detached(command: &mut Command) -> &mut Command {
    imp::apply(command, true)
}

/// The Windows process creation flags [`hidden`] (or [`detached`]) sets; `0` on other systems.
#[must_use]
pub fn creation_flags(detached: bool) -> u32 {
    imp::flags(detached)
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    /// `CREATE_NO_WINDOW`: the child gets a hidden console. `DETACHED_PROCESS` would give it
    /// none, and then each console program it starts opens a window of its own.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    pub(super) fn flags(detached: bool) -> u32 {
        if detached {
            CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
        } else {
            CREATE_NO_WINDOW
        }
    }

    pub(super) fn apply(command: &mut Command, detached: bool) -> &mut Command {
        command.creation_flags(flags(detached))
    }
}

#[cfg(not(windows))]
mod imp {
    use std::process::Command;

    pub(super) fn flags(_detached: bool) -> u32 {
        0
    }

    pub(super) fn apply(command: &mut Command, detached: bool) -> &mut Command {
        #[cfg(unix)]
        if detached {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }

        #[cfg(not(unix))]
        let _ = detached;
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_child_still_runs() {
        let mut command = Command::new(std::env::current_exe().unwrap());

        hidden(&mut command).arg("--list");
        assert!(command.output().is_ok());
    }

    #[test]
    fn the_flags_hide_the_window_on_windows_only() {
        let hide = 0x0800_0000;
        let detached = creation_flags(true);

        if cfg!(windows) {
            assert_eq!(creation_flags(false), hide);
            assert_eq!(detached, hide | 0x0000_0200);
            // `DETACHED_PROCESS` would make each console child open its own window.
            assert_eq!(detached & 0x0000_0008, 0);
        } else {
            assert_eq!(creation_flags(false), 0);
            assert_eq!(detached, 0);
        }
    }
}
