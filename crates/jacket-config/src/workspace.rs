//! Workspaces: several packages in one repository, with settings shared from the root.
//!
//! A root `jacket.toml` lists its members (`[workspace] members = ["modules/*"]`). Loading a
//! member's file lays the root's `[workspace.*]` tables under the member's own, key by key, so a
//! member overrides what it sets and inherits the rest. Dependencies are the exception: a member
//! opts in per entry with `name = { workspace = true }`. See `docs/tools/dependencies.md`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::schema::{
    Doc, Experimental, Format, Lint, Output, Postgres, Resolver, Target, Test, Toolchain,
};
use crate::version::{Scheme, parse_range, parse_tag};
use crate::{Config, ConfigError, Dependency, FILE_NAME, Files, Package};

/// `[workspace]`: several packages in one repository. Each table below applies to every member
/// (and to the root itself) and a member's own table overrides it key by key, except
/// `dependencies`, which a member opts into with `name = { workspace = true }`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Workspace {
    /// Member folders relative to the root. `*` matches within one path part (`modules/*`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// Folders below which every folder holding a `module.jai` is a module, nested names such
    /// as `Extensions/Toml` included. Added to `modules`, which is always one. Relative to the
    /// root, and inside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    /// `[workspace.package]`: `version`, `jacket-version` and `platforms` of every member. A
    /// member's `name`, `module` and `import-path` are its own.
    #[serde(default, skip_serializing_if = "Package::is_empty")]
    pub package: Package,
    /// `[workspace.toolchain]`.
    #[serde(default, skip_serializing_if = "Toolchain::is_empty")]
    pub toolchain: Toolchain,
    /// `[workspace.lint]`.
    #[serde(default, skip_serializing_if = "Lint::is_empty")]
    pub lint: Lint,
    /// `[workspace.format]`.
    #[serde(default, skip_serializing_if = "Format::is_empty")]
    pub format: Format,
    /// `[workspace.experimental]`.
    #[serde(default, skip_serializing_if = "Experimental::is_empty")]
    pub experimental: Experimental,
    /// `[workspace.output]`.
    #[serde(default, skip_serializing_if = "Output::is_empty")]
    pub output: Output,
    /// `[workspace.postgres]`.
    #[serde(default, skip_serializing_if = "Postgres::is_empty")]
    pub postgres: Postgres,
    /// `[workspace.test]`.
    #[serde(default, skip_serializing_if = "Test::is_empty")]
    pub test: Test,
    /// `[workspace.doc]`.
    #[serde(default, skip_serializing_if = "Doc::is_empty")]
    pub doc: Doc,
    /// `[workspace.resolver]`.
    #[serde(default, skip_serializing_if = "Resolver::is_empty")]
    pub resolver: Resolver,
    /// `[workspace.target.<name>]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub target: BTreeMap<String, Target>,
    /// `[workspace.profile.<name>]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profile: BTreeMap<String, crate::profile::Profile>,
    /// `[workspace.dependencies]`: dependencies pinned once, as one submodule under the root.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, Dependency>,
}

impl Workspace {
    /// Whether no key is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One member package of a workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// `[package] name`, else the folder's name.
    pub name: String,
    /// The member's folder, which holds its `jacket.toml`.
    pub dir: PathBuf,
}

fn fail(file: &Path, message: impl Into<String>) -> ConfigError {
    ConfigError {
        path: file.to_path_buf(),
        message: message.into(),
    }
}

/// Whether `text` matches `pattern`, where `*` matches any run of characters.
fn glob(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, tail)) => {
            let Some(rest) = text.strip_prefix(head) else {
                return false;
            };

            (0..=rest.len())
                .filter(|at| rest.is_char_boundary(*at))
                .any(|at| glob(tail, &rest[at..]))
        }
    }
}

/// Whether `dir` is a git checkout of its own (a submodule's `.git` file, or a clone's folder).
fn is_checkout(fs: &dyn Files, dir: &Path) -> bool {
    fs.is_file(&dir.join(".git"))
        || fs
            .dirs(dir)
            .iter()
            .any(|d| d.file_name().is_some_and(|n| n == ".git"))
}

