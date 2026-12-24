//! The project output folder as jacket's commands use it: where it is, its size limit, and the
//! entries a build writes (`docs/tools/output-folder.md`). The folder and its index are
//! `jacket_output`'s.
//!
//! A build gets two entries: `out/<platform>/<profile>` for what it hands the user and
//! `cache/build/<key>` for its intermediates, where `<key>` hashes everything that decides the
//! build. Each is claimed for the build's length, so two builds wait for each other only when
//! they write the same entry.
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use jacket_config::Config;
use jacket_output::{Claim, Folder, Kind};
use sha2::{Digest, Sha256};

/// The folder's name below the project when nothing else names it.
pub(crate) const DEFAULT_DIR: &str = "target";

/// The size the folder is kept under when nothing else says.
pub(crate) const DEFAULT_MAX_SIZE: u64 = 5 << 30;

/// The output folder: `JACKET_TARGET_DIR` (from `cwd`), else `[output] dir` (from the project),
/// else `target/` in the project. A folder that holds the project is an error: git ignores
/// everything in the output folder, and `jacket clean` removes `out/`, `cache/` and `run/` from it.
pub(crate) fn folder(
    project_dir: &Path,
    config: Option<&Config>,
    cwd: &Path,
) -> Result<PathBuf, String> {
    let env = jacket_config::env::TARGET_DIR.non_empty();
    let source = if env.is_some() {
        jacket_config::env::TARGET_DIR.name
    } else {
        "`[output] dir` in jacket.toml"
    };
    let folder = folder_from(env, project_dir, config, cwd);

    if resolved(project_dir).starts_with(resolved(&folder)) {
        return Err(format!(
            "the output folder `{}` holds the project itself\nhelp: set {source} to a folder of its own, such as `{DEFAULT_DIR}`",
            folder.display()
        ));
    }

    Ok(folder)
}

/// `path` without `.`, `..` or links, as far as it exists.
fn resolved(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();

    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => {
                out.push(part);

                if let Ok(real) = out.canonicalize() {
                    out = real;
                }
            }
        }
    }

    out
}

fn folder_from(
    env: Option<OsString>,
    project_dir: &Path,
    config: Option<&Config>,
    cwd: &Path,
) -> PathBuf {
    if let Some(dir) = env {
        return cwd.join(dir);
    }

    let configured = config.and_then(|c| c.output.dir.as_deref());

    project_dir.join(configured.unwrap_or(DEFAULT_DIR))
}

/// The size limit: `JACKET_TARGET_MAX_SIZE`, else `[output] max-size`, else 5 GiB. `None`: no
/// limit (`0`).
pub(crate) fn max_size(config: Option<&Config>) -> Result<Option<u64>, String> {
    max_size_from(jacket_config::env::TARGET_MAX_SIZE.get(), config)
}

fn max_size_from(env: Option<String>, config: Option<&Config>) -> Result<Option<u64>, String> {
    let (text, source) = match env.filter(|v| !v.is_empty()) {
        Some(text) => (text, jacket_config::env::TARGET_MAX_SIZE.name.to_string()),
        None => match config.and_then(|c| c.output.max_size.clone()) {
            Some(text) => (text, "`[output] max-size` in jacket.toml".to_string()),
            None => return Ok(Some(DEFAULT_MAX_SIZE)),
        },
    };
    let bytes = jacket_output::size::parse(&text).map_err(|error| format!("{source}: {error}"))?;

    Ok((bytes > 0).then_some(bytes))
}

/// The platform folder of a build: the target's name, else `<os>-<cpu>` when `-os` or `-cpu`
/// names another machine, else `host`.
pub(crate) fn platform(target: Option<&crate::target::Target>, args: &[OsString]) -> String {
    if let Some(target) = target {
        return target.name.clone();
    }

    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.to_str())
            .map(String::from)
    };
    let os = value("-os").unwrap_or_else(|| crate::test::host_os().to_string());
    // jaic's own default for an OS named without a CPU (`jaic::target::select_os_cpu`).
    let cpu = match os.as_str() {
        "wasm" => "wasm".to_string(),
        "ios" | "none" => value("-cpu").unwrap_or_else(|| "arm64".to_string()),
        _ => value("-cpu").unwrap_or_else(|| {
            let cpu = if os == crate::test::host_os() {
                crate::test::host_cpu()
            } else {
                "x64"
            };
            cpu.to_string()
        }),
    };

    if os == crate::test::host_os() && cpu == crate::test::host_cpu() {
        "host".to_string()
    } else {
        format!("{os}-{cpu}")
    }
}

