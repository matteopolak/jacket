//! Installs another program owns. `jacket upgrade` replaces a folder made by `install.sh`,
//! `install.ps1` or an unpacked archive; a Homebrew keg, a Scoop app, a Nix store path and the
//! VS Code extension's download are updated by their own tool, and replacing files under them
//! would fight it (the store is read-only, Homebrew and Scoop would not know).
use std::path::{Component, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Managed {
    Homebrew,
    Scoop,
    Nix,
    VsCode,
}

impl Managed {
    /// What to run instead, as one line.
    pub(super) fn advice(self) -> &'static str {
        match self {
            Managed::Homebrew => "this install is managed by Homebrew; run `brew upgrade jacket`",
            Managed::Scoop => "this install is managed by Scoop; run `scoop update jacket`",
            Managed::Nix => {
                "this install lives in the Nix store; update it with Nix, for example `nix profile upgrade jacket` (or update the flake input that provides it)"
            }
            Managed::VsCode => {
                "this toolchain was downloaded by the Jacket VS Code extension; update the extension, or run \"Jacket: Download Toolchain\" from the command palette"
            }
        }
    }
}

/// Which package manager owns the install `exe` (a canonical path) belongs to, if any.
pub(super) fn managed_by(exe: &Path) -> Option<Managed> {
    classify(exe, Path::is_dir)
}

/// `managed_by`, with `is_dir` telling which folders exist.
fn classify(exe: &Path, is_dir: impl Fn(&Path) -> bool) -> Option<Managed> {
    if exe.starts_with("/nix/store") {
        return Some(Managed::Nix);
    }

    let names: Vec<String> = exe
        .components()
        .filter_map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    if names.iter().any(|n| n == "Cellar") {
        return Some(Managed::Homebrew);
    }

    // Scoop unpacks each version into `<root>\apps\jacket\<version>`, whatever the root is
    // (`SCOOP`, `SCOOP_GLOBAL`), and keeps its command shims in `<root>\shims`; `current` is a
    // junction to the version, which a canonical path follows.
    if let [.., apps, app, _version, _exe] = names.as_slice()
        && apps.eq_ignore_ascii_case("apps")
        && app.eq_ignore_ascii_case("jacket")
        && exe
            .ancestors()
            .nth(4)
            .is_some_and(|root| is_dir(&root.join("shims")))
    {
        return Some(Managed::Scoop);
    }

    let extension = |n: &str| {
        let n = n.to_ascii_lowercase();
        n == "matteopolak.jacket" || n.starts_with("matteopolak.jacket-")
    };

    if names.iter().any(|n| extension(n)) {
        return Some(Managed::VsCode);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(path: &str) -> Option<Managed> {
        classify(Path::new(path), |dir| {
            dir.ends_with("scoop/shims") || dir.ends_with("Scoop/shims")
        })
    }

    #[test]
    fn homebrew_kegs() {
        assert_eq!(
            kind("/opt/homebrew/Cellar/jacket/0.21.0/libexec/jacket"),
            Some(Managed::Homebrew)
        );
        assert_eq!(
            kind("/home/linuxbrew/.linuxbrew/Cellar/jacket/0.21.0/libexec/jacket"),
            Some(Managed::Homebrew)
        );
    }

    #[test]
    fn scoop_apps() {
        assert_eq!(
            kind("C:/Users/me/scoop/apps/jacket/0.45.0/jacket.exe"),
            Some(Managed::Scoop)
        );
        assert_eq!(
            kind("D:/Tools/Scoop/Apps/Jacket/current/jacket.exe"),
            Some(Managed::Scoop)
        );
        assert_eq!(
            kind("C:/ProgramData/scoop/apps/jacket/0.45.0/jacket.exe"),
            Some(Managed::Scoop)
        );
        assert_eq!(
            kind("C:/Users/me/AppData/Local/Programs/jai/0.45.0/jacket.exe"),
            None
        );
        assert_eq!(kind("C:/Users/me/scoop/apps/other/0.45.0/jacket.exe"), None);
        // An archive unpacked into a folder of that name, with no Scoop around it.
        assert_eq!(kind("/home/me/apps/jacket/jacket-linux-x64/jacket"), None);
    }

    #[test]
    fn nix_store_paths() {
        assert_eq!(
            kind("/nix/store/abc123-jaic-0.21.0/libexec/jaic/jacket"),
            Some(Managed::Nix)
        );
        assert_eq!(kind("/home/me/nix/store/jacket"), None);
    }

    #[test]
    fn the_vs_code_extensions_download() {
        assert_eq!(
            kind(
                "/Users/me/Library/Application Support/Code/User/globalStorage/matteopolak.jacket/toolchain/0.21.0/jacket-macos-arm64/jacket"
            ),
            Some(Managed::VsCode)
        );
        assert_eq!(
            kind("/home/me/.vscode/extensions/matteopolak.jacket-0.5.0/bin/jacket"),
            Some(Managed::VsCode)
        );
    }

    #[test]
    fn plain_installs_are_not_managed() {
        assert_eq!(kind("/home/me/.local/share/jai/0.21.0/jacket"), None);
        assert_eq!(kind("/usr/local/bin/jacket"), None);
        assert_eq!(kind("/home/me/CellarDoor/jacket"), None);
    }

    #[test]
    fn every_kind_names_its_command() {
        assert!(Managed::Homebrew.advice().contains("brew upgrade jacket"));
        assert!(Managed::Scoop.advice().contains("scoop update jacket"));
        assert!(Managed::Nix.advice().contains("nix profile upgrade"));
        assert!(Managed::VsCode.advice().contains("extension"));
    }
}
