//! Where the LLVM install lives, for the tools that run LLVM's programs (`clang`, `wasm-ld`,
//! `llvm-dwarfdump`).
//!
//! The install is looked for in this order: the `llvm-sys` variable ([`SYS_PREFIX_VAR`]),
//! `LLVM_PREFIX` (which CI sets too), the prefix baked in when jaic was built, `llvm-config
//! --prefix`, then the platform's usual places (Homebrew's `llvm@<major>`, Debian's
//! `/usr/lib/llvm-<major>`).
use std::path::PathBuf;
use std::process::Command;

mod version;

pub use version::{MAJOR, SYS_PREFIX_VAR};

/// The variables that name an install, best first.
const CONFIGURED: [&crate::env::Var; 2] = [&crate::env::LLVM_SYS_PREFIX, &crate::env::LLVM_PREFIX];

/// The install named by the environment: the `llvm-sys` variable, else `LLVM_PREFIX`.
pub fn configured_prefix() -> Option<PathBuf> {
    CONFIGURED
        .into_iter()
        .find_map(crate::env::Var::non_empty)
        .map(PathBuf::from)
}

/// An error for each variable of [`configured_prefix`] that is set to a folder with no `bin/`,
/// which would otherwise leave the lookup to find another LLVM.
///
/// ```
/// // With neither variable set, or both naming an install, there is nothing to report.
/// let _ = jacket_config::llvm::check_configured();
/// ```
pub fn check_configured() -> Result<(), String> {
    for var in CONFIGURED {
        if let Some(value) = var.non_empty() {
            check_prefix(var.name, &PathBuf::from(value))?;
        }
    }

    Ok(())
}

fn check_prefix(name: &str, prefix: &std::path::Path) -> Result<(), String> {
    if prefix.join("bin").is_dir() {
        return Ok(());
    }

    Err(format!(
        "{name} is set to {}, which has no `bin` folder\n\
         note: point {name} at an LLVM install (the folder that holds `bin/clang`), or unset it",
        prefix.display()
    ))
}

/// What `llvm-config <flag>` prints (a path), trying the versioned program first.
fn llvm_config_query(flag: &str) -> Option<PathBuf> {
    [format!("llvm-config-{MAJOR}"), "llvm-config".to_string()]
        .iter()
        .find_map(|program| {
            let out = Command::new(program).arg(flag).output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout);

            (out.status.success() && !text.trim().is_empty()).then(|| PathBuf::from(text.trim()))
        })
}

/// Every LLVM install to look in, best first. `baked` is the prefix recorded at build time.
pub fn prefixes(baked: Option<&str>) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();

    found.extend(configured_prefix());
    found.extend(baked.filter(|p| !p.is_empty()).map(PathBuf::from));
    found.extend(llvm_config_query("--prefix"));

    for root in ["/opt/homebrew/opt", "/usr/local/opt"] {
        found.push(PathBuf::from(root).join(format!("llvm@{MAJOR}")));
    }

    found.push(PathBuf::from(format!("/usr/lib/llvm-{MAJOR}")));
    found
}

/// The program `name` (`llvm-dwarfdump`, `clang`) from the pinned LLVM install ([`bin_dirs`]), for
/// the tests that read objects with LLVM's tools.
///
/// # Errors
/// What to install and how to point at it, when no install has the program. A tool from another
/// LLVM on `PATH` is never taken instead.
pub fn tool(name: &str) -> Result<PathBuf, String> {
    find(name, None).ok_or_else(|| {
        format!(
            "`{name}` is needed from LLVM {MAJOR} and no install has it\n\
             note: install LLVM {MAJOR} (macOS: `brew install llvm@{MAJOR} lld`; Debian and Ubuntu: \
             apt.llvm.org's `llvm-{MAJOR} clang-{MAJOR} lld-{MAJOR}`; a Windows checkout: `just setup`) \
             or point `LLVM_PREFIX` at one"
        )
    })
}

/// The program `name` in the first of [`bin_dirs`] that has it, or `None`. This is the one place
/// that decides which LLVM a program comes from: [`tool`], the toolchain lookups and the tests all
/// ask here.
///
/// ```
/// // `clang` is somewhere only when an LLVM install is.
/// let _ = jacket_config::llvm::find("clang", None);
/// ```
pub fn find(name: &str, baked: Option<&str>) -> Option<PathBuf> {
    let program = format!("{name}{}", std::env::consts::EXE_SUFFIX);

    bin_dirs(baked)
        .into_iter()
        .map(|dir| dir.join(&program))
        .find(|path| path.is_file())
}

