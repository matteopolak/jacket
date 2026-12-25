//! A dependency's own `jacket.toml`, read as data.
//!
//! Only `[package]`, `[dependencies]` and the import folders of `[project]` are read, because
//! everything else (`[target]`, `[lint]`, `[fmt]`, `[experimental]`, runners) belongs to whoever
//! builds the program. A dependency can never change how the program that uses it builds.
use std::collections::BTreeMap;
use std::path::Path;

use jacket_config::{Dependency, FILE_NAME, Package};

/// What a dependency says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    /// The `[package]` table; empty when absent or invalid.
    pub package: Package,
    /// The `[dependencies]` table; empty when absent or invalid.
    pub dependencies: BTreeMap<String, Dependency>,
}

/// The tables of `text` that a dependency may set. An error says what is invalid: the text is not
/// TOML, or `[package]` or `[dependencies]` does not read (with the key it stopped at).
pub fn read_text(text: &str) -> Result<Manifest, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let package: Package = match table.get("package") {
        Some(value) => value
            .clone()
            .try_into()
            .map_err(|e: toml::de::Error| format!("`[package]` is invalid: {e}"))?,
        None => Package::default(),
    };
    let dependencies: BTreeMap<String, Dependency> = match table.get("dependencies") {
        Some(value) => value
            .clone()
            .try_into()
            .map_err(|e: toml::de::Error| format!("`[dependencies]` is invalid: {e}"))?,
        None => BTreeMap::new(),
    };

    Ok(Manifest {
        package,
        dependencies,
    })
}

/// The manifest of the checkout at `dir`; `None` without a `jacket.toml`. A file that cannot be
/// read or is invalid is an error naming it.
pub fn read(dir: &Path) -> Result<Option<Manifest>, String> {
    let path = dir.join(FILE_NAME);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };

    read_text(&text)
        .map(Some)
        .map_err(|why| format!("{}: {why}", path.display()))
}

/// The manifest of a workspace member's folder, with its workspace's shared tables applied
/// (a member's `version` or `jacket-version` may come from `[workspace.package]`).
pub fn read_member(dir: &Path) -> Result<Manifest, String> {
    let location = jacket_config::Location {
        dir: dir.to_path_buf(),
    };
    let loaded = jacket_config::load_at(&jacket_config::Disk, location)
        .map_err(|e| format!("{}: {e}", dir.join(FILE_NAME).display()))?;

    Ok(Manifest {
        package: loaded.config.package,
        dependencies: loaded.config.dependencies,
    })
}

/// Whether a workspace member is offered as a dependency: a member marked `publish = false` is
/// internal to its repository.
fn published(member: &jacket_config::workspace::Member) -> Result<bool, String> {
    Ok(read_member(&member.dir)?.package.publish != Some(false))
}

/// The package names of the workspace at `checkout` that can be depended on; empty when it is
/// not a workspace. A member whose `jacket.toml` is invalid is an error.
pub fn member_names(checkout: &Path) -> Result<Vec<String>, String> {
    published_names(members_of(checkout)?)
}

/// The members of the workspace at `checkout`: none without a `jacket.toml`, and an error when
/// it or a member's is invalid.
fn members_of(checkout: &Path) -> Result<Vec<jacket_config::workspace::Member>, String> {
    if !checkout.join(jacket_config::FILE_NAME).is_file() {
        return Ok(Vec::new());
    }

    jacket_config::workspace::members(&jacket_config::Disk, checkout).map_err(|e| e.to_string())
}

/// The names of the members that are offered as dependencies.
fn published_names(members: Vec<jacket_config::workspace::Member>) -> Result<Vec<String>, String> {
    let mut names = Vec::new();

    for member in members {
        if published(&member)? {
            names.push(member.name);
        }
    }

    Ok(names)
}

/// Where the module `name` of a repository is, relative to `checkout`. A repository that
/// declares a `[workspace]` is asked first: the member whose package name is `name`, followed by
/// its own `[package] module` when it has one. Any other repository is read by convention, as
/// `modules/<name>` and then `<name>`, each holding a `module.jai`, so a repository needs no
/// `jacket.toml`. A module is imported by its folder's name, so a member's folder must be
/// called `name`.
pub fn find_member(checkout: &Path, name: &str) -> Result<String, String> {
    let members = members_of(checkout)?;

    if let Some(member) = members.iter().find(|m| m.name == name) {
        if !published(member)? {
            return Err(format!(
                "{name} is internal to the repository (`publish = false`), so it is not offered as a dependency"
            ));
        }

        let folder = member
            .dir
            .strip_prefix(checkout)
            .map_err(|_| "a member is outside the repository".to_string())?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        if folder.last().map(String::as_str) != Some(name) {
            return Err(format!(
                "member {name} lives in a folder called {}, but a module is imported by its folder's name",
                folder.last().map_or("", String::as_str)
            ));
        }

        let mut path = folder.join("/");

        if let Some(module) = read_member(&member.dir)?.package.module {
            let module = module.trim_matches('/');

            if !module.is_empty() {
                path = format!("{path}/{module}");
            }
        }

        return Ok(path);
    }

    // `modules`, then the folders `[workspace] modules` adds: a module may be nested
    // (`Extensions/Toml`), and is imported by that name from the root. Last, the repository's
    // own folder.
    let roots = module_roots(checkout)?;

    for dir in roots
        .iter()
        .map(|root| format!("{root}/{name}"))
        .chain([name.to_string()])
    {
        if checkout.join(&dir).join("module.jai").is_file() {
            return Ok(dir);
        }
    }

    let mut found = published_names(members)?;

    found.extend(roots.iter().flat_map(|root| modules_under(checkout, root)));
    found.sort();
    found.dedup();

    Err(if found.is_empty() {
        format!(
            "it has no module named {name}: no `{}/{name}/module.jai`",
            roots.join("`, `")
        )
    } else {
        format!("it has no module named {name}; it has {}", found.join(", "))
    })
}

