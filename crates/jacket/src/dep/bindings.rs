//! Dependencies on a library built from a recipe (`raylib = { bindings = "raylib" }`).
//!
//! They differ from git ones in three ways: there is no submodule, the entry's `resolved` and
//! `sha256` are the lock, and a program holds one version of a C library, so every package's
//! range must admit the same one. See `docs/tools/dependencies.md`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jacket_config::Dependency;
use jacket_config::bindings::Built as Record;
use jaic::progress::view::count;
use jaic::target::Target;

use super::adopt::fresh_seed;
use super::commands::{AddOptions, Gate, Pin, accept_newest, say, show};
use super::spec::{At, RepoUrl, Source, Spec};
use super::types::CommitId;
use super::version::{Range, Tagged, Version, parse_range};
use super::{Ctx, DepError, Project, Result, manifest, reach};
use crate::recipe::{self, Cache, Recipe, Tools};
use crate::target_triples;

/// The generator's program name, looked for beside jacket.
const GENERATOR: &str = "jaibindgen";

/// Whether `entry` is a library built from a recipe.
pub(super) fn is(entry: &Dependency) -> bool {
    entry.bindings.is_some()
}

/// The recipe of the entry `name`.
pub(super) fn recipe(name: &str) -> Result<Recipe> {
    Recipe::find(name).map_err(DepError::new)
}

/// Refuses an entry that cannot be used.
pub(super) fn check_entry(name: &str, entry: &Dependency) -> Result<()> {
    let fail = |why: String| Err(DepError::new(format!("{name}: {why}")));
    let library = entry.bindings.as_deref().unwrap_or_default();

    if library != name {
        return fail(format!(
            "an entry for a library is named after it: `{library} = {{ bindings = \"{library}\" }}`"
        ));
    }

    let git = [
        ("git", !entry.git.is_empty()),
        ("tag", entry.tag.is_some()),
        ("rev", entry.rev.is_some()),
        ("path", entry.path.is_some()),
        ("module", entry.module.is_some()),
        ("scheme", entry.scheme.is_some()),
        ("tag-prefix", entry.tag_prefix.is_some()),
    ];

    if let Some((key, _)) = git.iter().find(|(_, set)| *set) {
        return fail(format!("`{key}` does not apply to `bindings`"));
    }

    let recipe = recipe(name)?;

    if let Some(range) = &entry.version {
        range_of(&recipe, range).map_err(|e| DepError::new(format!("{name}: {e}")))?;
    }

    Ok(())
}

fn range_of(recipe: &Recipe, text: &str) -> std::result::Result<Range, String> {
    parse_range(recipe.scheme()?, text).map_err(|e| format!("version `{text}` is not a range: {e}"))
}

fn version_of(recipe: &Recipe, version: &str) -> Result<Version> {
    recipe
        .parse_version(version)
        .ok_or_else(|| DepError::new(format!("{}: `{version}` is not a version", recipe.name())))
}

/// Whether `version` is in every one of `ranges`.
fn admitted(recipe: &Recipe, version: &str, ranges: &[Range]) -> Result<bool> {
    let version = version_of(recipe, version)?;

    Ok(ranges.iter().all(|range| range.matches(&version)))
}

fn repository(recipe: &Recipe) -> Result<RepoUrl> {
    let repository = recipe.repository().ok_or_else(|| {
        DepError::new(format!(
            "the {} recipe names no repository, so only the version jacket ships can be used",
            recipe.name()
        ))
    })?;

    Ok(Source::parse(repository).map_err(DepError::new)?.url())
}

/// The upstream releases of `recipe`'s library and the commits it lists as versions, newest first.
fn upstream(ctx: &Ctx, recipe: &Recipe) -> Result<Vec<Tagged>> {
    let mut found: Vec<Tagged> = ctx
        .git
        .remote_tags(&repository(recipe)?)?
        .into_iter()
        .filter_map(|tag| {
            let version = recipe.version_of_tag(tag.name.as_str())?;

            Some(Tagged {
                version: recipe.parse_version(&version)?,
                tag: tag.name.to_string(),
                commit: tag.commit,
            })
        })
        .collect();

    found.extend(recipe.commits().filter_map(|(version, commit)| {
        Some(Tagged {
            version: recipe.parse_version(version)?,
            tag: version.to_string(),
            commit: CommitId::parse(commit).ok()?,
        })
    }));
    found.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(found)
}

