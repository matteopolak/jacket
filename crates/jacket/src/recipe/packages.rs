//! The note for a system header that a recipe's build does not find: what to install for it.
use std::collections::BTreeMap;

use jaic_toolchain::package::PackageManager;
use serde::{Deserialize, Serialize};

/// A header's entry in a recipe's `[packages]`: the package that has it, as each manager names it.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Packages {
    pub apt: String,
    pub dnf: String,
    pub pacman: String,
}

/// `error`, the output of a failed build, with a note for each header of `packages` that it says
/// is missing.
pub(super) fn note(
    mut error: String,
    packages: &BTreeMap<String, Packages>,
    manager: Option<PackageManager>,
) -> String {
    let mut notes = String::new();

    for (header, names) in packages {
        // As gcc, clang (and libclang) and Microsoft's compiler say it.
        let said = [
            format!("fatal error: {header}: No such file"),
            format!("'{header}' file not found"),
            format!("Cannot open include file: '{header}'"),
        ];

        if !said.iter().any(|said| error.contains(said.as_str())) {
            continue;
        }

        let known = manager.and_then(|manager| {
            let name = match manager {
                PackageManager::Apt => &names.apt,
                PackageManager::Dnf => &names.dnf,
                PackageManager::Pacman => &names.pacman,
                PackageManager::Brew | PackageManager::Winget => return None,
            };

            (!name.is_empty()).then(|| manager.install(name))
        });
        let next = known.map_or_else(
            || format!("install the package Debian calls `{}`", names.apt),
            |command| format!("run `{command}`"),
        );

        notes.push_str(&format!("\nnote: the header <{header}> is missing; {next}"));
    }

    error.push_str(&notes);

    error
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::Recipe;

    fn table(header: &str) -> BTreeMap<String, Packages> {
        let names = Packages {
            apt: "libthing-dev".into(),
            dnf: "thing-devel".into(),
            pacman: String::new(),
        };

        [(header.to_string(), names)].into()
    }

    #[cfg(unix)]
    #[test]
    fn a_header_the_compiler_does_not_find_names_the_command_that_installs_it() {
        let folder = test_support::TempDir::new("jacket-packages");

        std::fs::create_dir_all(&folder).unwrap();
        let unit = folder.join("unit.c");

        std::fs::write(&unit, "#include <jacket/no-such-header.h>\n").unwrap();
        let mut compile = std::process::Command::new("cc");

        compile.arg("-fsyntax-only").arg(&unit);
        let said = crate::recipe::compile::run(&mut compile, "compiling unit.c").unwrap_err();
        let text = note(
            said,
            &table("jacket/no-such-header.h"),
            Some(PackageManager::Apt),
        );

        assert!(
            text.ends_with(
                "\nnote: the header <jacket/no-such-header.h> is missing; run `apt install libthing-dev`"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_manager_with_no_name_for_the_package_gets_the_package_and_no_command() {
        let error =
            "x.c(1): fatal error C1083: Cannot open include file: 'a/b.h': none".to_string();

        for manager in [Some(PackageManager::Pacman), None] {
            let text = note(error.clone(), &table("a/b.h"), manager);

            assert!(
                text.ends_with("is missing; install the package Debian calls `libthing-dev`"),
                "{text}"
            );
        }

        assert_eq!(note(error.clone(), &table("a/c.h"), None), error);
    }

    /// The headers from outside the C library that each library's Linux sources include.
    #[test]
    fn the_recipes_name_a_package_for_every_system_header_they_include() {
        const X11: [&str; 10] = [
            "X11/XKBlib.h",
            "X11/Xatom.h",
            "X11/Xcursor/Xcursor.h",
            "X11/Xlib.h",
            "X11/Xmd.h",
            "X11/Xresource.h",
            "X11/cursorfont.h",
            "X11/extensions/XInput2.h",
            "X11/keysym.h",
            "GL/gl.h",
        ];

        const GLFW: [&str; 3] = [
            "X11/extensions/Xinerama.h",
            "X11/extensions/Xrandr.h",
            "X11/extensions/shape.h",
        ];

        const WAYLAND: [&str; 3] = [
            "wayland-client-core.h",
            "xkbcommon/xkbcommon.h",
            "xkbcommon/xkbcommon-compose.h",
        ];

        let sokol = [&X11[..], &["X11/Xutil.h", "alsa/asoundlib.h"]].concat();
        let glfw = [&X11[..9], &GLFW[..], &WAYLAND[..]].concat();
        let raylib = [&X11[..], &GLFW[..]].concat();

        for (name, headers) in [("sokol", sokol), ("glfw", glfw), ("raylib", raylib)] {
            let packages = Recipe::shipped(name).unwrap().file.packages;
            let listed: Vec<&str> = packages.keys().map(String::as_str).collect();
            let mut headers = headers;

            headers.sort_unstable();
            assert_eq!(listed, headers, "{name}");

            for (header, names) in &packages {
                assert!(
                    !names.apt.is_empty() && !names.dnf.is_empty() && !names.pacman.is_empty(),
                    "{name}: {header}"
                );
            }
        }
    }
}
