//! The machine's libclang, which the bindings generator loads, and the clang of the same install.
//! Neither is shipped or downloaded.
//!
//! It has to be of LLVM [`MINIMUM`] or newer: the generator calls functions older ones do not have.
//!
//! One place is looked in on each system, and the setting that names an LLVM install
//! (`LLVM_PREFIX`) replaces it:
//!
//! - macOS: the selected developer folder, an Xcode or the Command Line Tools.
//! - Linux: `lib` or `lib64` of the install the `clang` on `PATH` belongs to.
//! - Windows: `Program Files\LLVM\bin`, where the LLVM installer puts both.
use std::path::{Path, PathBuf};

use crate::found::Missing;
use crate::host::Os;
use crate::lookup::Lookup;
use crate::package::{Need, PackageManager};

/// The oldest LLVM whose libclang the generator runs with; Apple's clang of the same number is
/// new enough.
pub const MINIMUM: u32 = 21;

/// A libclang and the clang that goes with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Libclang {
    /// The folder that holds the library, which the loader searches.
    pub dir: PathBuf,
    /// The clang of the same install. Its builtin headers are the ones this libclang reads.
    pub clang: PathBuf,
}

/// The name the library goes by on `os`.
fn file_name(os: Os) -> &'static str {
    match os {
        Os::MacOs => "libclang.dylib",
        Os::Linux => "libclang.so",
        Os::Windows => "libclang.dll",
    }
}

fn missing(lookup: &Lookup, what: String) -> Missing {
    let os = lookup.host.os();
    let note = Need::Libclang.note(os, PackageManager::detect(lookup));

    Missing::new(what, vec![note])
}

/// The install under the folder `prefix`, which the variable `from` names.
fn under(lookup: &Lookup, prefix: &Path, from: &str) -> Result<Libclang, Missing> {
    let os = lookup.host.os();
    let bin = prefix.join("bin");
    let dir = if os == Os::Windows {
        bin.clone()
    } else {
        prefix.join("lib")
    };
    let clang = lookup.in_dirs(std::slice::from_ref(&bin), "clang");

    match clang {
        Some(clang) if lookup.host.is_file(&dir.join(file_name(os))) => Ok(Libclang {
            dir,
            clang,
        }),
        _ => Err(Missing::new(
            format!(
                "{from} names `{}`, which has no {} with a clang beside it",
                prefix.display(),
                file_name(os)
            ),
            vec![format!(
                "point {from} at an LLVM or Xcode toolchain's `usr` folder that has both, or unset it"
            )],
        )),
    }
}

/// The number before the first `.` after `clang version ` in what `clang --version` prints.
fn major(said: &str) -> Option<u32> {
    let after = said.split_once("clang version ")?.1;

    after.split(['.', ' ', '\n']).next()?.parse().ok()
}

/// Refuses a libclang older than [`MINIMUM`].
fn supported(lookup: &Lookup, found: Libclang) -> Result<Libclang, Missing> {
    let said = lookup
        .host
        .run(&found.clang, &["--version"])
        .unwrap_or_default();

    match major(&said) {
        Some(version) if version >= MINIMUM => Ok(found),
        version => {
            let what = match version {
                Some(version) => format!(
                    "libclang in {} is {} {version}, and {MINIMUM} or newer is needed",
                    found.dir.display(),
                    // Apple numbers its clang itself, so the number says nothing without the name.
                    if said.starts_with("Apple ") {
                        "Apple clang"
                    } else {
                        "version"
                    }
                ),
                None => format!("{} does not say its version", found.clang.display()),
            };
            let how = match lookup.host.os() {
                Os::MacOs => {
                    "update Xcode (Software Update), or `brew install llvm` and set \
                     LLVM_PREFIX=\"$(brew --prefix llvm)\""
                }
                Os::Linux => {
                    "install a newer one (https://apt.llvm.org for Debian and Ubuntu) and set \
                     LLVM_PREFIX to its folder, /usr/lib/llvm-<version> there"
                }
                Os::Windows => "`winget upgrade LLVM.LLVM` installs the current one",
            };

            Err(Missing::new(what, vec![how.to_string()]))
        }
    }
}