/// The newest release every one of `ranges` admits that the release-age policy accepts, as
/// upstream spells its version.
fn newest(
    ctx: &mut Ctx,
    project: &Project,
    recipe: &Recipe,
    entry: &Dependency,
    ranges: &[Range],
    said: &str,
) -> Result<String> {
    let name = recipe.name();
    let url = repository(recipe)?;
    let all = upstream(ctx, recipe)?;
    let found: Vec<Tagged> = all
        .into_iter()
        .filter(|t| ranges.iter().all(|range| range.matches(&t.version)))
        .collect();

    if found.is_empty() {
        return Err(DepError::new(format!(
            "{name}: no release of {url} satisfies `{said}`"
        )));
    }

    let gate = Gate::new(project, name, entry, &url)?.with_flag();
    let pin = accept_newest(ctx, &gate, &found, entry, |t| Pin {
        commit: t.commit.clone().into(),
        tag: Some(t.tag.clone()),
        rev: None,
        version: None,
    })?;

    pin.tag
        .and_then(|tag| recipe.version_of_tag(&tag))
        .ok_or_else(|| DepError::new(format!("{name}: no release was chosen")))
}

fn cache() -> Result<Cache> {
    Cache::user().map_err(DepError::new)
}

/// The hash of the source of `version`: the recipe's for a tested version, else that of the
/// download made here, which every later fetch must match.
fn hash(ctx: &mut Ctx, recipe: &Recipe, version: &str) -> Result<String> {
    let resolved = recipe.resolve(
        version,
        recipe::system_of(recipe::host()).map_err(DepError::new)?,
    )?;

    if let Some(pinned) = &resolved.sha256 {
        return Ok(pinned.clone());
    }

    let fetched = cache()?.fetch(&resolved, None)?;
    let warning = ctx.view.warning(&format!(
        "{} {version} is not a version jacket has tested; its source hash is recorded from this download",
        recipe.name()
    ));
    let _ = writeln!(ctx.err, "{warning}");

    Ok(fetched.sha256)
}

/// `entry` resolved to `version`.
fn resolved_to(
    ctx: &mut Ctx,
    recipe: &Recipe,
    entry: &Dependency,
    version: &str,
) -> Result<Dependency> {
    Ok(Dependency {
        resolved: Some(version.to_string()),
        sha256: Some(hash(ctx, recipe, version)?),
        ..entry.clone()
    })
}

fn write(project: &mut Project, name: &str, entry: &Dependency) -> Result<()> {
    let text = manifest::set_dependency(&project.text, project.table, name, entry)
        .map_err(DepError::new)?;

    project.save(text)
}

/// What an entry shows as its version.
pub(super) fn shown(entry: &Dependency, recipe: &Recipe) -> String {
    match &entry.resolved {
        Some(version) => version.clone(),
        None => format!("{} (ships with jacket)", recipe.shipped_version()),
    }
}

/// The range `add` records for what was written after the `@`: an exact release is `=<version>`.
fn written(ctx: &Ctx, recipe: &Recipe, at: &str) -> Result<String> {
    let tags = upstream(ctx, recipe)?;
    let exact = tags.iter().find_map(|t| {
        let version = recipe.version_of_tag(&t.tag)?;

        (t.tag == at || version == at).then_some(version)
    });

    Ok(exact.map_or_else(|| at.to_string(), |version| format!("={version}")))
}

/// The library `spec` names: a bare name that has a recipe.
pub(super) fn named(spec: &Spec) -> Result<Option<String>> {
    let name = spec.git.to_string();

    if spec.module.is_some() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return Ok(None);
    }

    Ok(Recipe::all()
        .map_err(DepError::new)?
        .iter()
        .any(|recipe| recipe.name() == name)
        .then_some(name))
}