/// The module roots of a repository (`modules` and `[workspace] modules`), or why its
/// `jacket.toml` names one that is not inside it.
fn module_roots(checkout: &Path) -> Result<Vec<String>, String> {
    jacket_config::workspace::module_roots(&jacket_config::Disk, checkout)
        .map_err(|error| format!("{}: {}", error.path.display(), error.message))
}

/// The names of the modules below the folder `root` of `checkout`: each folder holding a
/// `module.jai`, as a path from `root` (`Extensions/Toml`). A module's own folders are not
/// searched.
fn modules_under(checkout: &Path, root: &str) -> Vec<String> {
    fn walk(dir: &Path, name: &str, out: &mut Vec<String>, depth: usize) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let file = entry.file_name().to_string_lossy().into_owned();

            if !path.is_dir() || file.starts_with('.') {
                continue;
            }

            let name = if name.is_empty() {
                file
            } else {
                format!("{name}/{file}")
            };

            if path.join("module.jai").is_file() {
                out.push(name);
            } else if depth < 4 {
                walk(&path, &name, out, depth + 1);
            }
        }
    }

    let mut found = Vec::new();

    walk(&checkout.join(root), "", &mut found, 0);
    found
}

/// Where the module of a checkout is, relative to its root: `""` for the root itself.
pub fn find_module(
    checkout: &Path,
    manifest: &Manifest,
    asked: Option<&str>,
) -> Result<String, String> {
    let has = |dir: &str| checkout.join(dir).join("module.jai").is_file();
    let tidy = |dir: &str| dir.trim_matches('/').trim_start_matches("./").to_string();

    if let Some(dir) = asked.or(manifest.package.module.as_deref()) {
        let dir = tidy(dir);

        return if has(&dir) {
            Ok(dir)
        } else {
            Err(format!(
                "{} has no module.jai",
                if dir.is_empty() {
                    "the repository root".to_string()
                } else {
                    dir
                }
            ))
        };
    }

    if has("") {
        return Ok(String::new());
    }

    let mut found: Vec<String> = std::fs::read_dir(checkout.join("modules"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("module.jai").is_file())
        .map(|e| format!("modules/{}", e.file_name().to_string_lossy()))
        .collect();

    found.sort();

    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err("it has no module.jai at its root and no modules/<Name>/module.jai".into()),
        many => Err(format!(
            "it has several modules ({}) and none at its root",
            many.join(", ")
        )),
    }
}

