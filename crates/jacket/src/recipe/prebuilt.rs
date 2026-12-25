//! `[build.prebuilt]`: a library that its project publishes built, one archive for each platform.
//! The archive is a source of the recipe, `@prebuilt/`, so it is fetched and pinned as the others
//! are.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use jaic::target::Target;
use toml::Table;

use super::compile::import_library;
use super::format::{Extra, Prebuilt};
use super::target;
use super::{Cache, Pin, Recipe, Resolved, System};
use crate::staging::{Staging, publish};

/// The name recipes write the archive's files with.
pub(super) const SOURCE: &str = "prebuilt";
/// The file the notices of a Rust library's crates are written to.
pub(super) const CRATES: &str = "THIRD-PARTY-RUST.txt";

/// How many crates are downloaded at once.
const DOWNLOADS: usize = 8;

/// `platforms` as a message lists them.
fn listed<'a>(platforms: impl Iterator<Item = &'a String>) -> String {
    platforms.cloned().collect::<Vec<_>>().join(", ")
}

impl Recipe {
    /// [`Recipe::resolve`] for one target: a library that its project publishes built has the
    /// archive for that target among its sources. A version or a target with none is an error that
    /// names the ones there are.
    pub fn resolve_for(&self, version: &str, target: Target) -> Result<Resolved, String> {
        let mut resolved = self.resolve(version, target::system_of(target)?)?;

        if let Some(prebuilt) = &resolved.build.prebuilt {
            let archive = self.archive(&resolved, prebuilt, target)?;

            resolved.sources.push(archive);
        }

        Ok(resolved)
    }

    fn archive(
        &self,
        resolved: &Resolved,
        prebuilt: &Prebuilt,
        target: Target,
    ) -> Result<Extra, String> {
        let (name, version) = (&resolved.name, &resolved.version);
        let hashes = match self.pins.get(version) {
            Some(pin) => &pin.prebuilt,
            None => {
                return Err(format!(
                    "the {name} recipe has no hash of the library its project publishes for {version}; \
                     it has {}",
                    listed(self.pins.keys())
                ));
            }
        };
        let platform = target
            .bindings_platform()
            .ok_or_else(|| format!("jacket builds no libraries for {target}"))?;
        let (Some(file), Some(sha256)) = (prebuilt.targets.get(&platform), hashes.get(&platform))
        else {
            return Err(format!(
                "{name} {version} is not published for {platform}; it is for {}",
                listed(hashes.keys())
            ));
        };

        Ok(Extra {
            name: SOURCE.to_string(),
            version: version.clone(),
            url: prebuilt
                .url
                .replace("{tag}", &resolved.tag)
                .replace("{version}", version)
                .replace("{target}", file),
            sha256: sha256.clone(),
            ..Extra::default()
        })
    }
}

/// Checks the hashes of each version in `pins` against `[build.prebuilt]`.
pub(super) fn check(name: &str, pins: &BTreeMap<String, Pin>, build: &Table) -> Result<(), String> {
    let targets: Vec<&String> = build
        .get("prebuilt")
        .and_then(|prebuilt| prebuilt.get("targets")?.as_table())
        .map_or(Vec::new(), |targets| targets.keys().collect());

    for (version, pin) in pins {
        let plain = |e: String| format!("recipe `{name}`: version {version}: {e}");

        if targets.is_empty() != pin.prebuilt.is_empty() {
            return Err(plain(
                "`prebuilt` holds the hash of each target's archive, and `[build.prebuilt.targets]` \
                 what the archive's name calls the target: a recipe has both or neither"
                    .into(),
            ));
        }

        if let Some(unknown) = pin.prebuilt.keys().find(|key| !targets.contains(key)) {
            return Err(plain(format!(
                "`prebuilt` has `{unknown}`, which `[build.prebuilt.targets]` has not"
            )));
        }
    }

    Ok(())
}