/// Lists the recipes whose name or description has `text`.
pub(super) fn search(ctx: &mut Ctx, text: Option<&str>) -> Result<()> {
    let view = ctx.view;
    let wanted = text.unwrap_or_default().to_lowercase();
    let found: Vec<Recipe> = Recipe::all()
        .map_err(DepError::new)?
        .into_iter()
        .filter(|r| {
            r.name().to_lowercase().contains(&wanted)
                || r.description().to_lowercase().contains(&wanted)
        })
        .collect();
    let mut lines = vec![view.header("search", &count(found.len(), "library", "libraries"))];

    for recipe in &found {
        let mut versions: Vec<&str> = recipe.tested().map(|(version, _)| version).collect();

        versions.sort_by_key(|version| recipe.parse_version(version));
        lines.push(format!(
            "{}  {}",
            view.bold(recipe.name()),
            view.dim(recipe.description())
        ));
        lines.push(view.info("import", &recipe.import()));
        lines.push(view.info(
            "tested",
            &format!(
                "{}  {}",
                versions.join(", "),
                view.dim(&format!("ships {}", recipe.shipped_version()))
            ),
        ));
    }

    show(ctx, &lines);
    Ok(())
}

pub(super) fn add(
    ctx: &mut Ctx,
    project: &mut Project,
    library: &str,
    spec: Spec,
    options: AddOptions,
) -> Result<()> {
    if options.name.is_some()
        || options.module.is_some()
        || options.scheme.is_some()
        || options.tag_prefix.is_some()
    {
        return Err(DepError::new(format!(
            "{library} is a library jacket builds, so --name, --module, --scheme and --tag-prefix do not apply"
        )));
    }

    let at = spec.at.as_ref();
    let min_release_age = options.min_release_age;

    if project.config.dependencies.contains_key(library) {
        return Err(DepError::new(format!(
            "`{library}` is already a dependency"
        )));
    }

    let recipe = recipe(library)?;
    let mut entry = Dependency {
        bindings: Some(library.to_string()),
        min_release_age,
        ..Dependency::default()
    };
    let before = project.text.clone();

    if let Some(at) = at {
        let range = written(ctx, &recipe, at.as_str())?;

        entry.version = Some(range.clone());

        // The seed is part of the policy, so it is chosen before any wait is worked out.
        if project.config.resolver.seed.is_none() {
            project.save(manifest::set_seed(&project.text, &fresh_seed()))?;
        }

        let parsed = range_of(&recipe, &range)?;
        let version = newest(ctx, project, &recipe, &entry, &[parsed], &range)?;

        entry = resolved_to(ctx, &recipe, &entry, &version)?;
    }

    write(project, library, &entry)?;

    if let Err(error) = solve(ctx, project, false) {
        project.save(before)?;
        return Err(error);
    }

    let view = ctx.view;
    let version = shown(&entry, &recipe);
    let version = match &entry.version {
        Some(range) => format!("{version}  {}", view.dim(range)),
        None => version,
    };

    show(
        ctx,
        &[
            view.header(library, "recipe"),
            view.info("version", &version),
            view.info("import", &recipe.import()),
            view.ok(&format!("added {library}")),
        ],
    );
    say(
        ctx,
        view.dim("  `jacket dep sync` fetches and builds it once the program imports it"),
    );
    Ok(())
}

pub(super) fn remove(ctx: &mut Ctx, project: &mut Project, name: &str) -> Result<()> {
    let before = project.text.clone();
    let (text, _) = manifest::remove_dependency(&project.text, project.table, name);

    project.save(text)?;

    // Another package may still ask for it, which brings it back as a shared entry.
    if let Err(error) = solve(ctx, project, false) {
        project.save(before)?;
        return Err(error);
    }

    let record = project.dir.join(jacket_config::bindings::DIR).join(name);

    if record.exists() {
        std::fs::remove_dir_all(&record)
            .map_err(|e| DepError::new(format!("{}: {e}", record.display())))?;
    }

    let view = ctx.view;

    show(
        ctx,
        &[
            view.header(name, "recipe"),
            view.ok(&format!("removed {name}")),
        ],
    );
    Ok(())
}

