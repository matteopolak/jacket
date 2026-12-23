//! What to run when a library jacket builds is missing for the target of a build.
use crate::target::{Target, TargetAbi, TargetOs};

/// A recipe of `tools/bindings/recipes`: its module, the systems it builds for and whether it is a library of the
/// system, with no C code to compile (build.rs).
type Recipe = (&'static str, &'static [&'static str], bool);

const RECIPES: &[Recipe] = include!(concat!(env!("OUT_DIR"), "/recipes.rs"));

/// The library of the import `name`, when it is one jacket builds: a recipe can write more modules under its own
/// (`Extensions/Bindings/Vulkan/No_Prototypes`), which are the same library.
pub(super) fn library_of(name: &str) -> Option<&str> {
    name.strip_prefix("Extensions/Bindings/")?.split('/').next()
}

/// The help for `#import "Extensions/Bindings/<module>"` with no build of the library for `target`, on a machine
/// that is `host`. A command is named only when it can work. `own_recipes`: `JACKET_RECIPES` names a folder of recipes,
/// which the table does not hold.
pub(super) fn library_help(
    module: &str,
    target: Target,
    host: Target,
    own_recipes: bool,
    file: Option<&str>,
) -> String {
    let sync = match file {
        Some(file) => format!("jacket dep sync {file}"),
        None => "jacket dep sync".to_string(),
    };
    let Some(&(_, systems, of_system)) = RECIPES.iter().find(|(name, ..)| *name == module) else {
        if !own_recipes {
            return format!("jacket has no recipe for `{module}`, so no jacket command builds it");
        }

        let flag = if (target.os, target.cpu) == (host.os, host.cpu) {
            String::new()
        } else {
            format!(" --target {target}")
        };

        return format!("if a recipe in JACKET_RECIPES writes `{module}`, run `{sync}{flag}`");
    };

    if (target.os, target.cpu) == (host.os, host.cpu) {
        return format!("jacket builds {module}: run `{sync}`");
    }

    let system = match target.os {
        TargetOs::MacOS => "macos",
        TargetOs::Linux => "linux",
        TargetOs::Windows => "windows",
        TargetOs::IOS => "ios",
        TargetOs::Android => "android",
        TargetOs::Wasm => "wasm",
        TargetOs::None => return format!("jacket builds no libraries for {target}"),
    };

    if !systems.contains(&system) {
        return format!(
            "jacket cannot build {module} for {target}: its recipe builds for {} only",
            systems.join(", ")
        );
    }

    // A library of the system is only declarations, which any machine writes.
    let apple = matches!(target.os, TargetOs::MacOS | TargetOs::IOS);

    if apple && !of_system && host.os != TargetOs::MacOS {
        return format!(
            "jacket can build {module} for {target} only on a Mac, which has the Apple SDK"
        );
    }

    if target.os == TargetOs::Windows
        && target.abi == TargetAbi::Msvc
        && host.os != TargetOs::Windows
    {
        return format!(
            "jacket can build {module} for {target} only on Windows, which has the Visual Studio build tools"
        );
    }

    format!("jacket builds {module} for {target}: run `{sync} --target {target}`, then build again")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn help(module: &str, target: &str, host: &str) -> String {
        let parse = |triple| Target::parse(triple).unwrap();

        library_help(module, parse(target), parse(host), false, None)
    }

    const LINUX: &str = "x86_64-unknown-linux-gnu";

    #[test]
    fn a_library_jacket_can_build_names_the_command_with_the_target() {
        assert_eq!(
            help("LZ4", "aarch64-unknown-linux-gnu", LINUX),
            "jacket builds LZ4 for aarch64-unknown-linux-gnu: run `jacket dep sync --target \
             aarch64-unknown-linux-gnu`, then build again"
        );
        assert!(
            help("LZ4", "wasm64-unknown-wasi", LINUX)
                .contains("`jacket dep sync --target wasm64-unknown-wasi`")
        );
        assert_eq!(
            help("LZ4", LINUX, LINUX),
            "jacket builds LZ4: run `jacket dep sync`"
        );
    }

    #[test]
    fn a_system_the_recipe_leaves_out_has_no_command() {
        let said = help("Raylib", "wasm64-unknown-wasi", LINUX);

        assert_eq!(
            said,
            "jacket cannot build Raylib for wasm64-unknown-wasi: its recipe builds for macos, linux, windows only"
        );
        assert!(!help("Metal", "aarch64-unknown-linux-gnu", LINUX).contains("dep sync"));
    }

    #[test]
    fn a_library_without_a_recipe_has_no_command() {
        assert_eq!(
            help("Tiny", "aarch64-unknown-linux-gnu", LINUX),
            "jacket has no recipe for `Tiny`, so no jacket command builds it"
        );

        let linux = Target::parse(LINUX).unwrap();

        assert_eq!(
            library_help("Tiny", linux, linux, true, Some("tiny.jai")),
            "if a recipe in JACKET_RECIPES writes `Tiny`, run `jacket dep sync tiny.jai`"
        );
    }

    #[test]
    fn a_target_only_another_machine_builds_says_which() {
        let mac = help("Raylib", "aarch64-apple-macosx11.0", LINUX);
        let windows = help("Raylib", "x86_64-pc-windows-msvc", LINUX);

        assert!(
            mac.ends_with("only on a Mac, which has the Apple SDK"),
            "{mac}"
        );
        assert!(!mac.contains("dep sync"), "{mac}");
        assert!(windows.contains("only on Windows"), "{windows}");
        assert!(!windows.contains("dep sync"), "{windows}");
        // Metal has no C code, and MinGW targets cross build.
        assert!(help("Metal", "aarch64-apple-ios", LINUX).contains("dep sync --target"));
        assert!(help("Raylib", "x86_64-pc-windows-gnu", LINUX).contains("dep sync --target"));
    }
}