/// The member folders `patterns` name under `root`, sorted. A pattern is a relative path whose
/// parts may hold `*`. A folder a pattern spells out must hold a `jacket.toml`; a folder a `*`
/// matched without one is skipped.
pub fn member_dirs(
    fs: &dyn Files,
    root: &Path,
    patterns: &[String],
) -> Result<Vec<PathBuf>, ConfigError> {
    let file = root.join(FILE_NAME);
    let mut found = Vec::new();

    for pattern in patterns {
        let parts: Vec<&str> = pattern
            .trim_end_matches('/')
            .split('/')
            .filter(|p| *p != ".")
            .collect();

        if parts.is_empty()
            || parts.iter().any(|p| p.is_empty() || *p == "..")
            || pattern.starts_with('/')
        {
            return Err(fail(
                &file,
                format!("workspace member `{pattern}` must be a folder inside the workspace"),
            ));
        }

        let mut here = vec![root.to_path_buf()];

        for part in &parts {
            here = here
                .iter()
                .flat_map(|dir| {
                    if part.contains('*') {
                        fs.dirs(dir)
                            .into_iter()
                            .filter(|d| {
                                d.file_name()
                                    .is_some_and(|n| glob(part, &n.to_string_lossy()))
                            })
                            .collect()
                    } else {
                        vec![dir.join(part)]
                    }
                })
                .collect();
        }

        let literal = !pattern.contains('*');

        for dir in here {
            if fs.is_file(&dir.join(FILE_NAME)) {
                // A `*` also matches the dependencies cloned beside the members; they are not
                // members, whatever they hold.
                if !literal && is_checkout(fs, &dir) {
                    continue;
                }

                found.push(dir);
            } else if literal {
                return Err(fail(
                    &file,
                    format!("workspace member `{pattern}` has no {FILE_NAME}"),
                ));
            }
        }
    }

    found.sort();
    found.dedup();
    Ok(found)
}

/// The folder every repository searches for modules without being told to.
pub const IMPLICIT_MODULE_ROOT: &str = "modules";

/// The module roots of the repository at `root`: `modules`, then each `[workspace] modules`
/// folder, as relative paths with `/` separators. A repository with no `jacket.toml` has the
/// implicit one only. A folder that is absolute or leaves the repository is an error naming the
/// file, as the file is data of a repository that may not be the user's own.
pub fn module_roots(fs: &dyn Files, root: &Path) -> Result<Vec<String>, ConfigError> {
    let file = root.join(FILE_NAME);
    let mut roots = vec![IMPLICIT_MODULE_ROOT.to_string()];

    if !fs.is_file(&file) {
        return Ok(roots);
    }

    let text = crate::read(fs, &file)?;

    if !text.contains("modules") {
        return Ok(roots);
    }

    let (config, _) = crate::parse_lenient(&text).map_err(|message| fail(&file, message))?;

    for folder in &config.workspace.modules {
        let tidy = folder
            .trim_start_matches("./")
            .trim_end_matches('/')
            .to_string();

        if tidy.is_empty()
            || tidy.starts_with(['/', '\\'])
            || tidy.as_bytes().get(1) == Some(&b':')
            || tidy.split(['/', '\\']).any(|part| part == "..")
        {
            return Err(fail(
                &file,
                format!("workspace module root `{folder}` must be a folder inside the repository"),
            ));
        }

        if !roots.contains(&tidy) {
            roots.push(tidy);
        }
    }

    Ok(roots)
}

/// The members of the workspace rooted at `root` (a folder whose `jacket.toml` has
/// `[workspace] members`), by package name.
pub fn members(fs: &dyn Files, root: &Path) -> Result<Vec<Member>, ConfigError> {
    let file = root.join(FILE_NAME);
    let text = crate::read(fs, &file)?;
    let config = crate::parse(&text).map_err(|message| fail(&file, message))?;
    let mut out = Vec::new();

    for dir in member_dirs(fs, root, &config.workspace.members)? {
        let own = dir.join(FILE_NAME);
        let text = crate::read(fs, &own)?;
        let package = crate::parse(&text)
            .map_err(|message| fail(&own, message))?
            .package;
        let name = package.name.unwrap_or_else(|| {
            dir.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        });

        out.push(Member {
            name,
            dir,
        });
    }

    Ok(out)
}