/// Moves the entry `name` to the newest release its range allows, or to `to`; the text of its
/// result row, and whether it moved.
pub(super) fn update(
    ctx: &mut Ctx,
    project: &mut Project,
    name: &str,
    to: Option<&At>,
    min_release_age: Option<&str>,
) -> Result<(String, bool)> {
    let recipe = recipe(name)?;
    let mut entry = project.config.dependencies[name].clone();

    if let Some(age) = min_release_age {
        entry.min_release_age = Some(age.to_string());
    }

    if let Some(at) = to {
        entry.version = Some(written(ctx, &recipe, at.as_str())?);
    }

    let view = ctx.view;
    let Some(range) = entry.version.clone() else {
        write(project, name, &entry)?;

        let text = format!(
            "{}  {}",
            recipe.shipped_version(),
            view.dim("ships with jacket")
        );

        return Ok((text, false));
    };
    let mut ranges = vec![range_of(&recipe, &range)?];
    let asked = needs(ctx, project)?.0.remove(name).unwrap_or_default();

    ranges.extend(asked.into_iter().filter_map(|n| n.range.map(|(_, r)| r)));
    let version = match newest(ctx, project, &recipe, &entry, &ranges, &range) {
        Ok(version) => version,
        // Newer releases exist but are not old enough yet: what is recorded stays.
        Err(error) if error.too_new() && entry.resolved.is_some() && to.is_none() => {
            ctx.held.extend(error.held.map(|held| *held));
            write(project, name, &entry)?;

            return Ok((view.dim("stays at its version"), false));
        }
        Err(error) => return Err(error),
    };

    if entry.resolved.as_deref() == Some(version.as_str()) {
        write(project, name, &entry)?;
        return Ok((view.dim("up to date"), false));
    }

    let was = entry.resolved.clone();
    let next = resolved_to(ctx, &recipe, &entry, &version)?;

    write(project, name, &next)?;

    let text = match was {
        Some(was) => format!("{was} -> {version}"),
        None => version,
    };

    Ok((text, true))
}

/// One package's range for a library.
struct Need {
    by: String,
    range: Option<(String, Range)>,
}

/// What the other packages ask of each library: the checked-out git dependencies and, in a
/// workspace, the root's own `[dependencies]` and its members'. Also whether some could not be
/// read.
fn needs(ctx: &Ctx, project: &Project) -> Result<(BTreeMap<String, Vec<Need>>, bool)> {
    let mut found: BTreeMap<String, Vec<Need>> = BTreeMap::new();
    let (mut manifests, unread) = super::dedupe::manifests(ctx, project)?;

    manifests.extend(members(project)?);

    for (by, dependencies) in manifests {
        for (name, entry) in dependencies {
            if !is(&entry) {
                continue;
            }

            check_entry(&name, &entry).map_err(|e| DepError::new(format!("{by}: {e}")))?;

            let recipe = recipe(&name)?;
            let range = entry
                .version
                .map(|text| Ok::<_, String>((text.clone(), range_of(&recipe, &text)?)))
                .transpose()?;

            found.entry(name).or_default().push(Need {
                by: by.clone(),
                range,
            });
        }
    }

    Ok((found, unread))
}

/// The libraries each package of a workspace asks for in its own file: an entry of its own, or
/// a `{ workspace = true }` one that narrows the range.
fn members(project: &Project) -> Result<super::dedupe::Required> {
    if project.table != "workspace.dependencies" {
        return Ok(Vec::new());
    }

    let mut folders = vec![("jacket.toml".to_string(), project.dir.clone())];
    let found = jacket_config::workspace::members(&jacket_config::Disk, &project.dir)
        .map_err(|e| DepError::new(e.to_string()))?;

    folders.extend(found.into_iter().map(|m| (m.name, m.dir)));
    let mut out = Vec::new();

    for (by, dir) in folders {
        let file = dir.join(jacket_config::FILE_NAME);
        let text = std::fs::read_to_string(&file)
            .map_err(|e| DepError::new(format!("{}: {e}", file.display())))?;
        let (config, _) = jacket_config::parse_noting(&text)
            .map_err(|e| DepError::new(format!("{}: {e}", file.display())))?;
        let libraries = config
            .dependencies
            .into_iter()
            .filter_map(|(name, mut entry)| {
                if entry.workspace {
                    let shared = project.config.dependencies.get(&name)?;

                    entry.version.as_ref()?;
                    entry.bindings.clone_from(&shared.bindings);
                    entry.workspace = false;
                }

                is(&entry).then_some((name, entry))
            })
            .collect();

        out.push((by, libraries));
    }

    Ok(out)
}

