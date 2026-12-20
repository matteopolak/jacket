//! Naming the linker that really runs, for the `link` row of a build summary.
//!
//! `cc` and `clang` only start a linker. Asking the driver to pass `-v` to it makes whichever
//! linker it picks say who it is, and this reads that: `ld 1167.5 (Apple)`, `GNU ld 2.38`,
//! `gold 1.16`, `lld 21.1.8`, `mold 2.4.0`, `link.exe 14.38`. The note is that name, then the
//! driver that started it: `ld 1167.5 (Apple) via cc 21.0.0`.
use std::path::Path;

use crate::found::Found;
use crate::lookup::{Lookup, version_of};

/// A linker as it introduced itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linker {
    pub name: String,
    pub version: Option<String>,
    /// What tells this linker from another of the name: `Apple`.
    pub maker: Option<&'static str>,
}

impl Linker {
    /// `ld 1167.5 (Apple)`.
    ///
    /// ```
    /// use jaic_toolchain::linker_name::Linker;
    ///
    /// let linker = Linker {
    ///     name: "lld".into(),
    ///     version: Some("21.1.8".into()),
    ///     maker: None,
    /// };
    ///
    /// assert_eq!(linker.to_string(), "lld 21.1.8");
    /// ```
    fn text(&self) -> String {
        let mut text = self.name.clone();

        if let Some(version) = &self.version {
            text.push(' ');
            text.push_str(version);
        }

        if let Some(maker) = self.maker {
            text.push_str(&format!(" ({maker})"));
        }

        text
    }
}

impl std::fmt::Display for Linker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

/// The linker whose banner is in `output` (what the linker, or a driver passing it `-v`, printed).
///
/// ```
/// use jaic_toolchain::linker_name::identify;
///
/// let linker = identify("@(#)PROGRAM:ld PROJECT:ld-1167.5\nBUILD 19:06\n").unwrap();
///
/// assert_eq!(linker.to_string(), "ld 1167.5 (Apple)");
/// ```
pub fn identify(output: &str) -> Option<Linker> {
    output.lines().find_map(identify_line)
}

fn identify_line(line: &str) -> Option<Linker> {
    let line = line.trim();
    let named = |name: &str, version: Option<String>, maker| Linker {
        name: name.into(),
        version,
        maker,
    };

    if let Some((_, rest)) = line.split_once("PROJECT:ld-") {
        let version: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();

        return Some(named(
            "ld",
            (!version.is_empty()).then_some(version),
            Some("Apple"),
        ));
    }

    if line.starts_with("GNU gold") {
        // The last number is gold's own; the one before it is the package it came in.
        let version = line.split_whitespace().next_back().and_then(version_of);

        return Some(named("gold", version, None));
    }

    if line.starts_with("GNU ld") {
        return Some(named("GNU ld", version_of(line), None));
    }

    if line.contains("LLD ") {
        return Some(named("lld", version_of(line), None));
    }

    if line.starts_with("mold ") {
        return Some(named("mold", version_of(line), None));
    }

    if line.contains("Incremental Linker") {
        let version = line
            .split_once("Version ")
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .map(str::to_string);

        return Some(named("link.exe", version, None));
    }

    None
}

/// What starts a linker instead of being one: `cc`, `gcc`, `clang++`, `arm-linux-gnueabihf-gcc`.
///
/// ```
/// use jaic_toolchain::linker_name::is_driver;
///
/// assert!(is_driver(std::path::Path::new("/usr/bin/cc")));
/// assert!(!is_driver(std::path::Path::new("/opt/homebrew/bin/ld.lld")));
/// ```
pub fn is_driver(program: &Path) -> bool {
    let name = program
        .file_stem()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let linkers = ["ld", "lld", "wasm-ld", "mold", "link", "gold", "rust-lld"];

    !linkers
        .iter()
        .any(|linker| name == *linker || name.starts_with(&format!("{linker}.")))
        && !name.ends_with("-ld")
        && !name.ends_with("-link")
}