/// Where an LLVM program is kept when no install of the pinned version has it: Homebrew's
/// unversioned `lld` and `llvm` kegs. Searched after [`bin_dirs`], before `PATH`.
pub fn fallback_bin_dirs() -> Vec<PathBuf> {
    ["lld", "llvm"]
        .into_iter()
        .flat_map(|keg| {
            ["/opt/homebrew/opt", "/usr/local/opt"]
                .into_iter()
                .map(move |root| PathBuf::from(root).join(keg).join("bin"))
        })
        .collect()
}

/// The `bin` directory of each of [`prefixes`], the one `llvm-config --bindir` names, and
/// Homebrew's `lld@<major>` keg, which holds `ld.lld` and `wasm-ld` apart from the `llvm` keg.
pub fn bin_dirs(baked: Option<&str>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = prefixes(baked).iter().map(|p| p.join("bin")).collect();

    dirs.extend(llvm_config_query("--bindir"));
    dirs.extend(homebrew_lld_bins());
    dirs
}

/// The `bin` folders of Homebrew's `lld@<major>` keg, which is a package of its own.
fn homebrew_lld_bins() -> Vec<PathBuf> {
    ["/opt/homebrew/opt", "/usr/local/opt"]
        .into_iter()
        .map(|root| PathBuf::from(root).join(format!("lld@{MAJOR}")).join("bin"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ld.lld` and `wasm-ld` of Homebrew come from the `lld@<major>` keg, not the `llvm` one.
    #[test]
    fn the_homebrew_lld_keg_is_searched() {
        let dirs = bin_dirs(None);

        for root in ["/opt/homebrew/opt", "/usr/local/opt"] {
            let keg = PathBuf::from(root).join(format!("lld@{MAJOR}")).join("bin");

            assert!(dirs.contains(&keg), "{keg:?} is not in {dirs:?}");
        }
    }

    /// `.github/pins.json` (CI and the Python tools) and this crate must name the same release.
    #[test]
    fn matches_the_pinned_version() {
        let pins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/pins.json");
        let Ok(text) = std::fs::read_to_string(pins) else {
            return;
        };
        let line = text
            .lines()
            .find(|l| l.trim_start().starts_with("\"llvm\":"))
            .expect("pins.json has an llvm pin");
        let version = line.split('"').nth(3).expect("llvm pin value");
        let mut parts = version.split('.');
        let (major, minor) = (parts.next().unwrap(), parts.next().unwrap());

        assert_eq!(SYS_PREFIX_VAR, format!("LLVM_SYS_{major}{minor}_PREFIX"));
        assert_eq!(MAJOR, major);

        // The inkwell feature names in the manifests spell the version too (`llvm23-1`).
        let feature = format!("llvm{major}-{minor}");

        for manifest in ["Cargo.toml", "crates/jaic-llvm/Cargo.toml"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(manifest);
            let text = std::fs::read_to_string(&path).expect("manifest is readable");

            assert!(
                text.contains(&format!("\"{feature}\""))
                    || text.contains(&format!("inkwell/{feature}-")),
                "{manifest} must name the `{feature}` inkwell feature, as pins.json does"
            );
        }
    }

    #[test]
    fn a_prefix_without_bin_is_an_error_naming_the_variable() {
        let dir = std::env::temp_dir().join(format!("llvm-prefix-{}", std::process::id()));

        std::fs::create_dir_all(dir.join("bin")).unwrap();
        assert!(check_prefix("LLVM_PREFIX", &dir).is_ok());
        let error = check_prefix("LLVM_PREFIX", &dir.join("nowhere")).unwrap_err();

        assert!(
            error.starts_with("LLVM_PREFIX is set to ")
                && error.contains("which has no `bin` folder"),
            "{error}"
        );
        assert!(error.contains("\nnote: point LLVM_PREFIX at"), "{error}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prefixes_end_with_platform_defaults() {
        let all = prefixes(Some("/baked"));

        assert!(all.contains(&PathBuf::from("/baked")));
        assert_eq!(
            all.last().unwrap(),
            &PathBuf::from(format!("/usr/lib/llvm-{MAJOR}"))
        );
    }
}