fn conflict(name: &str, needs: &[Need], own: Option<&str>) -> DepError {
    let mut lines: Vec<String> = needs
        .iter()
        .map(|need| match &need.range {
            Some((text, _)) => format!("{} needs {text}", need.by),
            None => format!("{} needs any version", need.by),
        })
        .collect();
    let mut names: Vec<&str> = needs.iter().map(|n| n.by.as_str()).collect();

    if let Some(own) = own {
        lines.push(format!("this project's entry asks for {own}"));
        names.push("this project");
    }

    DepError::new(format!(
        "{name}: no one version satisfies {}, and a program holds one version of a C library",
        names.join(" and ")
    ))
    .note(lines.join("\n"))
}

/// Gives every library one version that its entry and all the packages that ask for it admit.
/// The project's own entry records it; a library only packages ask for gets a `shared` entry.
/// With `fresh`, shared entries move to the newest; otherwise one that still serves stays.
pub(super) fn solve(ctx: &mut Ctx, project: &mut Project, fresh: bool) -> Result<()> {
    let (mut needs, unread) = needs(ctx, project)?;
    let own: Vec<String> = project
        .config
        .dependencies
        .iter()
        .filter(|(_, e)| is(e) && !e.shared)
        .map(|(name, _)| name.clone())
        .collect();

    for name in own {
        needs.entry(name).or_default();
    }

    for (name, needs) in &needs {
        let recipe = recipe(name)?;
        let mut ranges: Vec<Range> = needs
            .iter()
            .filter_map(|n| n.range.as_ref().map(|(_, r)| r.clone()))
            .collect();
        let existing = project.config.dependencies.get(name).cloned();

        if let Some(entry) = &existing
            && !is(entry)
        {
            return Err(DepError::new(format!(
                "`{name}` is a git dependency here, and {} asks for the library `{name}`",
                needs.first().map_or("a package", |n| &n.by)
            )));
        }

        let own = existing.as_ref().filter(|e| !e.shared);
        let said = own.and_then(|e| e.version.as_deref());

        // An entry with no version is the shipped one, which every package has to accept.
        if own.is_some() && said.is_none() {
            if !admitted(&recipe, recipe.shipped_version(), &ranges)? {
                return Err(conflict(name, needs, Some("the version jacket ships")));
            }

            continue;
        }

        if let Some(said) = said {
            ranges.push(range_of(&recipe, said)?);
        } else if ranges.is_empty() {
            continue;
        }

        let serves = match existing.as_ref().and_then(|e| e.resolved.as_deref()) {
            Some(version) => admitted(&recipe, version, &ranges)?,
            None => false,
        };

        // The project's own version moves with `update`, not here.
        if serves && (!fresh || own.is_some()) {
            continue;
        }

        let entry = existing.clone().unwrap_or_else(|| Dependency {
            bindings: Some(name.clone()),
            shared: true,
            ..Dependency::default()
        });
        let asked: Vec<&str> = said
            .into_iter()
            .chain(
                needs
                    .iter()
                    .filter_map(|n| n.range.as_ref().map(|(text, _)| text.as_str())),
            )
            .collect();
        let version =
            newest(ctx, project, &recipe, &entry, &ranges, &asked.join(", ")).map_err(|error| {
                if error.message.contains("no release") && !needs.is_empty() {
                    conflict(name, needs, said)
                } else {
                    error
                }
            })?;

        if entry.resolved.as_deref() == Some(version.as_str()) {
            continue;
        }

        let mut next = resolved_to(ctx, &recipe, &entry, &version)?;

        if entry.shared {
            next.version = Some(format!("={version}"));
        }

        write(project, name, &next)?;

        if entry.shared {
            let row = ctx.view.info("shared", &format!("{name} {version}"));

            ctx.rows.push(row);
        }
    }

    // A shared entry goes with the last package that asks; with one unread, who asks is unknown.
    if !unread {
        let stale: Vec<String> = project
            .config
            .dependencies
            .iter()
            .filter(|(name, e)| is(e) && e.shared && !needs.contains_key(*name))
            .map(|(name, _)| name.clone())
            .collect();

        for name in stale {
            let (text, _) = manifest::remove_dependency(&project.text, project.table, &name);

            project.save(text)?;
        }
    }

    Ok(())
}