/// The arguments of a link that decide which linker a driver starts and how: `-fuse-ld=lld`,
/// `--ld-path=...`, `-B dir`, the target (`--target=`, `-target x`, `-arch x`, `-m32`), and the
/// sysroot (`--sysroot=`, `-isysroot dir`, `--gcc-toolchain=`). Asking a driver for its linker
/// with these names the linker the link uses.
///
/// ```
/// use jaic_toolchain::linker_name::selecting_flags;
///
/// let args = [
///     "a.o",
///     "-o",
///     "out",
///     "-fuse-ld=lld",
///     "-B",
///     "/tools",
///     "-target",
///     "x86_64-linux",
///     "-lm",
/// ];
///
/// assert_eq!(
///     selecting_flags(args.iter().map(ToString::to_string)),
///     ["-fuse-ld=lld", "-B", "/tools", "-target", "x86_64-linux"]
/// );
/// ```
pub fn selecting_flags(args: impl IntoIterator<Item = String>) -> Vec<String> {
    const WITH_VALUE: [&str; 5] = ["-B", "-target", "-arch", "-isysroot", "--target"];

    const JOINED: [&str; 8] = [
        "-fuse-ld=",
        "--ld-path=",
        "--target=",
        "--sysroot=",
        "--gcc-toolchain=",
        "-B",
        "-march=",
        "-mcpu=",
    ];

    let mut args = args.into_iter();
    let mut kept = Vec::new();

    while let Some(arg) = args.next() {
        if WITH_VALUE.contains(&arg.as_str()) {
            kept.extend(
                args.next()
                    .map(|value| (arg, value))
                    .into_iter()
                    .flat_map(|(a, v)| [a, v]),
            );
        } else if JOINED.iter().any(|prefix| arg.starts_with(prefix))
            || arg == "-m32"
            || arg == "-m64"
        {
            kept.push(arg);
        }
    }

    kept
}

/// The note of a link: the linker, then the driver that started it when there is one.
///
/// ```
/// use jaic_toolchain::linker_name::{Linker, note};
///
/// let ld = Linker {
///     name: "ld".into(),
///     version: Some("1167.5".into()),
///     maker: Some("Apple"),
/// };
///
/// assert_eq!(
///     note(&ld, Some(("cc", Some("21.0.0")))),
///     "ld 1167.5 (Apple) via cc 21.0.0"
/// );
/// assert_eq!(note(&ld, Some(("cc", None))), "ld 1167.5 (Apple) via cc");
/// assert_eq!(note(&ld, None), "ld 1167.5 (Apple)");
/// ```
pub fn note(linker: &Linker, driver: Option<(&str, Option<&str>)>) -> String {
    let mut text = linker.text();

    if let Some((name, version)) = driver {
        text.push_str(" via ");
        text.push_str(name);

        if let Some(version) = version {
            text.push(' ');
            text.push_str(version);
        }
    }

    text
}

impl Found {
    /// The note for the `link` row: the linker that runs, then the driver that starts it, as
    /// [`note`] says. `flags` are the arguments of the real link that choose the linker
    /// ([`selecting_flags`]); the driver is asked with them, so `-fuse-ld=lld` is `lld`. It runs
    /// the program (the driver twice, for the linker and for its own version), so callers keep
    /// the answer. `None` when the program does not say who the
    /// linker is; the caller then names the program as [`Found::describe`] does.
    pub fn linker_note(&self, lookup: &Lookup, flags: &[String]) -> Option<String> {
        let name = self.program.file_stem()?.to_string_lossy().into_owned();

        if !is_driver(&self.program) {
            // `ld64` introduces itself to `-v`, GNU and LLVM linkers to `--version`, link.exe to `/?`.
            let probes: &[&str] = if name == "link" {
                &["/?"]
            } else {
                &["--version", "-v"]
            };
            let linker = probes
                .iter()
                .find_map(|probe| identify(&lookup.host.output(&self.program, &[probe])?.1))
                .or_else(|| {
                    identify_by_name(&name, &lookup.host.run(&self.program, &["--version"])?)
                })?;

            return Some(note(&linker, None));
        }

        let mut args: Vec<String> = self
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();

        args.extend(flags.iter().cloned());
        args.push("-Wl,-v".into());

        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let linker = identify(&lookup.host.output(&self.program, &args)?.1)?;
        let version = self.version(lookup);

        Some(note(&linker, Some((&name, version.as_deref()))))
    }
}