/// The workspace root above `dir`: the nearest ancestor whose `[workspace] members` includes
/// `dir`, with its workspace table.
pub fn root_of(fs: &dyn Files, dir: &Path) -> Result<Option<(PathBuf, Workspace)>, ConfigError> {
    for ancestor in dir.ancestors().skip(1) {
        let file = ancestor.join(FILE_NAME);

        if !fs.is_file(&file) {
            continue;
        }

        // A file above the folder that cannot be read (a sandbox hides it, permissions deny it)
        // cannot be shown to list the folder as a member, and the folder's own file is already
        // read: only that one is an error.
        let Ok(text) = crate::read(fs, &file) else {
            continue;
        };

        if !text.contains("workspace") {
            continue;
        }

        let config = crate::parse(&text).map_err(|message| fail(&file, message))?;

        if !config.workspace.members.is_empty()
            && member_dirs(fs, ancestor, &config.workspace.members)?
                .iter()
                .any(|member| member == dir)
        {
            return Ok(Some((ancestor.to_path_buf(), config.workspace)));
        }
    }

    Ok(None)
}

/// The member folder of the workspace rooted at `root` that holds `module` (a path relative to
/// `root`, such as the `module` of a dependency's entry): the nearest folder at or above it
/// that is a member. `None` when `module` is not inside a member of that workspace.
pub fn member_of(fs: &dyn Files, root: &Path, module: &str) -> Option<PathBuf> {
    let module = module.trim_matches('/');

    if module.is_empty() {
        return None;
    }

    root.join(module)
        .ancestors()
        .take_while(|dir| *dir != root)
        .find(|dir| matches!(root_of(fs, dir), Ok(Some((found, _))) if found == root))
        .map(Path::to_path_buf)
}

/// Fills in `own` with every key of `shared` it does not set. Tables merge; any other value
/// (a scalar, an array) is taken whole from `own`.
fn lay_under(own: &mut toml::Table, shared: toml::Table) {
    for (key, value) in shared {
        match (own.get_mut(&key), value) {
            (Some(toml::Value::Table(own)), toml::Value::Table(shared)) => lay_under(own, shared),
            (Some(_), _) => {}
            (None, value) => {
                own.insert(key, value);
            }
        }
    }
}

/// What a member takes from `workspace` without asking: every table but `dependencies` and
/// `members`, and the `[package]` keys that describe the whole workspace.
fn shared_tables(workspace: &Workspace) -> toml::Table {
    let shared = Config {
        toolchain: workspace.toolchain.clone(),
        lint: workspace.lint.clone(),
        format: workspace.format.clone(),
        experimental: workspace.experimental.clone(),
        output: workspace.output.clone(),
        postgres: workspace.postgres.clone(),
        test: workspace.test.clone(),
        doc: workspace.doc.clone(),
        resolver: workspace.resolver.clone(),
        target: workspace.target.clone(),
        profile: workspace.profile.clone(),
        package: Package {
            version: workspace.package.version.clone(),
            jacket_version: workspace.package.jacket_version.clone(),
            platforms: workspace.package.platforms.clone(),
            ..Package::default()
        },
        ..Config::default()
    };

    toml::Table::try_from(&shared).unwrap_or_default()
}

/// A `{ workspace = true }` entry resolved against `[workspace.dependencies]`: the pinned entry,
/// narrowed by the member's `version` if it gave one. Its folder is rewritten to be relative to
/// the member, which is `depth` folders below the root.
fn resolve_dependency(
    name: &str,
    own: &Dependency,
    shared: &Workspace,
    depth: usize,
) -> Result<Dependency, String> {
    let Some(pinned) = shared.dependencies.get(name) else {
        return Err(format!(
            "`{name}` says `workspace = true`, but `[workspace.dependencies]` has no `{name}`"
        ));
    };
    let repins = [
        ("git", !own.git.is_empty()),
        ("bindings", own.bindings.is_some()),
        ("resolved", own.resolved.is_some()),
        ("sha256", own.sha256.is_some()),
        ("tag", own.tag.is_some()),
        ("rev", own.rev.is_some()),
        ("path", own.path.is_some()),
        ("module", own.module.is_some()),
        ("scheme", own.scheme.is_some()),
        ("tag-prefix", own.tag_prefix.is_some()),
        ("min-release-age", own.min_release_age.is_some()),
        ("shared", own.shared),
    ];

    if let Some((key, _)) = repins.iter().find(|(_, set)| *set) {
        return Err(format!(
            "`{name}` sets `{key}` next to `workspace = true`; a member may narrow `version` but not repin, which is done in `[workspace.dependencies]`"
        ));
    }

    let mut entry = pinned.clone();

    entry.workspace = true;

    if let Some(range) = &own.version {
        let scheme = pinned
            .scheme
            .as_deref()
            .map_or(Ok(Scheme::default()), Scheme::parse)?;
        let wanted = parse_range(scheme, range)?;

        if let Some(tag) = &pinned.tag {
            let held = parse_tag(scheme, pinned.tag_prefix.as_deref(), tag)
                .is_some_and(|version| wanted.matches(&version));

            if !held {
                return Err(format!(
                    "`{name}` asks for `{range}`, but the workspace pins {tag}"
                ));
            }
        }

        entry.version = Some(range.clone());
    }

    if depth > 0 && entry.bindings.is_none() {
        let path = entry
            .path
            .clone()
            .unwrap_or_else(|| format!("modules/{name}"));

        entry.path = Some(format!("{}{path}", "../".repeat(depth)));
    }

    Ok(entry)
}