/// The key of a build's intermediates: a hash of the compiler (its path and build), the
/// platform, the profile and the command line. Another configuration gets its own entry, so
/// switching back and forth replaces nothing.
#[allow(
    clippy::disallowed_methods,
    reason = "a host-side hash of host values, not program data"
)]
pub(crate) fn build_key(jaic: &Path, platform: &str, profile: &str, argv: &[OsString]) -> String {
    let mut hash = Sha256::new();
    let mut part = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };

    part(jaic.as_os_str().as_encoded_bytes());

    part(crate::identity::of(jaic).unwrap_or_default().as_bytes());

    part(platform.as_bytes());
    part(profile.as_bytes());

    for arg in argv {
        part(arg.as_encoded_bytes());
    }

    hash.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The open output folder of one command, with the limit it enforces when it ends.
pub(crate) struct Session {
    index: Folder,
    cap: Option<u64>,
    /// Whether [`Session::finish`] ran; dropping the session runs it otherwise.
    finished: std::cell::Cell<bool>,
}

impl Session {
    /// Opens the folder of the project at `project_dir`.
    pub(crate) fn open(
        project_dir: &Path,
        config: Option<&Config>,
        cwd: &Path,
    ) -> Result<Session, String> {
        let cap = max_size(config)?;
        let index = Folder::open(&folder(project_dir, config, cwd)?)?;

        Ok(Session {
            index,
            cap,
            finished: std::cell::Cell::new(false),
        })
    }

    /// The folder.
    pub(crate) fn root(&self) -> &Path {
        self.index.root()
    }

    /// Claims the entry `path`, saying so when another jacket has it.
    pub(crate) fn claim(&self, kind: Kind, path: &str) -> Result<Claim<'_>, String> {
        let shown = self.root().join(path);

        self.index.claim_with(kind, path, || {
            crate::status::row(
                "waiting",
                format_args!("for another jacket that is using {}", shown.display()),
            );
        })
    }

    /// This process's scratch folder (`run/<id>`).
    pub(crate) fn scratch(&self) -> Result<PathBuf, String> {
        self.index.scratch()
    }

    /// Claims the entry `path` until the session ends: its directory.
    pub(crate) fn hold(&self, kind: Kind, path: &str) -> Result<PathBuf, String> {
        let claim = self.claim(kind, path)?;
        let dir = claim.dir().to_path_buf();

        // The index releases and measures it when it closes.
        std::mem::forget(claim);
        Ok(dir)
    }

    /// Claims the entries of a build that packages an app for `target` (web, Android, iOS): the
    /// folder of the product and the folder of its intermediates.
    pub(crate) fn packaged(
        &self,
        target: &str,
        profile: &str,
    ) -> Result<(PathBuf, PathBuf), String> {
        let out = self.hold(Kind::Out, &format!("out/{target}/{profile}"))?;
        let stage = self.hold(Kind::Build, &format!("cache/build/{target}-{profile}"))?;

        Ok((out, stage))
    }

    /// Claims a build's entries: its products' folder and its intermediates' folder.
    pub(crate) fn build(
        &self,
        jaic: &Path,
        platform: &str,
        profile: &str,
        argv: &[OsString],
    ) -> Result<Build<'_>, String> {
        let key = build_key(jaic, platform, profile, argv);
        let out = self.claim(Kind::Out, &format!("out/{platform}/{profile}"))?;
        let cache = self.claim(Kind::Build, &format!("cache/build/{key}"))?;

        Ok(Build {
            out,
            cache,
        })
    }

    /// The end of the command's work in the folder: keeps it under its limit, saying what went,
    pub(crate) fn finish(&self) {
        if self.finished.replace(true) {
            return;
        }

        self.enforce();
    }

    /// Hands this command's claims to the program it is about to `exec` (`jacket run`).
    #[cfg(unix)]
    pub(crate) fn keep_across_exec(&self) -> Result<(), String> {
        self.index.keep_across_exec()
    }

    fn enforce(&self) {
        let Some(cap) = self.cap else {
            return;
        };

        match self.index.enforce(cap) {
            Ok(removed) => {
                if removed.entries > 0 {
                    crate::status::row(
                        "removed",
                        format_args!(
                            "{} least recently used entr{} ({}) from {} to keep it under {}",
                            removed.entries,
                            if removed.entries == 1 {
                                "y"
                            } else {
                                "ies"
                            },
                            jacket_output::size::show(removed.bytes),
                            self.root().display(),
                            jacket_output::size::show(cap),
                        ),
                    );
                }

                if removed.total > cap {
                    crate::status::row(
                        "kept",
                        format_args!(
                            "{} holds {}, over its {} limit, and the rest is in use or kept; `jacket clean` empties it",
                            self.root().display(),
                            jacket_output::size::show(removed.total),
                            jacket_output::size::show(cap),
                        ),
                    );
                }
            }
            Err(error) => {
                crate::status::warning(format_args!(
                    "could not keep the output folder small: {error}"
                ));
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.finish();
    }
}

/// The folder of `cache/` that holds what the compiler keeps about the library and the compiled
/// functions between builds.
pub(crate) const MODULE_CACHE: &str = "units";

/// A build's claimed entries, held until the build ends.
pub(crate) struct Build<'a> {
    pub out: Claim<'a>,
    pub cache: Claim<'a>,
}