/// The libclang of this machine; `configured` is the LLVM install the user named, with the
/// variable that named it.
///
/// ```no_run
/// use jaic_toolchain::{Lookup, System, libclang};
///
/// let found = libclang::find(&Lookup::new(&System), None).unwrap();
/// assert!(found.clang.is_file());
/// ```
pub fn find(lookup: &Lookup, configured: Option<(&Path, &str)>) -> Result<Libclang, Missing> {
    supported(lookup, locate(lookup, configured)?)
}

/// Where [`find`] looks, whatever the version there is.
fn locate(lookup: &Lookup, configured: Option<(&Path, &str)>) -> Result<Libclang, Missing> {
    if let Some((prefix, from)) = configured {
        return under(lookup, prefix, from);
    }

    match lookup.host.os() {
        Os::MacOs => {
            // Its error says how to install the Command Line Tools.
            let dir = crate::apple::libclang_dir(lookup.host)?;
            let clang = dir.parent().map(|usr| usr.join("bin/clang"));

            match clang.filter(|clang| lookup.host.is_file(clang)) {
                Some(clang) => Ok(Libclang {
                    dir,
                    clang,
                }),
                None => Err(missing(
                    lookup,
                    format!("there is no clang beside {}", dir.display()),
                )),
            }
        }
        Os::Linux => {
            let clang = lookup
                .which("clang")
                .ok_or_else(|| missing(lookup, "there is no `clang` on PATH".to_string()))?;
            // `/usr/bin/clang` links into the install: Debian's is `/usr/lib/llvm-<version>`.
            let program = lookup
                .host
                .canonicalize(&clang)
                .unwrap_or_else(|| clang.clone());
            let dir = program.parent().and_then(Path::parent).and_then(|prefix| {
                ["lib", "lib64"]
                    .map(|lib| prefix.join(lib))
                    .into_iter()
                    .find(|dir| lookup.host.is_file(&dir.join("libclang.so")))
            });

            match dir {
                Some(dir) => Ok(Libclang {
                    dir,
                    clang,
                }),
                None => Err(missing(
                    lookup,
                    format!("{} has no libclang.so", clang.display()),
                )),
            }
        }
        Os::Windows => {
            let found = lookup.host.program_files().into_iter().find_map(|base| {
                let dir = base.join("LLVM").join("bin");
                let clang = lookup.in_dirs(std::slice::from_ref(&dir), "clang")?;

                lookup
                    .host
                    .is_file(&dir.join("libclang.dll"))
                    .then_some(Libclang {
                        dir,
                        clang,
                    })
            });

            found.ok_or_else(|| {
                missing(
                    lookup,
                    "there is no libclang.dll in Program Files\\LLVM\\bin".to_string(),
                )
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeHost;

    fn found(host: &FakeHost) -> Result<Libclang, Missing> {
        find(&Lookup::new(host), None)
    }

    /// Makes `clang` of `host` say it is of the LLVM `version`.
    fn says(host: &mut FakeHost, clang: &str, version: u32) {
        host.prints(
            clang,
            &["--version"],
            &format!("clang version {version}.1.0\n"),
        );
    }

    #[test]
    fn a_mac_takes_the_selected_toolchain_and_never_another() {
        let mut host = FakeHost::mac();

        host.file("/Library/Developer/CommandLineTools/usr/lib/libclang.dylib");
        host.file("/Library/Developer/CommandLineTools/usr/bin/clang");
        host.file("/opt/homebrew/opt/llvm/lib/libclang.dylib");
        says(
            &mut host,
            "/Library/Developer/CommandLineTools/usr/bin/clang",
            21,
        );

        let libclang = found(&host).unwrap();

        assert_eq!(
            libclang.clang,
            Path::new("/Library/Developer/CommandLineTools/usr/bin/clang")
        );
        assert_eq!(
            libclang.dir,
            Path::new("/Library/Developer/CommandLineTools/usr/lib")
        );
    }

    #[test]
    fn a_mac_without_it_says_to_install_the_command_line_tools() {
        let error = found(&FakeHost::mac()).unwrap_err();

        assert!(
            error.to_string().contains("xcode-select --install"),
            "{error}"
        );
    }

    #[test]
    fn linux_takes_the_one_of_the_install_its_clang_is_in() {
        for (program, library) in [
            ("/usr/lib/llvm-21/bin/clang", "/usr/lib/llvm-21/lib"),
            ("/usr/bin/clang-21", "/usr/lib64"),
        ] {
            let mut host = FakeHost::debian();

            host.file("/usr/bin/clang");

            host.link("/usr/bin/clang", program);
            host.file(program);
            host.file(&format!("{library}/libclang.so"));
            says(&mut host, "/usr/bin/clang", 21);

            assert_eq!(found(&host).unwrap().dir, Path::new(library), "{program}");
        }
    }

    #[test]
    fn linux_without_the_development_package_names_it() {
        let mut host = FakeHost::debian();

        host.file("/usr/bin/clang");

        let error = found(&host).unwrap_err();

        assert!(error.to_string().contains("apt install"), "{error}");
        assert!(error.to_string().contains("libclang"), "{error}");
    }

    #[test]
    fn an_older_one_says_which_version_is_needed() {
        let mut host = FakeHost::debian();

        host.file("/usr/bin/clang");

        host.link("/usr/bin/clang", "/usr/lib/llvm-18/bin/clang");
        host.file("/usr/lib/llvm-18/bin/clang");
        host.file("/usr/lib/llvm-18/lib/libclang.so");
        says(&mut host, "/usr/bin/clang", 18);

        let error = found(&host).unwrap_err().to_string();

        assert!(error.contains("version 18, and 21 or newer"), "{error}");
        assert!(error.contains("LLVM_PREFIX"), "{error}");
    }

    #[test]
    fn an_old_xcode_is_named_as_apples_with_both_ways_out() {
        let mut host = FakeHost::mac();
        let clang = "/Library/Developer/CommandLineTools/usr/bin/clang";

        host.file("/Library/Developer/CommandLineTools/usr/lib/libclang.dylib");
        host.file(clang);
        host.prints(
            clang,
            &["--version"],
            "Apple clang version 17.0.0 (clang-1700.0.13.5)\n",
        );

        let error = found(&host).unwrap_err().to_string();

        assert!(
            error.contains("is Apple clang 17, and 21 or newer"),
            "{error}"
        );
        assert!(error.contains("update Xcode"), "{error}");
        assert!(error.contains("brew --prefix llvm"), "{error}");
    }

    #[test]
    fn windows_takes_the_installers_folder() {
        let mut host = FakeHost::new(Os::Windows, "x86_64");

        host.program_files = vec!["/pf".into()];
        host.path = vec!["/apps".into()];
        host.file("/apps/winget.exe");

        let error = found(&host).unwrap_err();

        assert!(error.to_string().contains("LLVM.LLVM"), "{error}");
        host.file("/pf/LLVM/bin/clang.exe");
        host.file("/pf/LLVM/bin/libclang.dll");
        says(&mut host, "/pf/LLVM/bin/clang.exe", 22);
        assert_eq!(found(&host).unwrap().dir, Path::new("/pf/LLVM/bin"));
    }

    #[test]
    fn a_named_install_without_it_is_an_error_and_nothing_else_is_searched() {
        let mut host = FakeHost::mac();

        host.file("/Library/Developer/CommandLineTools/usr/lib/libclang.dylib");
        host.file("/Library/Developer/CommandLineTools/usr/bin/clang");
        host.dir("/llvm/bin");

        let error = find(
            &Lookup::new(&host),
            Some((Path::new("/llvm"), "LLVM_PREFIX")),
        )
        .unwrap_err();

        assert!(
            error.what.starts_with("LLVM_PREFIX names `/llvm`"),
            "{error}"
        );
    }
}