/// `config`, parsed from `text` at `dir`, with its workspace applied: the root's shared tables
/// laid under it and its `{ workspace = true }` dependencies resolved. Also the workspace root,
/// when `dir` is one or belongs to one. A file outside any workspace comes back unchanged.
pub(crate) fn inherit(
    fs: &dyn Files,
    dir: &Path,
    text: &str,
    config: Config,
) -> Result<(Config, Option<PathBuf>), ConfigError> {
    let file = dir.join(FILE_NAME);
    let (root, workspace) = if config.workspace.members.is_empty() {
        match root_of(fs, dir)? {
            Some(found) => found,
            None => {
                return match config
                    .dependencies
                    .iter()
                    .find(|(_, entry)| entry.workspace)
                {
                    Some((name, _)) => Err(fail(
                        &file,
                        format!(
                            "dependency `{name}` says `workspace = true`, but this folder is not a member of a workspace"
                        ),
                    )),
                    None => Ok((config, None)),
                };
            }
        }
    } else {
        (dir.to_path_buf(), config.workspace.clone())
    };
    let depth = dir
        .strip_prefix(&root)
        .map_or(0, |rel| rel.components().count());
    let mut own: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| fail(&file, e.to_string()))?;

    lay_under(&mut own, shared_tables(&workspace));
    let mut merged: Config = toml::Value::Table(own)
        .try_into()
        .map_err(|e: toml::de::Error| fail(&file, e.to_string()))?;

    for (name, entry) in &config.dependencies {
        if entry.workspace {
            let resolved = resolve_dependency(name, entry, &workspace, depth)
                .map_err(|message| fail(&file, message))?;

            merged.dependencies.insert(name.clone(), resolved);
        } else if let Some(pinned) = workspace.dependencies.get(name)
            // What `jacket dep` writes for the workspace (`shared`) is the one version the
            // members' own entries of a library are solved to, not a pin they repeat.
            && !(pinned.shared && pinned.bindings.is_some() && entry.bindings.is_some())
        {
            return Err(fail(
                &file,
                format!(
                    "`{name}` is pinned in `[workspace.dependencies]`; write `{name} = {{ workspace = true }}` instead of pinning it again"
                ),
            ));
        }
    }

    Ok((merged, Some(root)))
}

/// The files whose settings `dir`'s file can take: the `jacket.toml` of every folder above `dir`,
/// nearest first. A tool that caches what it read from `dir`'s file keeps these in its key.
pub fn enclosing_files(fs: &dyn Files, dir: &Path) -> Vec<PathBuf> {
    dir.ancestors()
        .skip(1)
        .map(|up| up.join(FILE_NAME))
        .filter(|file| fs.is_file(file))
        .collect()
}