/// A linker whose banner has no name of its own (`ld.lld --version` prints `LLD 21.1.8`, which
/// [`identify`] knows, but `wasm-ld` and friends may print only a number): the program's name.
fn identify_by_name(program: &str, output: &str) -> Option<Linker> {
    Some(Linker {
        name: program.to_string(),
        version: version_of(output),
        maker: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_linker_is_named_from_its_banner() {
        let name = |text: &str| identify(text).map(|linker| linker.to_string());

        assert_eq!(
            name("@(#)PROGRAM:ld PROJECT:ld-27106.1\nBUILD 19:06:34 Oct 19 2026\n").as_deref(),
            Some("ld 27106.1 (Apple)")
        );
        assert_eq!(
            name("collect2 version 11.4.0\nGNU ld (GNU Binutils for Ubuntu) 2.38\n").as_deref(),
            Some("GNU ld 2.38")
        );
        assert_eq!(
            name("GNU gold (GNU Binutils for Ubuntu 2.38) 1.16\n").as_deref(),
            Some("gold 1.16")
        );
        assert_eq!(
            name("Homebrew LLD 21.1.8 (compatible with GNU linkers)\n").as_deref(),
            Some("lld 21.1.8")
        );
        assert_eq!(
            name("mold 2.4.0 (compatible with GNU ld)\n").as_deref(),
            Some("mold 2.4.0")
        );
        assert_eq!(
            name("Microsoft (R) Incremental Linker Version 14.38.33135.0\n").as_deref(),
            Some("link.exe 14.38.33135.0")
        );
        assert_eq!(name("clang: error: no input files\n"), None);
    }

    #[test]
    fn only_the_arguments_that_choose_the_linker_are_kept() {
        let kept = |args: &[&str]| selecting_flags(args.iter().map(ToString::to_string));

        assert_eq!(
            kept(&["a.o", "-o", "out", "-lm", "-Wl,-rpath,x"]),
            Vec::<String>::new()
        );
        assert_eq!(
            kept(&["--ld-path=/o/ld.lld", "--sysroot=/s", "-m32"]),
            ["--ld-path=/o/ld.lld", "--sysroot=/s", "-m32"]
        );
        assert_eq!(
            kept(&["-arch", "arm64", "-isysroot", "/sdk", "x.o"]),
            ["-arch", "arm64", "-isysroot", "/sdk"]
        );
        // A flag that wants a value and has none ends the list instead of taking a file.
        assert_eq!(kept(&["-fuse-ld=gold", "-B"]), ["-fuse-ld=gold"]);
    }

    #[test]
    fn a_driver_is_named_after_the_linker_it_started() {
        let lld = Linker {
            name: "lld".into(),
            version: Some("21.1".into()),
            maker: None,
        };

        assert_eq!(note(&lld, Some(("cc", None))), "lld 21.1 via cc");
        assert_eq!(
            note(&lld, Some(("clang", Some("21.0.0")))),
            "lld 21.1 via clang 21.0.0"
        );
        assert_eq!(note(&lld, None), "lld 21.1");
    }

    #[test]
    fn drivers_and_linkers_are_told_apart_by_name() {
        for driver in [
            "/usr/bin/cc",
            "gcc",
            "clang++",
            "arm-linux-gnueabihf-gcc",
            "x86_64-w64-mingw32-clang",
        ] {
            assert!(is_driver(Path::new(driver)), "{driver}");
        }

        for linker in [
            "ld",
            "/usr/bin/ld.lld",
            "wasm-ld",
            "ld.gold",
            "mold",
            "link.exe",
            "lld-link",
            "arm-none-eabi-ld",
        ] {
            assert!(!is_driver(Path::new(linker)), "{linker}");
        }
    }

    #[test]
    fn a_driver_that_does_not_say_is_not_named() {
        let host = crate::testing::FakeHost::mac();
        let found = Found::new("/usr/bin/cc", crate::found::Origin::System);

        assert_eq!(found.linker_note(&Lookup::new(&host), &[]), None);
    }
}