/// The name a module is imported by: its path below the module root that holds it
/// (`Extensions/Toml` in `stdlib`), else its folder's name, or `fallback` (the dependency's
/// name) for the repository root.
pub fn import_name(checkout: &Path, module: &str, fallback: &str) -> String {
    let roots = module_roots(checkout).unwrap_or_default();

    if let Some(rest) = import_below_root(module, &roots) {
        return rest.to_string();
    }

    module
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

/// Why this jacket cannot use a package, if it cannot.
pub fn check_jacket_version(package: &Package, jacket: &str) -> Result<(), String> {
    let Some(text) = &package.jacket_version else {
        return Ok(());
    };
    let req = semver::VersionReq::parse(text)
        .map_err(|e| format!("jacket-version `{text}` is not a version range: {e}"))?;
    let have = semver::Version::parse(jacket).map_err(|e| e.to_string())?;
    // A prerelease build of jacket counts as its release for this check.
    let release = semver::Version::new(have.major, have.minor, have.patch);

    if req.matches(&release) {
        Ok(())
    } else {
        Err(format!(
            "it requires jacket {text}, and this is jacket {jacket}"
        ))
    }
}

/// A note when the package does not list the operating system this runs on.
pub fn platform_note(package: &Package, host: &str) -> Option<String> {
    (!package.platforms.is_empty() && !package.platforms.iter().any(|p| p == host)).then(|| {
        format!(
            "it lists {} as its platforms, and this is {host}",
            package.platforms.join(", ")
        )
    })
}

/// `module` below the one of `roots` that holds it (`Extensions/Toml` for `stdlib/Extensions/Toml`
/// under `stdlib`); `None` when none does.
pub fn import_below_root<'a>(module: &'a str, roots: &[String]) -> Option<&'a str> {
    roots.iter().find_map(|root| {
        module
            .trim_matches('/')
            .strip_prefix(root.as_str())
            .and_then(|rest| rest.strip_prefix('/'))
            .filter(|rest| !rest.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_with_an_invalid_manifest_is_named_not_left_out() {
        let dir = test_support::TempDir::new("dep-member-invalid");

        dir.write("jacket.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n");
        dir.write("a/jacket.toml", "[package]\nname = \"a\"\n");
        dir.write("a/module.jai", "");
        dir.write("b/jacket.toml", "[package\n");

        for error in [
            member_names(&dir).unwrap_err(),
            find_member(&dir, "a").unwrap_err(),
        ] {
            assert!(
                error.contains("b/jacket.toml") || error.contains("b\\jacket.toml"),
                "{error}"
            );
        }
    }

    #[test]
    fn only_package_dependencies_and_import_folders_are_read() {
        let manifest = read_text(
            "[package]\nname = \"my_lib\"\nversion = \"1.2.0\"\nmodule = \"src/My_Lib\"\njacket-version = \">=0.40\"\nplatforms = [\"macos\"]\n\
             [dependencies]\nutf8 = { git = \"x/utf8\", version = \"^0.4\" }\n\
             [project]\nentry = [\"evil.jai\"]\nimport-path = [\"vendor\"]\n[target.pico]\ntriple = \"t\"\n[lint]\nmax-nesting = 1\n",
        )
        .unwrap();

        assert_eq!(manifest.package.name.as_deref(), Some("my_lib"));
        assert_eq!(manifest.package.module.as_deref(), Some("src/My_Lib"));
        assert_eq!(
            manifest.dependencies["utf8"].version.as_deref(),
            Some("^0.4")
        );
        assert!(read_text("[package\n").is_err());
        assert_eq!(read_text("").unwrap(), Manifest::default());
    }

    #[test]
    fn an_invalid_manifest_is_an_error_that_names_the_file_and_the_key() {
        let error = read_text("[package]\njacket-version = 5\n").unwrap_err();

        assert!(
            error.contains("[package]") && error.contains("jacket-version"),
            "{error}"
        );
        let error = read_text("[dependencies]\nutf8 = 3\n").unwrap_err();

        assert!(error.contains("[dependencies]"), "{error}");

        let dir = test_support::TempDir::new("dep-package-invalid");

        assert_eq!(read(&dir).unwrap(), None);
        dir.write("jacket.toml", "[package\n");
        let error = read(&dir).unwrap_err();

        assert!(error.contains("jacket.toml"), "{error}");
    }

    #[test]
    fn requirements_and_platforms_are_checked_against_this_jacket() {
        let package = |req: &str| Package {
            jacket_version: Some(req.into()),
            ..Package::default()
        };

        assert!(check_jacket_version(&package(">=0.40"), "0.41.0").is_ok());
        assert!(check_jacket_version(&package(">=0.40"), "0.41.0-rc.1").is_ok());
        let error = check_jacket_version(&package(">=0.40"), "0.39.0").unwrap_err();

        assert!(
            error.contains(">=0.40") && error.contains("0.39.0"),
            "{error}"
        );
        assert!(check_jacket_version(&package("nope"), "0.39.0").is_err());
        assert!(check_jacket_version(&Package::default(), "0.39.0").is_ok());
        let linux = Package {
            platforms: vec!["linux".into()],
            ..Package::default()
        };

        assert!(platform_note(&linux, "macos").unwrap().contains("linux"));
        assert!(platform_note(&linux, "linux").is_none());
        assert!(platform_note(&Package::default(), "macos").is_none());
    }

    #[test]
    fn modules_are_found_at_the_root_in_a_single_folder_or_where_told() {
        let dir = test_support::TempDir::new("dep-package");
        let none = Manifest::default();

        assert!(find_module(&dir, &none, None).is_err());
        dir.write("modules/Only/module.jai", "");
        assert_eq!(find_module(&dir, &none, None).unwrap(), "modules/Only");
        dir.write("modules/Other/module.jai", "");
        let error = find_module(&dir, &none, None).unwrap_err();

        assert!(
            error.contains("modules/Only") && error.contains("modules/Other"),
            "{error}"
        );
        assert_eq!(
            find_module(&dir, &none, Some("modules/Other/")).unwrap(),
            "modules/Other"
        );
        assert!(find_module(&dir, &none, Some("nowhere")).is_err());
        dir.write("module.jai", "");
        assert_eq!(find_module(&dir, &none, None).unwrap(), "");
        let named = Manifest {
            package: Package {
                module: Some("modules/Only".into()),
                ..Package::default()
            },
            ..Manifest::default()
        };

        assert_eq!(find_module(&dir, &named, None).unwrap(), "modules/Only");
    }

    #[test]
    fn a_module_is_imported_by_its_folders_name() {
        assert_eq!(
            import_name(Path::new("/none"), "src/My_Lib", "dep"),
            "My_Lib"
        );
        assert_eq!(import_name(Path::new("/none"), "", "dep"), "dep");
    }
}