/// `config`, the settings of the file in `dir`, with the `[format]`, `[doc.format]` and `[lint]`
/// keys it leaves unset taken from the files above it, the nearest first. What names paths
/// (`ignore`, `exclude`, `overrides`) is relative to the folder it was written in and stays there.
pub(crate) fn inherit_enclosing(
    fs: &dyn Files,
    dir: &Path,
    config: Config,
) -> Result<Config, ConfigError> {
    let mut shared = toml::Table::new();

    for file in enclosing_files(fs, dir) {
        let Some(above) = fs
            .read(&file)
            .ok()
            .and_then(|text| text.parse::<toml::Table>().ok())
        else {
            continue;
        };
        let mut found = toml::Table::new();

        if let Some(toml::Value::Table(mut format)) = above.get("format").cloned() {
            format.remove("ignore");
            found.insert("format".into(), format.into());
        }

        if let Some(toml::Value::Table(mut format)) =
            above.get("doc").and_then(|doc| doc.get("format")).cloned()
        {
            format.remove("ignore");

            let mut doc = toml::Table::new();

            doc.insert("format".into(), format.into());
            found.insert("doc".into(), doc.into());
        }

        if let Some(toml::Value::Table(mut lint)) = above.get("lint").cloned() {
            lint.remove("exclude");
            lint.remove("overrides");
            found.insert("lint".into(), lint.into());
        }

        lay_under(&mut shared, found);
    }

    if shared.is_empty() {
        return Ok(config);
    }

    let file = dir.join(FILE_NAME);
    let mut own = toml::Table::try_from(&config).map_err(|e| fail(&file, e.to_string()))?;

    lay_under(&mut own, shared);
    toml::Value::Table(own)
        .try_into()
        .map_err(|e: toml::de::Error| fail(&file, e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Loaded, load};

    /// A directory tree in memory; folders are the parents of its files.
    struct Mem<'a>(Vec<(&'a str, &'a str)>);

    impl Files for Mem<'_> {
        fn is_file(&self, path: &Path) -> bool {
            self.0.iter().any(|(p, _)| Path::new(p) == path)
        }

        fn read(&self, path: &Path) -> std::io::Result<String> {
            self.0
                .iter()
                .find(|(p, _)| Path::new(p) == path)
                .map(|(_, text)| text.to_string())
                .ok_or_else(|| std::io::ErrorKind::NotFound.into())
        }

        fn dirs(&self, dir: &Path) -> Vec<PathBuf> {
            let mut out: Vec<PathBuf> = self
                .0
                .iter()
                .filter_map(|(p, _)| {
                    let rest = Path::new(p).strip_prefix(dir).ok()?;
                    let first = rest.components().next()?;

                    (rest.components().count() > 1).then(|| dir.join(first))
                })
                .collect();

            out.dedup();
            out
        }
    }

    const ROOT: &str = "[workspace]\nmembers = [\"modules/*\", \"apps/editor\"]\n\
        [workspace.lint]\nmax-nesting = 3\nmax-arguments = 5\n\
        [workspace.format]\nindent-width = 2\n\
        [workspace.package]\nversion = \"1.0.0\"\njacket-version = \">=0.40\"\n\
        [workspace.target.pico]\ntriple = \"thumb\"\n\
        [workspace.dependencies]\njson = { git = \"x/json\", tag = \"v1.2.0\" }\n";

    fn tree() -> Mem<'static> {
        Mem(vec![
            ("/w/jacket.toml", ROOT),
            (
                "/w/modules/Foo/jacket.toml",
                "[package]\nname = \"Foo\"\n[lint]\nmax-nesting = 6\n[dependencies]\njson = { workspace = true }\n",
            ),
            ("/w/modules/Bar/jacket.toml", "[package]\nname = \"Bar\"\n"),
            ("/w/modules/loose/readme.md", ""),
            (
                "/w/apps/editor/jacket.toml",
                "[package]\nversion = \"2.0.0\"\n",
            ),
            ("/w/other/jacket.toml", "[lint]\nmax-nesting = 1\n"),
        ])
    }

    fn loaded(fs: &Mem, dir: &str) -> Loaded {
        load(fs, Path::new(dir)).unwrap().unwrap()
    }

    #[test]
    fn a_member_overrides_key_by_key_and_inherits_the_rest() {
        let foo = loaded(&tree(), "/w/modules/Foo");

        assert_eq!(foo.config.lint.max_nesting, Some(6));
        assert_eq!(foo.config.lint.max_arguments, Some(5));
        assert_eq!(foo.config.format.indent_width, Some(2));
        assert_eq!(foo.config.package.version.as_deref(), Some("1.0.0"));
        assert_eq!(foo.config.package.jacket_version.as_deref(), Some(">=0.40"));
        assert_eq!(foo.config.package.name.as_deref(), Some("Foo"));
        assert_eq!(foo.config.target["pico"].triple.as_deref(), Some("thumb"));
        assert_eq!(foo.workspace_root.as_deref(), Some(Path::new("/w")));
        let editor = loaded(&tree(), "/w/apps/editor");

        assert_eq!(editor.config.package.version.as_deref(), Some("2.0.0"));
        assert_eq!(editor.config.lint.max_nesting, Some(3));
    }

    #[test]
    fn a_package_name_is_never_inherited() {
        let fs = Mem(vec![
            (
                "/w/jacket.toml",
                "[workspace]\nmembers = [\"a\"]\n[workspace.package]\nname = \"Shared\"\nmodule = \"x\"\n",
            ),
            ("/w/a/jacket.toml", ""),
        ]);

        let a = loaded(&fs, "/w/a");

        assert_eq!(a.config.package.name, None);
        assert_eq!(a.config.package.module, None);
    }

    #[test]
    fn the_root_takes_its_own_workspace_tables_too() {
        let root = loaded(&tree(), "/w");

        assert_eq!(root.config.lint.max_nesting, Some(3));
        assert_eq!(root.workspace_root.as_deref(), Some(Path::new("/w")));
        assert_eq!(root.config.workspace.members.len(), 2);
    }

    #[test]
    fn a_folder_the_members_do_not_name_is_not_a_member() {
        let other = loaded(&tree(), "/w/other");

        assert_eq!(other.config.lint.max_nesting, Some(1));
        assert_eq!(other.config.lint.max_arguments, None);
        assert_eq!(other.workspace_root, None);
    }

    #[test]
    fn members_expand_globs_and_are_found_by_package_name() {
        let found = members(&tree(), Path::new("/w")).unwrap();

        assert_eq!(found.len(), 3, "{found:?}");
        assert!(
            found
                .iter()
                .any(|m| m.name == "Foo" && m.dir == Path::new("/w/modules/Foo"))
        );
        assert!(found.iter().any(|m| m.name == "editor"));
        assert!(!found.iter().any(|m| m.dir.ends_with("loose")));
    }

    #[test]
    fn a_dependency_checked_out_beside_the_members_is_not_one() {
        let fs = Mem(vec![
            ("/w/jacket.toml", "[workspace]\nmembers = [\"modules/*\"]\n"),
            ("/w/modules/own/jacket.toml", ""),
            ("/w/modules/json/jacket.toml", ""),
            ("/w/modules/json/.git", "gitdir: ../../.git/modules/json"),
        ]);
        let found = members(&fs, Path::new("/w")).unwrap();

        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "own");
        assert!(
            root_of(&fs, Path::new("/w/modules/json"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn an_unreadable_file_above_does_not_stop_the_search() {
        struct Hidden<'a>(Mem<'a>, &'a str);

        impl Files for Hidden<'_> {
            fn is_file(&self, path: &Path) -> bool {
                path == Path::new(self.1) || self.0.is_file(path)
            }

            fn read(&self, path: &Path) -> std::io::Result<String> {
                if path == Path::new(self.1) {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }

                self.0.read(path)
            }
        }

        let fs = Hidden(Mem(vec![("/w/app/jacket.toml", "")]), "/w/jacket.toml");

        assert_eq!(root_of(&fs, Path::new("/w/app")).unwrap(), None);
        assert!(load(&fs, Path::new("/w/app")).unwrap().is_some());
    }

    #[test]
    fn a_named_member_without_a_file_is_an_error() {
        let fs = Mem(vec![(
            "/w/jacket.toml",
            "[workspace]\nmembers = [\"missing\"]\n",
        )]);
        let error = members(&fs, Path::new("/w")).unwrap_err();

        assert!(
            error.message.contains("`missing` has no jacket.toml"),
            "{error}"
        );
        let outside = Mem(vec![(
            "/w/jacket.toml",
            "[workspace]\nmembers = [\"../x\"]\n",
        )]);

        assert!(members(&outside, Path::new("/w")).is_err());
    }

    #[test]
    fn a_workspace_dependency_is_the_roots_pin_with_a_path_from_the_member() {
        let foo = loaded(&tree(), "/w/modules/Foo");
        let json = &foo.config.dependencies["json"];

        assert_eq!(json.git, "x/json");
        assert_eq!(json.tag.as_deref(), Some("v1.2.0"));
        assert_eq!(json.path.as_deref(), Some("../../modules/json"));
        assert!(json.workspace);
    }

    #[test]
    fn a_member_may_narrow_a_workspace_dependency_but_not_repin_it() {
        let with = |entry: &str| {
            let text = format!("[dependencies]\njson = {entry}\n");
            let fs = Mem(vec![
                ("/w/jacket.toml", ROOT),
                ("/w/modules/A/jacket.toml", &text),
                ("/w/apps/editor/jacket.toml", ""),
            ]);

            load(&fs, Path::new("/w/modules/A"))
        };

        assert!(with("{ workspace = true, version = \"^1.1\" }").is_ok());
        let narrowed = with("{ workspace = true, version = \"^1.1\" }")
            .unwrap()
            .unwrap();

        assert_eq!(
            narrowed.config.dependencies["json"].version.as_deref(),
            Some("^1.1")
        );
        let error = with("{ workspace = true, version = \"^2\" }").unwrap_err();

        assert!(error.message.contains("pins v1.2.0"), "{error}");
        let error = with("{ workspace = true, tag = \"v9\" }").unwrap_err();

        assert!(error.message.contains("sets `tag`"), "{error}");
        let error = with("{ git = \"y/json\", tag = \"v1\" }").unwrap_err();

        assert!(
            error
                .message
                .contains("pinned in `[workspace.dependencies]`"),
            "{error}"
        );
    }

    #[test]
    fn workspace_true_needs_a_workspace_and_a_pin() {
        let alone = Mem(vec![(
            "/p/jacket.toml",
            "[dependencies]\njson = { workspace = true }\n",
        )]);

        assert!(
            load(&alone, Path::new("/p"))
                .unwrap_err()
                .message
                .contains("not a member")
        );
        let unpinned = Mem(vec![
            ("/w/jacket.toml", "[workspace]\nmembers = [\"a\"]\n"),
            (
                "/w/a/jacket.toml",
                "[dependencies]\njson = { workspace = true }\n",
            ),
        ]);
        let error = load(&unpinned, Path::new("/w/a")).unwrap_err();

        assert!(error.message.contains("has no `json`"), "{error}");
    }

    #[test]
    fn every_member_is_importable_from_the_workspace_including_internal_ones() {
        let fs = Mem(vec![
            (
                "/w/jacket.toml",
                "[workspace]\nmembers = [\"modules/*\", \"examples/Support\"]\n",
            ),
            ("/w/modules/Foo/jacket.toml", ""),
            (
                "/w/examples/Support/jacket.toml",
                "[package]\npublish = false\n",
            ),
            ("/w/examples/app/jacket.toml", ""),
        ]);
        let member = loaded(&fs, "/w/examples/Support");
        let roots = crate::packages::dependency_roots(
            &fs,
            Path::new("/w/examples/Support"),
            &member.config,
        )
        .unwrap();

        assert_eq!(member.config.package.publish, Some(false));
        assert_eq!(
            roots.modules,
            [PathBuf::from("/w/examples"), PathBuf::from("/w/modules")]
        );
        let root = loaded(&fs, "/w");
        let from_root =
            crate::packages::dependency_roots(&fs, Path::new("/w"), &root.config).unwrap();

        assert_eq!(from_root.modules, roots.modules);
    }

    #[test]
    fn globs_match_within_one_part() {
        assert!(glob("*", "abc"));
        assert!(glob("a*c", "abbc"));
        assert!(glob("lib-*", "lib-x"));
        assert!(!glob("lib-*", "xlib-x"));
        assert!(!glob("a", "ab"));
    }

    fn roots(text: &str) -> Result<Vec<String>, ConfigError> {
        module_roots(&Mem(vec![("/w/jacket.toml", text)]), Path::new("/w"))
    }

    #[test]
    fn modules_is_always_a_root_and_the_configured_ones_follow() {
        assert_eq!(roots("").unwrap(), ["modules"]);
        assert_eq!(
            roots("[workspace]\nmodules = [\"./stdlib/\", \"modules\"]\n").unwrap(),
            ["modules", "stdlib"]
        );
    }

    #[test]
    fn a_root_that_leaves_the_repository_is_an_error_naming_the_file() {
        for bad in ["../x", "/abs", "a/../../b", "C:/x"] {
            let error = roots(&format!("[workspace]\nmodules = [\"{bad}\"]\n")).unwrap_err();

            assert!(error.path.ends_with("jacket.toml"), "{bad}");
            assert!(error.message.contains(bad), "{}", error.message);
        }
    }
}