/// The generator: what `JACKET_BINDGEN` names, else the one beside jacket.
fn generator() -> Result<PathBuf> {
    let variable = jacket_config::env::BINDGEN;
    let help = "a release holds it beside jacket; in a checkout build it with `python3 tools/bindings/build_generator.py --jaic target/debug/jaic --out target/debug`, or name one in JACKET_BINDGEN (docs/tools/recipes.md)";

    if let Some(set) = variable.non_empty() {
        let path = std::path::absolute(PathBuf::from(&set)).map_err(|e| e.to_string())?;

        return if path.is_file() {
            Ok(path)
        } else {
            Err(DepError::new(format!(
                "{} names {}, which is not a file",
                variable.name,
                path.display()
            ))
            .note(help))
        };
    }

    jacket_config::tools::locate(GENERATOR)
        .ok_or_else(|| DepError::new("the bindings generator is not installed").note(help))
}

/// The `.jai` files under `dir`, outside `modules`, build output and hidden folders.
fn sources(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();

        if path.is_dir() {
            if !name.starts_with('.') && name != "modules" && name != "target" {
                sources(&path, files);
            }
        } else if path.extension().is_some_and(|e| e == "jai") {
            files.push(path);
        }
    }
}

/// The files the programs of the project start from, with the folders their imports search: each
/// package's `entry` files and `tests`, else every file of it.
fn starts(project: &Project) -> Result<(Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>)> {
    let mut folders = vec![project.dir.clone()];

    for member in
        jacket_config::workspace::members(&jacket_config::Disk, &project.dir).unwrap_or_default()
    {
        folders.push(member.dir);
    }

    let mut files = Vec::new();
    let mut search = Vec::new();

    for folder in folders.clone() {
        let location = jacket_config::Location {
            dir: folder.clone(),
        };
        let loaded = jacket_config::load_at(&jacket_config::Disk, location)
            .map_err(|e| DepError::new(e.to_string()))?;
        let entries: Vec<PathBuf> = loaded
            .config
            .project
            .entry
            .0
            .iter()
            .map(|entry| folder.join(entry))
            .collect();

        if entries.is_empty() {
            sources(&folder, &mut files);
        } else {
            files.extend(entries);
            sources(&folder.join("tests"), &mut files);
        }

        search.extend(loaded.config.project.import_dirs(&folder));
        search.push(folder.join("modules"));
        search.extend(
            jacket_config::packages::dependency_roots(
                &jacket_config::Disk,
                &folder,
                &loaded.config,
            )
            .map_err(|e| DepError::new(e.to_string()))?
            .modules,
        );
    }

    Ok((files, search, folders))
}

/// The targets the `--target` word `name` stands for.
fn targets_of(name: &str, config: &jacket_config::Config) -> Result<Vec<Target>> {
    target_triples::of(name, &config.target)
        .iter()
        .map(|triple| {
            Target::parse(triple).map_err(|reason| {
                DepError::new(format!(
                    "`{name}` is not a target jacket builds libraries for"
                ))
                .note(reason)
            })
        })
        .collect()
}

/// The targets a sync with no `--target` builds for: this machine's, and each one a record of
/// `names` was built for.
fn recorded_targets(project: &Project, names: &[&str]) -> Result<Vec<Target>> {
    let mut targets = vec![recipe::host()];

    for name in names {
        let folder = project.dir.join(jacket_config::bindings::DIR).join(name);
        let Ok(platforms) = std::fs::read_dir(&folder) else {
            continue;
        };

        for platform in platforms.flatten() {
            let record = std::fs::read_to_string(platform.path().join("built"))
                .ok()
                .and_then(|text| Record::parse(&text));

            if let Some(record) = record {
                targets.push(Target::parse(&record.target).map_err(DepError::new)?);
            }
        }
    }

    Ok(targets)
}