impl Prebuilt {
    /// Checks the table on its own.
    pub(super) fn check(&self) -> Result<(), String> {
        for (key, value) in [
            ("url", &self.url),
            ("static", &self.static_library),
            ("shared", &self.shared_library),
        ] {
            if value.is_empty() {
                return Err(format!("`[build.prebuilt]` has no `{key}`"));
            }
        }

        let known: Vec<String> = System::ALL
            .into_iter()
            .flat_map(target::targets)
            .filter_map(Target::bindings_platform)
            .collect();

        if let Some(unknown) = self.targets.keys().find(|key| !known.contains(key)) {
            return Err(format!(
                "`{unknown}` in `[build.prebuilt.targets]` is not a target; they are {}",
                known.join(", ")
            ));
        }

        Ok(())
    }

    /// Copies the two libraries of the unpacked archive `tree` into the module's `folder`, under
    /// the names a compiled library `name` has there.
    pub(super) fn install(
        &self,
        name: &str,
        system: System,
        tree: &Path,
        folder: &Path,
    ) -> Result<(), String> {
        let (static_ending, shared_ending) = match system {
            System::Windows => ("lib", "dll"),
            System::Macos | System::Ios => ("a", "dylib"),
            _ => ("a", "so"),
        };
        let copy = |from: &str, to: &Path| {
            let from = tree.join(from);

            std::fs::copy(&from, to)
                .map(drop)
                .map_err(|e| format!("{}: {e}", from.display()))
        };

        copy(
            &self.static_library,
            &folder.join(format!("lib{name}.{static_ending}")),
        )?;
        copy(
            &self.shared_library,
            &folder.join(format!("lib{name}.{shared_ending}")),
        )?;

        if let Some(from) = &self.import_library {
            let to = import_library(name, folder);

            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("{}: {e}", parent.display()))?;
            }

            copy(from, &to)?;
        }

        Ok(())
    }
}

/// One crate of a `Cargo.lock` that is on crates.io.
struct Crate {
    name: String,
    version: String,
    checksum: String,
}

impl Crate {
    fn called(&self) -> String {
        format!("{} {}", self.name, self.version)
    }
}

/// The crates that the text of a `Cargo.lock` takes from crates.io.
fn crates(lock: &str) -> Result<Vec<Crate>, String> {
    let lock: Table = toml::from_str(lock).map_err(|e| e.to_string())?;
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .ok_or("it lists no packages")?;

    Ok(packages
        .iter()
        .filter_map(|package| {
            let text = |key: &str| Some(package.get(key)?.as_str()?.to_string());

            // Only a package of a registry has one.
            Some(Crate {
                checksum: text("checksum")?,
                name: text("name")?,
                version: text("version")?,
            })
        })
        .collect())
}

/// Whether a crate's file `name` holds its licence.
fn is_license(name: &str) -> bool {
    let name = name.to_ascii_lowercase();

    [
        "license",
        "licence",
        "copying",
        "unlicense",
        "unlicence",
        "notice",
    ]
    .iter()
    .filter_map(|start| name.strip_prefix(start))
    .any(|rest| rest.is_empty() || rest.starts_with(['-', '_', '.', ' ']))
}

/// The licence files of the crate unpacked in `folder`, or the licence its manifest declares.
fn texts(folder: &Path) -> Result<Vec<String>, String> {
    let failed = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| failed(folder, e))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_license)
        })
        .collect();

    files.sort();

    if files.is_empty() {
        let manifest = folder.join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest).map_err(|e| failed(&manifest, e))?;
        let table: Table =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let license = table
            .get("package")
            .and_then(|package| package.get("license")?.as_str())
            .ok_or_else(|| format!("{} declares no license", folder.display()))?;

        return Ok(vec![format!("License: {license}")]);
    }

    files
        .iter()
        .map(|file| {
            let bytes = std::fs::read(file).map_err(|e| failed(file, e))?;

            Ok(String::from_utf8_lossy(&bytes).trim().replace("\r\n", "\n"))
        })
        .collect()
}