impl Build<'_> {
    /// The jaic flags that send the build's output into the entries. `intermediate` is false
    /// when the user named an intermediate folder of their own.
    pub(crate) fn flags(&self, intermediate: bool) -> Vec<OsString> {
        let mut flags: Vec<OsString> =
            vec!["-output_path".into(), self.out.dir().as_os_str().to_owned()];

        if intermediate {
            flags.push("-intermediate_path".into());
            flags.push(self.cache.dir().as_os_str().to_owned());

            // What the compiler keeps about the library between builds sits beside the builds'
            // entries (`cache/units`), whichever build asks.
            if let Some(cache) = self.cache.dir().ancestors().nth(2) {
                flags.push("-cache".into());
                flags.push(cache.join(MODULE_CACHE).into_os_string());
            }
        }

        flags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        jacket_config::parse(text).unwrap()
    }

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_folder_is_the_variable_then_the_file_then_target() {
        let project = Path::new("/p");
        let cwd = Path::new("/p/src");
        let set = config("[output]\ndir = \"build-out\"\n");

        assert_eq!(
            folder_from(None, project, None, cwd),
            Path::new("/p/target")
        );
        assert_eq!(
            folder_from(None, project, Some(&set), cwd),
            Path::new("/p/build-out")
        );
        // The variable is read from the working directory, like every path a user types.
        assert_eq!(
            folder_from(Some("out".into()), project, Some(&set), cwd),
            Path::new("/p/src/out")
        );
        assert_eq!(
            folder_from(Some("/scratch/t".into()), project, Some(&set), cwd),
            Path::new("/scratch/t")
        );
    }

    #[test]
    fn the_limit_is_the_variable_then_the_file_then_five_gib() {
        let set = config("[output]\nmax-size = \"200 MB\"\n");

        assert_eq!(max_size_from(None, None), Ok(Some(5 << 30)));
        assert_eq!(max_size_from(None, Some(&set)), Ok(Some(200_000_000)));
        assert_eq!(
            max_size_from(Some("1 GiB".into()), Some(&set)),
            Ok(Some(1 << 30))
        );
        assert_eq!(max_size_from(Some("0".into()), Some(&set)), Ok(None));

        let error = max_size_from(Some("lots".into()), None).unwrap_err();

        assert!(
            error.starts_with("JACKET_TARGET_MAX_SIZE: `lots` is not a size"),
            "{error}"
        );
        let error =
            max_size_from(None, Some(&config("[output]\nmax-size = \"5 G\"\n"))).unwrap_err();

        assert!(
            error.starts_with("`[output] max-size` in jacket.toml:"),
            "{error}"
        );
    }

    #[test]
    fn platforms_name_the_target_or_the_other_machine() {
        assert_eq!(platform(None, &os(&["m.jai"])), "host");
        assert_eq!(
            platform(None, &os(&["m.jai", "-os", crate::test::host_os()])),
            "host"
        );
        let other = if crate::test::host_os() == "windows" {
            "linux"
        } else {
            "windows"
        };

        assert_eq!(
            platform(None, &os(&["m.jai", "-os", other])),
            format!("{other}-x64")
        );
        // The CPU of another OS is the one jaic picks for it, not this machine's.
        assert_eq!(platform(None, &os(&["m.jai", "-os", "wasm"])), "wasm-wasm");
        assert_eq!(platform(None, &os(&["m.jai", "-os", "ios"])), "ios-arm64");
        let pico = crate::target::Target {
            name: "pico".into(),
            ..crate::target::Target::default()
        };

        assert_eq!(platform(Some(&pico), &os(&["m.jai"])), "pico");
    }

    #[test]
    fn build_keys_differ_by_configuration_only() {
        let jaic = Path::new("/no/such/jaic");
        let a = build_key(jaic, "host", "debug", &os(&["m.jai"]));

        assert_eq!(a, build_key(jaic, "host", "debug", &os(&["m.jai"])));
        assert_eq!(a.len(), 16);
        assert_ne!(
            a,
            build_key(jaic, "host", "debug", &os(&["m.jai", "-D", "X"]))
        );
        assert_ne!(a, build_key(jaic, "host", "release", &os(&["m.jai"])));
        assert_ne!(a, build_key(jaic, "pico", "debug", &os(&["m.jai"])));
        // Lengths are hashed with the parts, so moving a boundary changes the key.
        assert_ne!(
            build_key(jaic, "host", "debug", &os(&["ab", "c"])),
            build_key(jaic, "host", "debug", &os(&["a", "bc"]))
        );
    }
}