/// Fetches and builds every library the programs import, for `asked` or for the recorded
/// targets, and records where each build is. The rows of the ones built.
pub(super) fn sync(
    ctx: &mut Ctx,
    project: &mut Project,
    asked: &[String],
    file: Option<&Path>,
) -> Result<Vec<(String, String)>> {
    let (mut files, mut search, folders) = match file {
        // A program of its own, in no project.
        Some(file) if !project.file.is_file() => (vec![file.to_path_buf()], Vec::new(), Vec::new()),
        Some(file) => {
            solve(ctx, project, false)?;
            (vec![file.to_path_buf()], starts(project)?.1, Vec::new())
        }
        None => {
            solve(ctx, project, false)?;
            starts(project)?
        }
    };

    search.extend(file.and_then(Path::parent).map(|dir| dir.join("modules")));
    let stdlib = reach::stdlib(&project.dir).map_err(DepError::new)?;

    // Every program loads these two, so what they import counts too.
    files.extend(
        ["Preload.jai", "Runtime_Support.jai"]
            .map(|file| stdlib.join(file))
            .into_iter()
            .filter(|file| file.is_file()),
    );
    search.push(stdlib.clone());
    let mut reached = reach::bindings(&files, &search);

    // What the build script adds cannot be told from its text: any file of the project could be it.
    if reached.unfollowed {
        for folder in &folders {
            sources(folder, &mut files);
        }

        reached = reach::bindings(&files, &search);
    }

    let imported = reached.bindings;

    if imported.is_empty() {
        return Ok(Vec::new());
    }

    let recipes = Recipe::all().map_err(DepError::new)?;
    let mut wanted = Vec::new();

    for module in imported {
        let import = format!("Extensions/Bindings/{module}");
        let found = recipes
            .iter()
            .find(|r| r.import() == import)
            .ok_or_else(|| DepError::new(format!("no recipe writes `{import}`")))?;

        wanted.push(found);
    }

    let mut targets = Vec::new();

    if asked.is_empty() {
        let names: Vec<&str> = wanted.iter().map(|r| r.name()).collect();

        targets = recorded_targets(project, &names)?;
    }

    for name in asked {
        targets.extend(targets_of(name, &project.config)?);
    }

    let mut seen = Vec::new();

    targets.retain(|target| {
        let platform = target.bindings_platform();
        let new = !seen.contains(&platform);

        seen.push(platform);

        new
    });

    let several = targets.len() > 1;
    let mut built = Vec::new();

    let all = targets.clone();

    for target in targets {
        for &recipe in &wanted {
            let how = sync_one(project, &stdlib, recipe, target)
                .map_err(|e| super::missing::with_the_rest(e, &all))?;
            let name = recipe.name();
            let row = match target.bindings_platform() {
                Some(platform) if several || !asked.is_empty() => format!("{name} ({platform})"),
                _ => name.to_string(),
            };

            built.push((row, how));
        }
    }

    Ok(built)
}