/// Each distinct text once, under the crates that have it.
fn written(entries: &[(String, Vec<String>)]) -> String {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();

    for (called, texts) in entries {
        for text in texts {
            match groups.iter_mut().find(|(known, _)| known == text) {
                Some((_, users)) => users.push(called),
                None => groups.push((text, vec![called])),
            }
        }
    }

    groups
        .iter()
        .map(|(text, users)| format!("{}\n\n{text}\n", users.join(", ")))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Cache {
    /// The folder with [`CRATES`] for the library of `resolved`, whose source is `tree`: the
    /// licences of the crates its `Cargo.lock` lists. They are downloaded once, each with the hash
    /// the lock pins; without `fetch`, a folder that is not there is `None`.
    pub(super) fn crate_notices(
        &self,
        resolved: &Resolved,
        tree: &Path,
        sha256: &str,
        fetch: bool,
    ) -> Result<Option<PathBuf>, String> {
        let Some(lock) = resolved
            .build
            .prebuilt
            .as_ref()
            .and_then(|prebuilt| prebuilt.cargo_lock.as_ref())
        else {
            return Ok(None);
        };
        let dir = tree.with_file_name(format!("{sha256}-crates"));

        if dir.is_dir() {
            return Ok(Some(dir));
        }

        if !fetch {
            return Err(super::fetch::not_fetched(resolved));
        }

        let lock = tree.join(lock);
        let text =
            std::fs::read_to_string(&lock).map_err(|e| format!("{}: {e}", lock.display()))?;
        let crates = crates(&text).map_err(|e| format!("{}: {e}", lock.display()))?;
        let staging = Staging::new(
            &self.root.join("sources").join(&resolved.name),
            &resolved.version,
        )?;
        let folder = staging.path().join("crates");
        let work = staging.path().join("work");

        for folder in [&folder, &work] {
            std::fs::create_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }

        let next = AtomicUsize::new(0);
        let entries = Mutex::new(Vec::new());
        let one = || {
            while let Some(item) = crates.get(next.fetch_add(1, Ordering::Relaxed)) {
                let read = notice(item, &work);
                let failed = read.is_err();

                entries
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((item.called(), read));

                if failed {
                    next.store(crates.len(), Ordering::Relaxed);
                }
            }
        };

        std::thread::scope(|scope| {
            for _ in 0..DOWNLOADS {
                scope.spawn(one);
            }
        });
        let mut entries = entries
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .into_iter()
            .map(|(called, read)| Ok((called, read?)))
            .collect::<Result<Vec<_>, String>>()?;

        entries.sort();
        let file = folder.join(CRATES);

        std::fs::write(&file, written(&entries)).map_err(|e| format!("{}: {e}", file.display()))?;
        publish(&folder, &dir)?;

        Ok(Some(dir))
    }
}

/// The licence texts of `item`, from its package, which is unpacked below `work`.
fn notice(item: &Crate, work: &Path) -> Result<Vec<String>, String> {
    let called = format!("{}-{}", item.name, item.version);
    let archive = work.join(format!("{called}.crate"));
    let url = format!(
        "https://static.crates.io/crates/{}/{called}.crate",
        item.name
    );
    let command = "jacket dep";

    crate::net::download(&url, Some(&item.checksum), &archive, command)?;
    crate::net::untar(&archive, work, command)?;

    texts(&work.join(called))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// A recipe that takes the library its project publishes for two targets, one of them for
    /// 1.0.0 alone.
    fn published() -> String {
        format!(
            r#"
module = "Small"

[source]
tag = "v{{version}}"
url = "https://example.com/{{tag}}.tar.gz"
root = "small-{{version}}"

[versions."1.0.0"]
sha256 = "{HASH}"
prebuilt.linux-x64 = "{HASH}"
prebuilt.windows-x64 = "{HASH}"

[versions."1.1.0"]
sha256 = "{HASH}"
prebuilt.linux-x64 = "{HASH}"

[bindings]
headers = ["@prebuilt/small.h"]
library = "libsmall"

[build.prebuilt]
url = "https://example.com/{{tag}}/small-{{target}}.zip"
targets.linux-x64 = "linux-amd64"
targets.windows-x64 = "win64"
static = "libsmall.a"
shared = "libsmall.so"
"#
        )
    }

    fn parse(text: &str) -> Result<Recipe, String> {
        Recipe::parse("small", text, &[])
    }

    #[test]
    fn a_target_has_the_archive_its_project_calls_it_by() {
        let recipe = parse(&published()).unwrap();
        let windows = Target::parse("x86_64-pc-windows-msvc").unwrap();
        let resolved = recipe.resolve_for("1.0.0", windows).unwrap();

        assert_eq!(resolved.sources.len(), 1);
        assert_eq!(resolved.sources[0].name, SOURCE);
        assert_eq!(
            resolved.sources[0].url,
            "https://example.com/v1.0.0/small-win64.zip"
        );
    }

    #[test]
    fn a_version_or_target_with_no_archive_is_an_error_naming_the_ones_there_are() {
        let recipe = parse(&published()).unwrap();
        let of = |version: &str, target: &str| {
            recipe
                .resolve_for(version, Target::parse(target).unwrap())
                .unwrap_err()
        };

        assert_eq!(
            of("1.1.0", "x86_64-pc-windows-msvc"),
            "small 1.1.0 is not published for windows-x64; it is for linux-x64"
        );
        assert_eq!(
            of("1.0.0", "aarch64-unknown-linux-gnu"),
            "small 1.0.0 is not published for linux-arm64; it is for linux-x64, windows-x64"
        );
        assert_eq!(
            of("2.0.0", "x86_64-unknown-linux-gnu"),
            "the small recipe has no hash of the library its project publishes for 2.0.0; it has \
             1.0.0, 1.1.0"
        );
    }

    #[test]
    fn a_mistake_in_a_published_library_is_an_error_naming_it() {
        parse(&published()).unwrap();

        for (from, to, said) in [
            ("static = \"libsmall.a\"\n", "", "has no `static`"),
            ("shared = \"libsmall.so\"\n", "", "has no `shared`"),
            (
                "targets.linux-x64 =",
                "targets.linux-amd64 =",
                "`linux-amd64`",
            ),
            (
                "targets.windows-x64 = \"win64\"\n",
                "",
                "`prebuilt` has `windows-x64`",
            ),
            (
                "prebuilt.windows-x64 = \"a",
                "prebuilt.windows-x64 = \"",
                "`prebuilt.windows-x64` is not 64",
            ),
            (
                "[build.prebuilt]",
                "[build]\nunits = [\"a.c\"]\n[build.prebuilt]",
                "compiles nothing",
            ),
            (
                "[build.prebuilt]",
                "[dependencies]\nzlib = \"1\"\n[build.prebuilt]",
                "has no `[dependencies]`",
            ),
        ] {
            assert!(published().contains(from), "{from}");
            let error = parse(&published().replace(from, to)).unwrap_err();

            assert!(error.contains(said), "{error}");
        }

        // Hashes with no table, and a version with none.
        let text = published();
        let (without, _) = text.split_once("[build.prebuilt]").unwrap();
        let without = without.replace("@prebuilt/", "");
        let error = parse(&without).unwrap_err();

        assert!(error.contains("compiled or published"), "{error}");
        let error = parse(&without.replace("library = \"libsmall\"\n", "")).unwrap_err();

        assert!(error.contains("both or neither"), "{error}");
        let error = parse(&format!(
            "{text}\n[versions.\"3.0.0\"]\nsha256 = \"{HASH}\"\n"
        ))
        .unwrap_err();

        assert!(error.contains("version 3.0.0"), "{error}");
        assert!(error.contains("both or neither"), "{error}");
    }

    #[test]
    fn only_the_crates_of_a_registry_are_listed() {
        let lock = "version = 4\n[[package]]\nname = \"own\"\nversion = \"0.0.0\"\n\
                    [[package]]\nname = \"a\"\nversion = \"1.0.0\"\nchecksum = \"00\"\n";
        let found = crates(lock).unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].called(), "a 1.0.0");
        assert!(crates("version = 4").is_err());
    }

    #[test]
    fn a_licence_file_is_known_by_its_name() {
        for name in [
            "LICENSE",
            "LICENSE-MIT",
            "licence.txt",
            "COPYING",
            "NOTICE.md",
        ] {
            assert!(is_license(name), "{name}");
        }

        for name in ["licensed.rs", "README.md", "noticed"] {
            assert!(!is_license(name), "{name}");
        }
    }

    #[test]
    fn a_text_is_written_once_under_the_crates_that_have_it() {
        let text = |name: &str, text: &str| (name.to_string(), vec![text.to_string()]);
        let all = written(&[text("a 1", "MIT"), text("b 2", "Zlib"), text("c 3", "MIT")]);

        assert_eq!(all, "a 1, c 3\n\nMIT\n\nb 2\n\nZlib\n");
    }
}
