//! What `jacket dep` and the build read from outside the project, on arbitrary text: the
//! gitlinks (`git ls-files -s -z`) and `.gitmodules` (`git config -z --list`) output, which are
//! the lock; `git ls-remote` output; a dependency spec; and a dependency's own `jacket.toml`.
//!
//! The input is those four texts, separated by `0xff` bytes (never in UTF-8 text). Every input
//! must read without panicking, and nothing read may name a folder outside the project: each
//! submodule path is a plain relative folder, and each search folder a dependency's own
//! `jacket.toml` adds is inside that dependency (or, for a module at its root, the folder that
//! holds it).
use std::path::{Component, Path, PathBuf};

use jacket_config::packages::dependency_roots;
use jacket_config::{Config, Files};
use jacket_dep::dep::git::{parse_gitlinks, parse_head, parse_ls_remote};
use jacket_dep::dep::types::{RefName, SubPath};
use jacket_dep::dep::{package, spec};

/// The project and its one dependency, `d`, whose `jacket.toml` is the input's last text.
const PROJECT: &str = "/p";
const DEPENDENCY: &str = "/p/modules/d";

struct Project(String);

impl Files for Project {
    fn is_file(&self, path: &Path) -> bool {
        path == Path::new(DEPENDENCY).join("jacket.toml")
    }

    fn read(&self, path: &Path) -> std::io::Result<String> {
        if self.is_file(path) {
            Ok(self.0.clone())
        } else {
            Err(std::io::ErrorKind::NotFound.into())
        }
    }
}

pub fn jacket_dep(data: &[u8]) {
    let mut parts = data
        .split(|&b| b == 0xff)
        .map(|part| String::from_utf8_lossy(part).into_owned());
    let mut next = || parts.next().unwrap_or_default();
    let (staged, config, remote, manifest) = (next(), next(), next(), next());

    for submodule in parse_gitlinks(&staged, &config, "") {
        assert_inside(&submodule.path);
    }

    for line in [&staged, &config, &remote]
        .into_iter()
        .flat_map(|t| t.split(['\0', '\n']))
    {
        if let Ok(path) = SubPath::parse(line) {
            assert_inside(&path);
        }

        let _ = spec::parse(line);
    }

    if let Ok(tags) = parse_ls_remote(&remote) {
        for tag in tags {
            let name = tag.name.as_str();

            assert!(
                RefName::parse(name).is_ok_and(|again| again.as_str() == name),
                "tag `{name}` does not read back"
            );
        }
    }

    let _ = parse_head(&remote);
    let _ = package::read_text(&manifest);
    roots_stay_inside(manifest);
}

/// A submodule path joined onto the project is a folder below it.
fn assert_inside(path: &SubPath) {
    let base = Path::new(PROJECT);
    let joined = path.under(base);

    assert!(
        Path::new(path.as_str())
            .components()
            .all(|c| matches!(c, Component::Normal(_))),
        "submodule path `{}` is not a plain relative folder",
        path.as_str()
    );
    assert!(
        joined.starts_with(base) && joined != base,
        "`{}` leaves the project",
        path.as_str()
    );
}

/// The search folders `d`'s `jacket.toml` adds are inside `d`, or `d`'s parent for a module at
/// its root.
fn roots_stay_inside(manifest: String) {
    let config: Config =
        toml::from_str("[dependencies]\nd = { git = \"x/d\", tag = \"v1\" }\n").expect("project");
    let Ok(roots) = dependency_roots(&Project(manifest), Path::new(PROJECT), &config) else {
        return;
    };
    let dependency = Path::new(DEPENDENCY);
    let folders = roots
        .packages
        .iter()
        .flat_map(|(_, paths)| paths)
        .chain(&roots.modules);

    for folder in folders {
        let folder = lexical(folder);

        assert!(
            folder.starts_with(dependency) || folder == Path::new("/p/modules"),
            "a dependency's jacket.toml adds the search folder {}",
            folder.display()
        );
    }
}

/// `path` with `.` and `..` parts resolved by text, as the file system would without links.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();

    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }

    out
}