/// Makes `recipe`'s library ready for `target`; what its row says.
fn sync_one(project: &Project, stdlib: &Path, recipe: &Recipe, target: Target) -> Result<String> {
    let records = project.dir.join(jacket_config::bindings::DIR);
    let failed = |path: &Path| {
        let path = path.display().to_string();
        move |e: std::io::Error| DepError::new(format!("{path}: {e}"))
    };
    let name = recipe.name();
    let platform = target
        .bindings_platform()
        .ok_or_else(|| DepError::new(format!("jacket builds no libraries for {target}")))?;
    let system = recipe::system_of(target).map_err(DepError::new)?;
    let entry = project.config.dependencies.get(name);
    let version = entry
        .and_then(|e| e.resolved.clone())
        .unwrap_or_else(|| recipe.shipped_version().to_string());
    let resolved = recipe.resolve(&version, system)?;
    let file = Record::file(&project.dir, name, &platform);

    // The installation holds the version jacket ships: nothing to fetch or build.
    if entry.is_none_or(|e| e.resolved.is_none())
        && jaic::project::shipped_bindings_dir(stdlib, target)
            .is_some_and(|dir| recipe::holds(&dir, &resolved))
    {
        if file.is_file() {
            std::fs::remove_file(&file).map_err(failed(&file))?;
        }

        return Ok(format!("{version}  shipped"));
    }

    let recorded = entry
        .and_then(|e| e.sha256.clone())
        .or_else(|| resolved.sha256.clone());
    let tools = Tools::new(generator()?);
    let cache = cache()?;

    recipe.builds_for(system).map_err(DepError::new)?;
    let fetched = cache.fetch(&resolved, recorded.as_deref())?;
    let module = cache.build(recipe, &version, Some(&fetched.sha256), &tools, target)?;
    let record = Record {
        version: version.clone(),
        sha256: fetched.sha256,
        shipped: entry.is_none_or(|e| e.resolved.is_none()),
        target: target.to_string(),
        dir: module.dir,
    };

    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed(folder))?;
    }

    // The records name folders of this machine's cache.
    let ignore = records.join(".gitignore");

    std::fs::write(&ignore, "*\n").map_err(failed(&ignore))?;
    std::fs::write(&file, record.to_text()).map_err(failed(&file))?;

    let how = if module.reused {
        "ready"
    } else {
        "built"
    };

    Ok(format!("{version}  {how}"))
}

/// Builds the default version of the recipes `names`, or of all of them when there are none, into
/// `out`, as a release ships them.
pub(super) fn fill(ctx: &mut Ctx, names: &[String], out: &Path) -> Result<()> {
    let recipes = if names.is_empty() {
        Recipe::all().map_err(DepError::new)?
    } else {
        names
            .iter()
            .map(|name| recipe(name))
            .collect::<Result<_>>()?
    };
    let tools = Tools::new(generator()?);
    let filled = cache()?
        .fill(&recipes, out, &tools)
        .map_err(DepError::new)?;

    for (name, version) in filled {
        say(ctx, format!("{name} {version}"));
    }

    Ok(())
}

/// The newest upstream release the entry's range admits that is newer than what is recorded, for
/// `list`; `-` when there is none.
pub(super) fn newer(ctx: &Ctx, recipe: &Recipe, entry: &Dependency) -> String {
    let (Some(range), Some(resolved)) = (&entry.version, &entry.resolved) else {
        return "-".into();
    };
    let (Ok(range), Ok(current)) = (range_of(recipe, range), version_of(recipe, resolved)) else {
        return "-".into();
    };
    let Ok(tags) = upstream(ctx, recipe) else {
        return "unreachable".into();
    };

    tags.iter()
        .find(|t| range.matches(&t.version))
        .filter(|t| t.version > current)
        .and_then(|t| recipe.version_of_tag(&t.tag))
        .unwrap_or_else(|| "-".into())
}

/// What is wrong with the entry `name`, for `check`.
pub(super) fn problems(
    ctx: &Ctx,
    name: &str,
    entry: &Dependency,
    offline: bool,
) -> Result<Vec<String>> {
    let recipe = recipe(name)?;
    let mut found = Vec::new();
    let Some(range) = &entry.version else {
        return Ok(found);
    };
    let (Some(version), Some(sha256)) = (&entry.resolved, &entry.sha256) else {
        found.push(format!(
            "{name}: no version is recorded; run `jacket dep sync`"
        ));
        return Ok(found);
    };

    if !admitted(&recipe, version, &[range_of(&recipe, range)?])? {
        found.push(format!(
            "{name}: {version} is recorded, which `{range}` does not admit; run `jacket dep update {name}`"
        ));
    }

    if let Some(pinned) = recipe
        .resolve(
            version,
            recipe::system_of(recipe::host()).map_err(DepError::new)?,
        )?
        .sha256
        && pinned != *sha256
    {
        found.push(format!(
            "{name}: the recorded sha256 of {version} is not the recipe's"
        ));
    }

    if !offline
        && !upstream(ctx, &recipe)?
            .iter()
            .any(|t| recipe.version_of_tag(&t.tag).as_ref() == Some(version))
    {
        found.push(format!(
            "{name}: the remote no longer has the release {version}"
        ));
    }

    Ok(found)
}
