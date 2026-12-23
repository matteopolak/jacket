//! What a failed cross link says about a C library of the standard library (`tools/bindings/sources.json`). The link
//! is tried first: the target's own system may provide the library.
use std::path::{Path, PathBuf};

use jaic::ir::Library;
use jaic::target::Target;

use super::wasm::BUILT_FROM_SOURCE;

/// The notes for the libraries the linker's `message` says it could not find, when they are ones the standard
/// library's modules name and `dirs` has no build of them for `target`; empty otherwise.
pub(crate) fn missing_note(
    message: &str,
    libraries: &[Library],
    target: Target,
    dirs: &[PathBuf],
) -> String {
    let mut names: Vec<&str> = libraries
        .iter()
        .filter(|lib| lib.system)
        .filter_map(|lib| Path::new(&lib.name).file_name()?.to_str())
        .map(|name| name.strip_prefix("lib").unwrap_or(name))
        .filter(|name| BUILT_FROM_SOURCE.contains(name))
        .filter(|name| {
            !dirs
                .iter()
                .any(|dir| dir.join(format!("lib{name}.a")).is_file())
        })
        .filter(|name| not_found(message, name))
        .collect();

    names.sort_unstable();
    names.dedup();
    names
        .iter()
        .map(|name| {
            format!(
                "\nnote: jacket has no build of `{name}` for {target} and no recipe for it, so no jacket command \
                 builds it\nhelp: install its development package for {target}, or pass a `lib{name}.a` built for it \
                 in `additional_linker_arguments`"
            )
        })
        .collect()
}

/// Whether a linker's output says it found no library `name`: GNU ld, lld, Apple's ld and MSVC's link.
fn not_found(message: &str, name: &str) -> bool {
    let after = |start: String| {
        message
            .match_indices(&start)
            // `-lSDL` is not `-lSDL2`.
            .any(|(at, _)| {
                !message[at + start.len()..]
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            })
    };

    after(format!("cannot find -l{name}"))
        || after(format!("unable to find library -l{name}"))
        || after(format!("library not found for -l{name}"))
        || message.contains(&format!("library '{name}' not found"))
        || message.contains(&format!("cannot open input file '{name}.lib'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(name: &str) -> Library {
        Library {
            name: name.into(),
            system: true,
            link_always: false,
            no_dll: false,
            base_dir: String::new(),
        }
    }

    #[test]
    fn each_missing_library_of_the_standard_library_is_noted() {
        let target = Target::parse("aarch64-unknown-linux-gnu").unwrap();
        let libraries = [system("stb_image"), system("SDL2"), system("mine")];
        let output = "ld: cannot find -lstb_image: No such file or directory\nld: cannot find -lSDL2: No such file\n\
                      ld: cannot find -lmine: No such file";
        let said = missing_note(output, &libraries, target, &[]);

        assert_eq!(
            said.lines().nth(1).unwrap(),
            "note: jacket has no build of `SDL2` for aarch64-unknown-linux-gnu and no recipe for it, so no jacket \
             command builds it"
        );
        assert!(
            said.contains("`stb_image`") && !said.contains("`mine`"),
            "{said}"
        );
        assert!(!said.contains("jacket dep"), "{said}");
    }

    #[test]
    fn every_linker_s_wording_is_read() {
        for output in [
            "ld.lld: error: unable to find library -lstb_image",
            "ld: library not found for -lstb_image",
            "ld: library 'stb_image' not found",
            "LINK : fatal error LNK1181: cannot open input file 'stb_image.lib'",
        ] {
            assert!(not_found(output, "stb_image"), "{output}");
        }

        // A longer name is another library, and a link that failed elsewhere says nothing.
        assert!(!not_found("cannot find -lSDL2_image", "SDL2"));
        assert!(!not_found("undefined reference to `main`", "stb_image"));
    }
}
