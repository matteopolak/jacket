//! `jacket doc`: the standard library's API documentation as a static website. See
//! `docs/tools/jacket-doc.md`.
//!
//! `jaic -doc_model` reads each library with the compiler's own parser and prints what its pages
//! say as JSON; this module turns that into HTML, a search index and the files the pages load
//! (style, script, the example programs, and optionally the browser compiler that runs them).
mod asset;
mod categories;
mod console;
mod console_svg;
mod example;
mod example_check;
mod markdown;
mod metadata;
mod model;
mod playground;
mod search;
mod semantic;
mod since;
mod site;
mod summary;
mod theme;
mod type_links;
mod view;
mod wasm;
mod world;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use jacket_config::schema::Doc;
use jacket_dep::highlight;
use jaic::fxhash::HashMap;
use model::{Kind, Module};
use site::Site;

use crate::cli::DocArgs;
use crate::{test::stdlib::stdlib_dir, tools};

/// Jai source as HTML coloured by token (no links, no type information), one string per line of
/// `code`. A token that spans lines (a block comment) is closed at each line's end and opened
/// again on the next, so each line stands alone.
///
/// ```ignore
/// let lines = highlight_lines("x := 1; // one\ny := 2;");
/// assert_eq!(lines.len(), 2);
/// ```
pub(crate) fn highlight_lines(code: &str) -> Vec<String> {
    let html = highlight::jai(code, &|_| None, None);
    let spans = highlight::line_spans(&html, 0..usize::MAX);
    let mut lines: Vec<String> = spans
        .split("\n</span>")
        .map(|line| {
            let line = line.strip_prefix("<span class=\"ln\">").unwrap_or(line);

            line.replace('\r', "")
        })
        .collect();

    if let Some(last) = lines.last_mut()
        && let Some(stripped) = last.strip_suffix("</span>")
    {
        *last = stripped.to_string();
    }

    // The empty line after a final line break is not a line of the file.
    if code.ends_with('\n') && lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    lines
}

/// Present in a folder `jacket doc` wrote, so the next run may replace it.
const MARKER: &str = ".jacket-doc";

pub(crate) fn run(args: &DocArgs, cwd: &Path) -> ExitCode {
    let result = match &args.out {
        Some(out) => build(args, &cwd.join(out), cwd),
        None => in_output_folder(args, cwd),
    };

    match result {
        Ok(code) => code,
        Err(message) => {
            crate::status::error(format_args!("{message}"));
            ExitCode::from(2)
        }
    }
}

/// [`build`] into `out/doc` of the output folder of the project at hand (the nearest
/// `jacket.toml`, else the current directory), claimed while the site is written.
fn in_output_folder(args: &DocArgs, cwd: &Path) -> Result<ExitCode, String> {
    let loaded = crate::project::load(cwd).map_err(|error| error.to_string())?;
    let project_dir = loaded.as_ref().map_or(cwd, |l| l.dir());
    let config = loaded.as_ref().map(|l| &l.config);

    if args.check {
        let folder = crate::output::folder(project_dir, config, cwd);

        return build(args, &folder.join("out").join("doc"), cwd);
    }

    let session = crate::output::Session::open(project_dir, config, cwd)?;
    let out = session.hold(jacket_output::Kind::Out, "out/doc")?;

    build(args, &out, cwd)
}

/// The libraries below `dir`: folders with a `module.jai`, without the library's own internals.
fn discover(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && !matches!(n.as_str(), "internal" | "tests"))
        .collect();

    names.sort();

    for name in names {
        let id = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };

        if dir.join(&name).join("module.jai").is_file() {
            out.push(id.clone());
        }

        discover(&dir.join(&name), &id, out);
    }
}

/// The import folders the compiler would use for the library at `root`: `root` itself, so its
/// modules find each other, then the project's own (`[project] import_path`, through the same
/// [`crate::compile::project_flags`] that `build` and `test` take theirs from). Nothing for the
/// standard library.
fn import_dir(
    stdlib: &Path,
    root: &Path,
    project: &[std::ffi::OsString],
) -> Vec<std::ffi::OsString> {
    if root == stdlib {
        return Vec::new();
    }

    let mut flags = vec!["-import_dir".into(), root.as_os_str().to_owned()];

    flags.extend(project.iter().cloned());
    flags
}

/// The folders of the `-import_dir` flags of [`import_dir`].
fn import_folders(flags: &[std::ffi::OsString]) -> Vec<PathBuf> {
    flags
        .windows(2)
        .filter(|pair| pair[0] == "-import_dir")
        .map(|pair| PathBuf::from(&pair[1]))
        .collect()
}

/// `jaic -doc_model` for each of `ids` (module folders below `root`), a few at a time.
fn read_models(
    jaic: &Path,
    stdlib: &Path,
    root: &Path,
    imports: &[std::ffi::OsString],
    ids: &[String],
) -> Result<Vec<Module>, String> {
    let mut modules = crate::parallel::try_map(ids, crate::parallel::threads(), |i, id| {
        let output = Command::new(jaic)
            .env(jacket_config::env::STDLIB.name, stdlib)
            .args(imports)
            .arg("-doc_model")
            .arg(root.join(id))
            .output()
            .map_err(|e| format!("could not start `{}`: {e}", jaic.display()))?;

        if !output.status.success() {
            return Err(format!(
                "`jaic -doc_model` failed for {id}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }

        let mut module = model::parse(id, &String::from_utf8_lossy(&output.stdout), root, stdlib)?;

        module.wasm = wasm::builds_for_wasm(jaic, stdlib, imports, &module, i)?;
        Ok(module)
    })?;

    modules.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(modules)
}

/// A warning for each indented code block in a doc comment of `modules`, with where to find it.
fn indented_code_warnings(modules: &[Module]) -> Vec<String> {
    let mut out = Vec::new();
    let mut note = |what: String, file: &str, line: usize, docs: &str| {
        for first in markdown::indented_blocks(docs) {
            out.push(format!(
                "{what}: indented code block in the doc comment at {file}:{line} (starts `{first}`); fence it with ```jai, or ```text for output"
            ));
        }
    };

    for module in modules {
        note(
            module.id.clone(),
            &module.file,
            module.docs_line.max(1),
            &module.docs,
        );

        for item in &module.items {
            let what = format!("{}.{}", module.id, item.name);

            note(what.clone(), &item.file, item.line, &item.docs);

            for o in &item.overloads {
                note(what.clone(), &o.file, o.docs_line.max(o.line), &o.docs);
            }

            for member in &item.members {
                note(
                    format!("{what}.{}", member.name),
                    &item.file,
                    item.line,
                    &member.doc,
                );
            }
        }
    }

    out
}

/// A warning for each public top-level `#insert` of `modules` that `jaic -doc_model` could not
/// expand: what it declares is missing from the pages, and the reason says why.
fn unexpanded_warnings(modules: &[Module]) -> Vec<String> {
    modules
        .iter()
        .flat_map(|m| {
            m.unexpanded.iter().map(move |(at, reason)| {
                format!(
                    "{}: what the #insert at {at} declares is not documented, because it could not be expanded: {reason}",
                    m.id
                )
            })
        })
        .collect()
}

/// Prints [`undocumented_generated`] as errors; whether there were any.
fn report_undocumented_generated(modules: &[Module]) -> bool {
    let problems = undocumented_generated(modules);

    for problem in &problems {
        crate::status::error(format_args!("{problem}"));
    }

    !problems.is_empty()
}

/// An error for each generated item of `modules` without docs. The docs have to be in the text
/// the generator emits, so each says which `#insert` made the item.
fn undocumented_generated(modules: &[Module]) -> Vec<String> {
    let mut out = Vec::new();

    for m in modules {
        for item in m.items.iter().filter(|i| i.generated) {
            let documented = !item.docs.trim().is_empty()
                || (!item.overloads.is_empty()
                    && item.overloads.iter().all(|o| !o.docs.trim().is_empty()));

            if !documented {
                let (file, line) = model::source_place(&item.file, item.line);

                out.push(format!(
                    "{}.{} has no docs: it is generated by the #insert at {file}:{line}, so put a doc comment above it in the text the generator emits",
                    m.id, item.name
                ));
            }
        }
    }

    out
}

/// Where `dir` is in its git checkout, with a trailing slash (`stdlib/`), the checkout's commit,
/// and the files below `dir` that differ from it. `Ok(None)` when `dir` is not in a checkout;
/// an error when `git` cannot run or fails inside one.
struct GitState {
    prefix: String,
    commit: String,
    dirty: std::collections::BTreeSet<String>,
}

fn git_state(dir: &Path) -> Result<Option<GitState>, String> {
    git_state_with("git", dir)
}

fn git_state_with(program: &str, dir: &Path) -> Result<Option<GitState>, String> {
    let run = |args: &[&str]| -> Result<std::process::Output, String> {
        Command::new(program)
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .map_err(|e| format!("cannot run `{program}`: {e}"))
    };
    let ask = |args: &[&str]| -> Result<String, String> {
        let out = run(args)?;

        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(format!(
                "`git {}` failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    };
    let first = run(&["rev-parse", "--show-prefix"])?;

    if !first.status.success() {
        return Ok(None);
    }

    let prefix = String::from_utf8_lossy(&first.stdout).trim().to_owned();
    let commit = ask(&["rev-parse", "HEAD"])?.trim().to_owned();
    let status = ask(&[
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
        "--",
        ".",
    ])?;
    let mut dirty = std::collections::BTreeSet::new();
    let mut entries = status.split('\0').filter(|e| e.len() > 3);

    while let Some(entry) = entries.next() {
        // Paths are relative to the checkout's top, whatever folder it ran in.
        let path = &entry[3..];

        dirty.insert(
            path.strip_prefix(prefix.as_str())
                .unwrap_or(path)
                .to_owned(),
        );

        // A rename lists the old name next.
        if entry.starts_with('R') || entry.as_bytes().get(1) == Some(&b'R') {
            entries.next();
        }
    }

    Ok(Some(GitState {
        prefix,
        commit,
        dirty,
    }))
}

/// `git_state` for something that needs it: when `dir` is not in a checkout or the call fails,
/// says on stderr what `lost` without it and goes on.
fn git_state_or_warn(dir: &Path, lost: &str) -> Option<GitState> {
    match git_state(dir) {
        Ok(Some(state)) => Some(state),
        Ok(None) => {
            crate::status::warning(format_args!(
                "{} is not in a git checkout; {lost}",
                dir.display()
            ));
            None
        }
        Err(e) => {
            crate::status::warning(format_args!("{e}; {lost}"));
            None
        }
    }
}

/// The config folder's path in its checkout, which the guides' links resolve from; empty when
/// there are no guides or no checkout (said on stderr).
fn guide_prefix(doc: &Doc, config_dir: &Path) -> String {
    if doc.home.is_none()
        && doc.page.is_empty()
        && doc.section.is_empty()
        && doc.book.is_none()
        && doc.spec.is_none()
    {
        return String::new();
    }

    git_state_or_warn(
        config_dir,
        "links between guides that leave its folder may not resolve",
    )
    .map_or_default(|g| g.prefix)
}

/// Gives `site` what its source links need from the checkout of `root`: the path in it and,
/// unless `--source-ref` names one, the commit and the files that differ from it. Only a site
/// with a repository has source links.
fn link_sources(site: &mut Site, root: &Path, use_commit: bool) {
    if site.repo.is_empty() {
        return;
    }

    let Some(state) = git_state_or_warn(root, "source links will use `--source-ref` or be omitted")
    else {
        return;
    };

    site.source_prefix = state.prefix;

    // A given ref wins; else the checkout's commit, for the files it matches.
    if use_commit {
        site.commit = Some(state.commit);
        site.dirty = state.dirty;
    }
}

fn base_path(text: &str) -> Result<String, String> {
    if !text.starts_with('/') || !text.ends_with('/') {
        return Err(format!(
            "--base-url must start and end with a slash, as in /docs/jacket/ (got `{text}`)"
        ));
    }

    Ok(text.to_owned())
}

/// What a run documents: the folder its modules' ids are relative to, and their ids.
struct Library {
    /// The folder holding the modules.
    root: PathBuf,
    ids: Vec<String>,
}

/// The library at `path`: a module (its folder has a `module.jai`), with the modules below it,
/// or a folder of modules.
fn library(path: &Path) -> Result<Library, String> {
    let mut ids = Vec::new();
    let root = if path.join("module.jai").is_file() {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("{} has no folder name", path.display()))?
            .to_owned();

        ids.push(name.clone());
        discover(path, &name, &mut ids);
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("{} has no parent folder", path.display()))?
    } else {
        discover(path, "", &mut ids);
        path.to_path_buf()
    };

    if ids.is_empty() {
        return Err(format!(
            "no modules in {}: a module is a folder with a module.jai",
            path.display()
        ));
    }

    Ok(Library {
        root,
        ids,
    })
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    jaic::canonicalize(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// The folder to document and the `[doc]` settings for it, with the folder of their
/// `jacket.toml`, and the compiler flags the project adds (its import folders) followed by the
/// `flags` the user passed after `--`. Without a path, the `[doc]` of the nearest `jacket.toml`
/// names the library, else it is the bundled standard library. With one, the nearest `jacket.toml` above it
/// applies only when its `[doc]` is for that folder.
fn target(
    path: Option<&Path>,
    stdlib: &Path,
    cwd: &Path,
    flags: &[String],
) -> Result<(PathBuf, Doc, PathBuf, Vec<std::ffi::OsString>), String> {
    let mut flags = flags.to_vec();

    crate::compile::absolute_flag_paths(&mut flags, cwd);
    let user: Vec<std::ffi::OsString> = flags.into_iter().map(Into::into).collect();
    let start = match path {
        Some(path) => canonical(&cwd.join(path))?,
        None => cwd.to_path_buf(),
    };
    let from = if start.is_dir() {
        start.clone()
    } else {
        start
            .parent()
            .map_or_else(|| start.clone(), Path::to_path_buf)
    };
    let loaded = jacket_config::load(&jacket_config::Disk, &from).map_err(|e| e.to_string())?;

    for note in loaded.iter().flat_map(|l| &l.notes) {
        eprintln!("{note}");
    }

    let debug = crate::profile::resolve(
        loaded.as_ref().map(|l| &l.config),
        jacket_config::profile::DEFAULT,
    )?;
    let mut project = crate::compile::project_flags(&user, loaded.as_ref(), &debug)?;

    project.extend(user);
    let found = loaded.filter(|l| !l.config.doc.is_empty()).map(|l| {
        let dir = l.dir().to_path_buf();
        let lib = dir.join(l.config.doc.path.as_deref().unwrap_or("."));

        (lib, l.config.doc, dir)
    });

    match (path, found) {
        (None, Some((lib, doc, dir))) => Ok((canonical(&lib)?, doc, dir, project)),
        (None, None) => Ok((
            stdlib.to_path_buf(),
            Doc::default(),
            stdlib.to_path_buf(),
            project,
        )),
        (Some(_), Some((lib, doc, dir)))
            if jaic::canonicalize(&lib).ok().as_ref() == Some(&start) =>
        {
            Ok((start, doc, dir, project))
        }
        (Some(_), _) => Ok((start.clone(), Doc::default(), start, project)),
    }
}

/// An image's file name below `assets/` (`<what>.svg` or `<what>.png`) and its bytes.
fn read_image(what: &str, file: &Path) -> Result<(String, Vec<u8>), String> {
    let ext = file
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let ext = match ext.as_deref() {
        Some(ext @ ("svg" | "png")) => ext.to_owned(),
        _ => return Err(format!("{what} {} is not an .svg or .png", file.display())),
    };
    let bytes = std::fs::read(file)
        .map_err(|e| format!("cannot read the {what} {}: {e}", file.display()))?;

    Ok((format!("{what}.{ext}"), bytes))
}

/// Partial module builds omit external pages, so only a full site can validate its links.
/// Prints intra-doc links that lead nowhere and doc-comment links that name nothing, and returns
/// them all. The second kind are errors unless `lenient`.
fn report_broken_links(site: &Site, lenient: bool) -> Vec<String> {
    let mut broken = site.broken_links();

    for link in &broken {
        crate::status::warning(format_args!("intra-doc link to `{link}` leads nowhere"));
    }

    for module in &site.modules {
        for link in &module.unresolved {
            let text = format!("{link} names nothing");

            if lenient {
                crate::status::warning(text);
            } else {
                crate::status::error(text);
            }

            broken.push(link.clone());
        }
    }

    broken
}

fn link_status(args: &DocArgs, broken: &[String], unlinked: &[String], filtered: bool) -> ExitCode {
    if !unlinked.is_empty() && !filtered {
        crate::status::error(format_args!("{} unlinked type name(s)", unlinked.len()));
        return ExitCode::from(1);
    }

    if !broken.is_empty() && !args.allow_broken_links && !filtered {
        crate::status::error(format_args!(
            "{} broken intra-doc link(s); fix the doc comment or pass --allow-broken-links",
            broken.len()
        ));
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}

/// What runs the examples: the browser compiler under Node with `--runtime`, else jaic's
/// interpreter. A missing `node`, or import folders the bundle cannot be given, is an error, not
/// a quiet switch to the other one.
fn engine<'a>(
    runtime: Option<&'a Path>,
    root: &'a Path,
    stdlib: &'a Path,
    jaic: &'a Path,
    project: &[std::ffi::OsString],
    has_node: bool,
) -> Result<example_check::Engine<'a>, String> {
    let Some(runtime) = runtime else {
        return Ok(example_check::Engine::Interpreter {
            jaic,
            stdlib,
            import_dir: import_dir(stdlib, root, project),
        });
    };

    if !has_node {
        return Err(example_check::node_missing());
    }

    if root != stdlib && !project.is_empty() {
        return Err("--runtime supplies only the library's own modules to the browser compiler, so it cannot run examples that import other folders: drop --runtime to test them in jaic's interpreter, or pass --no-test-examples".into());
    }

    Ok(example_check::Engine::Browser {
        node: PathBuf::from("node"),
        runtime,
        modules: (root != stdlib).then_some(root),
    })
}

/// The engine `--runtime` picks, with `node` looked for on `PATH`.
fn site_engine<'a>(
    args: &'a DocArgs,
    (jaic, stdlib): (&'a Path, &'a Path),
    root: &'a Path,
    project: &[std::ffi::OsString],
) -> Result<example_check::Engine<'a>, String> {
    let has_node = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());

    engine(
        args.runtime.as_deref(),
        root,
        stdlib,
        jaic,
        project,
        has_node,
    )
}

/// Runs the pages' editor blocks the way the browser would and returns what each printed, by
/// program text; `None` when one did not do what it meant to (reported on stderr). Nothing runs
/// with `--check` or `--no-test-examples`, and the blocks then wait for the reader's Run.
fn run_page_blocks(
    args: &DocArgs,
    guides: &view::guide::Guides,
    tools: (&Path, &Path),
    root: &Path,
    project: &[std::ffi::OsString],
) -> Result<Option<HashMap<String, example_check::Ran>>, String> {
    let mut programs = Vec::new();
    let mut ok = true;

    for program in guides.programs() {
        match program {
            Ok(program) => programs.push(program),
            Err(problem) => {
                crate::status::error(format_args!("{problem}"));
                ok = false;
            }
        }
    }

    if !ok {
        return Ok(None);
    }

    if args.check || args.no_test_examples || programs.is_empty() {
        return Ok(Some(HashMap::default()));
    }

    let engine = site_engine(args, tools, root, project)?;
    let ran = example_check::capture(&engine, &programs)?;
    let failed = example_check::failures(&programs, &ran);

    if !failed.is_empty() {
        eprint!("{}", example_check::report(&failed));
        crate::status::error(format_args!(
            "{} of {} editor blocks failed; mark one meant to fail `compile_fail` or `should_fail`, and one the browser cannot run `skip_on(wasm)`",
            failed.len(),
            programs.len()
        ));

        return Ok(None);
    }

    Ok(Some(
        programs
            .into_iter()
            .zip(ran)
            .map(|(p, r)| (p.text, r))
            .collect(),
    ))
}

/// Runs every example with a Run button the way the browser would; false when one fails.
fn test_examples(
    args: &DocArgs,
    site: &site::Site,
    jaic: &Path,
    stdlib: &Path,
    root: &Path,
    project: &[std::ffi::OsString],
) -> Result<bool, String> {
    let programs = site.runnable();
    let engine = site_engine(args, (jaic, stdlib), root, project)?;
    let failed = example_check::run(&engine, &programs)?;

    if !failed.is_empty() {
        eprint!("{}", example_check::report(&failed));
        crate::status::error(format_args!(
            "{} of {} examples failed; mark one that cannot run in the browser (`skip_on(wasm)`, `no_run`, `ignore`), or pass --no-test-examples",
            failed.len(),
            programs.len()
        ));

        return Ok(false);
    }

    Ok(true)
}

/// Builds the site into `out`.
/// An image file to write: its name and bytes.
type Image = (String, Vec<u8>);

/// The site's name, breadcrumb, description, repository link, logo and icon, from the flags first
/// and then `[doc]`. Returns the logo and icon files to write.
fn name_site(
    site: &mut Site,
    args: &DocArgs,
    doc: &Doc,
    (lib, config_dir, cwd): (&Path, &Path, &Path),
    pick: &dyn Fn(&Option<String>, &Option<String>) -> String,
) -> Result<(Option<Image>, Option<Image>), String> {
    let folder = lib.file_name().map(|n| n.to_string_lossy().into_owned());
    let folder = folder.unwrap_or_default();

    site.name = (args.name.clone().or_else(|| doc.name.clone())).unwrap_or(folder.clone());
    site.breadcrumb = doc.breadcrumb.clone().unwrap_or(folder);
    site.description = doc
        .description
        .clone()
        .unwrap_or_else(|| format!("API documentation for {}.", site.name));
    site.repo = pick(&args.repo, &doc.repo);
    let image = |what, arg: &Option<PathBuf>, key: &Option<String>| match (arg, key) {
        (Some(file), _) => read_image(what, &cwd.join(file)).map(Some),
        (None, Some(file)) => read_image(what, &config_dir.join(file)).map(Some),
        (None, None) => Ok(None),
    };
    let logo = image("logo", &args.logo, &doc.logo)?;
    let icon = image("icon", &args.icon, &doc.icon)?;

    site.logo = logo.as_ref().map(|(name, _)| name.clone());
    site.icon = icon
        .as_ref()
        .or(logo.as_ref())
        .map(|(name, _)| name.clone());

    if !doc.page.is_empty() {
        site.pages_title = doc.pages_title.clone().unwrap_or_else(|| "Guides".into());
    }

    Ok((logo, icon))
}

fn build(args: &DocArgs, out: &Path, cwd: &Path) -> Result<ExitCode, String> {
    let total_start = std::time::Instant::now();
    let mut accounted = std::time::Duration::ZERO;
    let run = summary::begin(args.check);
    let result = (|| {
        let base = base_path(&args.base_url)?;

        example_check::require_node(args)?;
        let jaic = tools::locate(tools::JAIC, "jacket doc")?;
        let stdlib = stdlib_dir(&jaic, cwd, cwd)?;
        let (lib, doc, config_dir, project) =
            target(args.path.as_deref(), &stdlib, cwd, &args.jaic_args)?;
        let Library {
            root,
            mut ids,
        } = library(&lib)?;
        // Module folders as the patterns of `jacket.toml` see them.
        let folders: Vec<String> = ids
            .iter()
            .map(|id| {
                let folder = root.join(id);
                jacket_config::slashed(folder.strip_prefix(&config_dir).unwrap_or(&folder))
            })
            .collect();
        let layout =
            categories::layout(&doc.category, &doc.group, &ids, &folders).map_err(|e| {
                format!(
                    "[doc] in {}:\n  {e}",
                    config_dir.join("jacket.toml").display()
                )
            })?;
        let place: BTreeMap<String, (Option<usize>, String)> =
            ids.iter().cloned().zip(layout.of).collect();
        let filtered = !args.modules.is_empty();

        if filtered {
            if let Some(unknown) = args.modules.iter().find(|m| !ids.contains(m)) {
                return Err(format!("no module `{unknown}` in {}", root.display()));
            }

            ids.retain(|id| args.modules.contains(id));
        }

        let models_start = std::time::Instant::now();
        let imports = import_dir(&stdlib, &root, &project);
        let mut modules = read_models(&jaic, &stdlib, &root, &imports, &ids)?;

        accounted += timing(args, "models", models_start);

        for module in &mut modules {
            if let Some((category, group)) = place.get(&module.id) {
                module.category = *category;
                module.group.clone_from(group);
            }
        }

        let (has_playground, runtime) = asset::for_site(args)?;
        let library = has_playground && root != stdlib;
        let bundle = playground::site_bundle(runtime.as_deref(), library.then_some(&root))?;
        let version = args.version.clone().unwrap_or_default();

        if let Some(since) = &doc.since
            && !version.is_empty()
        {
            let file = config_dir.join(since);
            let text = std::fs::read_to_string(&file)
                .map_err(|e| format!("cannot read {}: {e}", file.display()))?;

            since::assign(&text, &mut modules, &version);
        }

        let pick = |flag: &Option<String>, setting: &Option<String>| {
            flag.clone()
                .or_else(|| setting.clone())
                .unwrap_or_default()
                .trim_end_matches('/')
                .to_owned()
        };
        let mut site = Site::new(
            modules,
            layout.groups,
            base,
            version.clone(),
            args.source_ref.clone().unwrap_or_default(),
            pick(&args.playground_url, &doc.playground),
            has_playground,
        );

        site.categories = layout.categories;
        let (logo, icon) = name_site(&mut site, args, &doc, (&lib, &config_dir, cwd), &pick)?;

        if !check_consoles(
            args,
            &doc,
            (&config_dir, cwd),
            (&jaic, &stdlib),
            &mut accounted,
        )? {
            return Ok(ExitCode::from(1));
        }

        let prefix = guide_prefix(&doc, &config_dir);
        let extra = view::guide::collect(&site, &config_dir, &prefix, &doc)?;

        site.pages_href = extra.first_href(&site);
        site.extra_nav.clone_from(&extra.nav);
        site.book_links = extra.header_links();
        let started = std::time::Instant::now();
        let Some(ran) = run_page_blocks(args, &extra, (&jaic, &stdlib), &root, &project)? else {
            return Ok(ExitCode::from(1));
        };

        accounted += timing(args, "editor blocks", started);

        // `--check` writes no pages, so nothing is coloured.
        if !args.check {
            let started = std::time::Instant::now();
            let mut programs = example::checked_programs(&site.modules);

            programs.extend(extra.checked_programs(&ran));
            let checker = semantic::Checker {
                stdlib: stdlib.clone(),
                import_dirs: import_folders(&imports),
            };
            let roles = checker.roles(&programs);

            site.checked = programs.into_iter().zip(roles).collect();
            accounted += timing(args, "names", started);
        }

        link_sources(&mut site, &root, args.source_ref.is_none());

        let overrides = args
            .theme
            .as_ref()
            .map(|p| cwd.join(p))
            .or_else(|| doc.theme.as_ref().map(|p| config_dir.join(p)));
        let theme = theme::Theme::new(overrides.as_deref())?;
        let input_dir = theme::Input::new(args.emit_input.as_deref())?;
        let view_start = std::time::Instant::now();
        let mut shared = view::site(&site);
        let mut input = Vec::new();
        let mut guides = extra.pages(&site, &shared.nav, &ran);

        guides.push(playground::page(&site, &shared.nav));
        use_home(&mut guides, &mut shared.index);
        let metadata::Publication {
            metadata,
            mut urls,
            image_file,
        } = metadata::prepare(args, &doc, &config_dir, cwd, &site, &mut shared)?;
        let mut items = 0;

        for mi in 0..site.modules.len() {
            let mut module = view::module(&site, mi);

            metadata.apply_module(&mut module, site.modules[mi].items.len(), &mut urls);
            items += module.items.len();
            let file = format!("modules/{mi}.json");

            input.push((file.clone(), json_bytes(&module)?));
            shared.module_files.push(file);
        }

        for (n, guide) in guides.iter_mut().enumerate() {
            metadata.apply(guide);
            urls.push(metadata.url(&guide.path, false));
            let file = format!("guides/{n}.json");

            input.push((file.clone(), json_bytes(guide)?));
            shared.guide_files.push(file);
        }

        let view_elapsed = view_start.elapsed();
        let examples = site.examples();
        let mut files = auxiliary_files(
            &site,
            logo.into_iter().chain(icon),
            &version,
            &examples,
            library,
        );

        files.extend(metadata.files(&urls, image_file));
        let published = published_files(&config_dir, &doc.files, &files)?;

        shared.written_files = files.iter().map(|(path, _)| path.clone()).collect();
        shared
            .written_files
            .extend(bundle.iter().map(|(path, _)| format!("runtime/{path}")));
        shared.written_files.push(MARKER.into());
        shared.assets = theme.assets();
        shared.resolve_links = !filtered;
        input.push(("site.json".into(), json_bytes(&shared)?));
        let input_start = std::time::Instant::now();

        write_site(&input_dir.path, &input, &[])?;
        // Serialization and input I/O are part of the view phase's end-to-end cost.
        let view_elapsed = view_elapsed + input_start.elapsed();

        accounted += view_elapsed;

        if args.timings {
            eprintln!(
                "jacket doc timings: view: {:.3}s",
                view_elapsed.as_secs_f64()
            );
        }

        drop(input);

        let problems = site.path_clashes();

        for problem in &problems {
            crate::status::error(format_args!("{problem}"));
        }

        if !problems.is_empty() {
            return Ok(ExitCode::from(1));
        }

        let unlinked = site.unlinked_types();

        for name in &unlinked {
            crate::status::warning(format_args!("unlinked type in {name}"));
        }

        let broken = report_broken_links(&site, args.allow_broken_links || filtered);
        let unfenced = indented_code_warnings(&site.modules);

        for warning in unfenced.iter().chain(&unexpanded_warnings(&site.modules)) {
            crate::status::warning(format_args!("{warning}"));
        }

        if report_undocumented_generated(&site.modules) {
            return Ok(ExitCode::from(1));
        }

        let procedures = site
            .modules
            .iter()
            .flat_map(|m| &m.items)
            .filter(|i| i.kind == Kind::Procedure && !i.binding)
            .count();

        if !args.check && !args.no_test_examples {
            let started = std::time::Instant::now();

            if !test_examples(args, &site, &jaic, &stdlib, &root, &project)? {
                return Ok(ExitCode::from(1));
            }

            accounted += timing(args, "examples", started);
        }

        let compile_start = std::time::Instant::now();
        let prepared = theme.prepare(&jaic, &stdlib, args.timings)?;

        accounted += compile_start.elapsed();
        let render_start = std::time::Instant::now();

        if !args.check {
            write_site(out, &files, &bundle)?;
        }

        let rendered = prepared.run(&stdlib, &input_dir.path, out, args.check)?;

        accounted += timing(args, "render and write", render_start);

        if rendered != ExitCode::SUCCESS {
            return Ok(rendered);
        }

        if !args.check {
            write_published(out, &published)?;
        }

        let counts = summary::Counts {
            modules: site.modules.len(),
            items,
            procedures,
            examples: examples.len(),
        };
        let code = link_status(args, &broken, &unlinked, filtered);

        Ok(summary::finish(
            run,
            &counts,
            (!args.check).then_some(out),
            cwd,
            code,
        ))
    })();

    if args.timings {
        eprintln!(
            "jacket doc timings: rest: {:.3}s",
            total_start
                .elapsed()
                .saturating_sub(accounted)
                .as_secs_f64()
        );
        eprintln!(
            "jacket doc timings: total: {:.3}s",
            total_start.elapsed().as_secs_f64()
        );
    }

    result
}

/// Files owned by the model step; the theme only registers them as link targets.
fn auxiliary_files(
    site: &Site,
    images: impl Iterator<Item = (String, Vec<u8>)>,
    version: &str,
    examples: &BTreeMap<String, String>,
    library: bool,
) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    for (name, bytes) in images {
        files.push((format!("assets/{name}"), bytes));
    }

    let mut add = |path: String, text: String| files.push((path, text.into_bytes()));

    add("search-index.json".into(), search::index(site));

    if !version.is_empty() {
        add(
            "versions.json".into(),
            serde_json::json!([{ "version": version, "url": "./" }]).to_string(),
        );
    }

    for (id, parts) in examples {
        add(format!("examples/{id}.json"), parts.clone());
    }

    if site.runtime {
        add("runtime.json".into(), playground::runtime_json(library));
    }

    files
}

/// Runs the commands of the guides' `console` blocks and reports each block whose output is not
/// what it shows (see [`console`]); with `--accept`, writes what they printed instead. False when
/// a block is out of date. Nothing runs with `--no-test-examples`.
fn check_consoles(
    args: &DocArgs,
    doc: &Doc,
    (config_dir, cwd): (&Path, &Path),
    (jaic, stdlib): (&Path, &Path),
    accounted: &mut std::time::Duration,
) -> Result<bool, String> {
    if args.no_test_examples {
        return Ok(true);
    }

    let started = std::time::Instant::now();
    let jacket = std::env::current_exe().map_err(|e| format!("cannot find this jacket: {e}"))?;
    // The commands run from a folder laid out like an installation, so what they print is what
    // an installed jacket prints.
    let installed = console::Installed::stage(&jacket, jaic, stdlib)?;
    let tools = installed.tools();
    let book = view::guide::book_files(config_dir, doc)?;
    let files = doc
        .home
        .iter()
        .chain(doc.page.iter().map(|p| &p.file))
        .chain(doc.section.iter().map(|s| &s.file))
        .chain(&doc.console_files)
        .chain(&book);
    let mut ok = true;

    for file in files {
        let path = config_dir.join(file);
        let shown = path
            .strip_prefix(cwd)
            .unwrap_or(&path)
            .display()
            .to_string();

        for problem in console::check(&path, &shown, &tools, args.accept)? {
            crate::status::error(format_args!("{problem}"));
            ok = false;
        }
    }

    *accounted += timing(args, "console blocks", started);
    Ok(ok)
}

fn timing(args: &DocArgs, label: &str, start: std::time::Instant) -> std::time::Duration {
    let elapsed = start.elapsed();

    if args.timings {
        eprintln!("jacket doc timings: {label}: {:.3}s", elapsed.as_secs_f64());
    }

    elapsed
}

/// `[doc] files`, read for the site root under their own names. A name the site already uses
/// is an error rather than a silent replacement; pages are checked when these are written,
/// after them.
fn published_files(
    config_dir: &Path,
    listed: &[String],
    site: &[(String, Vec<u8>)],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();

    for entry in listed {
        let path = config_dir.join(entry);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| format!("[doc] files: `{entry}` has no file name"))?;

        if site.iter().chain(&out).any(|(taken, _)| *taken == name) {
            return Err(format!(
                "[doc] files: `{entry}` would replace the site's own `{name}`"
            ));
        }

        let bytes = std::fs::read(&path)
            .map_err(|e| format!("[doc] files: cannot read {}: {e}", path.display()))?;

        out.push((name, bytes));
    }

    Ok(out)
}

/// Writes `[doc] files` into the rendered site, refusing to replace a page.
fn write_published(out: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    use std::io::Write;

    for (name, bytes) in files {
        let path = out.join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => {
                    format!("[doc] files: `{name}` would replace the site's own `{name}`")
                }
                _ => format!("cannot write {}: {e}", path.display()),
            })?;

        file.write_all(bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }

    Ok(())
}

fn json_bytes(value: &impl serde::Serialize) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|e| format!("cannot serialize documentation view: {e}"))
}

/// Replaces `out` with `files`, and the browser compiler's `runtime` files below `runtime/`.
fn write_site(
    out: &Path,
    files: &[(String, Vec<u8>)],
    runtime: &[(String, Vec<u8>)],
) -> Result<(), String> {
    if out.exists() {
        let is_ours = out.join(MARKER).is_file()
            || std::fs::read_dir(out).is_ok_and(|mut entries| entries.next().is_none());

        if !is_ours {
            return Err(format!(
                "{} exists and `jacket doc` did not make it; remove it or choose another --out",
                out.display()
            ));
        }

        std::fs::remove_dir_all(out).map_err(|e| format!("cannot clear {}: {e}", out.display()))?;
    }

    let write = |path: PathBuf, bytes: &[u8]| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }

        std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
    };

    write(out.join(MARKER), b"")?;

    for (path, bytes) in files {
        write(out.join(path), bytes)?;
    }

    for (path, bytes) in runtime {
        write(out.join("runtime").join(path), bytes)?;
    }

    Ok(())
}

/// Makes the home file the front page: it keeps the front page's place, title and sidebar.
fn use_home(guides: &mut Vec<view::PageView>, index: &mut view::PageView) {
    let Some(i) = guides.iter().position(|g| g.path == view::guide::HOME) else {
        return;
    };
    let mut home = guides.remove(i);

    home.path = String::new();
    home.title.clone_from(&index.title);
    home.description.clone_from(&index.description);
    home.side_label.clone_from(&index.side_label);
    std::mem::swap(&mut home.sidebar, &mut index.sidebar);
    *index = home;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_state_says_when_git_cannot_run_or_there_is_no_checkout() {
        let dir = std::env::temp_dir().join(format!("jacket-doc-git-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let missing = git_state_with("jacket-no-such-git", &dir).err().unwrap();

        assert!(missing.contains("jacket-no-such-git"), "{missing}");

        // A folder outside any checkout is not an error: there is nothing to link to.
        if let Ok(state) = git_state_with("git", &dir) {
            assert!(state.is_none());
        }

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_insert_that_could_not_be_expanded_is_a_warning_with_its_place_and_reason() {
        let json = r#"{"file":"/s/Bytes/module.jai","docs":"","docs_line":1,"platforms":[],"items":[],"unexpanded":[{"file":"/s/Bytes/module.jai","line":409,"reason":"make needs a parameter"}]}"#;
        let module = model::parse("Bytes", json, Path::new("/s"), Path::new("/s")).unwrap();
        let warnings = unexpanded_warnings(&[module]);

        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with("Bytes: what the #insert at Bytes/module.jai:409 declares"),
            "{warnings:?}"
        );
        assert!(
            warnings[0].ends_with("make needs a parameter"),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_generated_item_without_docs_says_where_the_docs_go() {
        let json = r#"{"file":"/s/Gen/module.jai","docs":"","docs_line":1,"platforms":[],"items":[
{"name":"Bare","kind":"struct","file":"/s/Gen/module.jai#insert:7","line":1,"docs":"","generated":true},
{"name":"Told","kind":"struct","file":"/s/Gen/module.jai#insert:7","line":3,"docs":"Has docs.","generated":true},
{"name":"Mine","kind":"struct","file":"/s/Gen/module.jai","line":3,"docs":"","generated":false}]}"#;
        let module = model::parse("Gen", json, Path::new("/s"), Path::new("/s")).unwrap();
        let problems = undocumented_generated(&[module]);

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].starts_with("Gen.Bare has no docs")
                && problems[0].contains("#insert at Gen/module.jai:7")
                && problems[0].contains("the generator emits"),
            "{problems:?}"
        );
    }

    #[test]
    fn the_base_path_needs_both_slashes() {
        assert_eq!(base_path("/docs/jacket/").unwrap(), "/docs/jacket/");
        assert!(base_path("/docs/jacket").is_err());
        assert!(base_path("docs/").is_err());
    }

    #[test]
    fn the_engine_follows_the_flags_and_never_what_is_installed() {
        let (jaic, stdlib) = (Path::new("jaic"), Path::new("/s"));
        let pick = |runtime: Option<&Path>, root: &Path, node: bool| {
            engine(runtime, root, stdlib, jaic, &[], node)
                .map(|e| matches!(e, example_check::Engine::Browser { .. }))
        };

        // No flag: the interpreter, with or without Node.
        assert_eq!(pick(None, stdlib, false), Ok(false));
        assert_eq!(pick(None, stdlib, true), Ok(false));
        // `--runtime` asks for the browser compiler.
        assert_eq!(pick(Some(Path::new("rt")), stdlib, true), Ok(true));
        let no_node = pick(Some(Path::new("rt")), stdlib, false).unwrap_err();

        assert!(
            no_node.contains("`node` is not installed") && no_node.contains("drop --runtime"),
            "{no_node}"
        );
        // Another library is supplied to the bundle; extra import folders are not.
        assert_eq!(
            pick(Some(Path::new("rt")), Path::new("/lib"), true),
            Ok(true)
        );
        let imports = engine(
            Some(Path::new("rt")),
            Path::new("/lib"),
            stdlib,
            jaic,
            &["-import_dir".into(), "/more".into()],
            true,
        )
        .err()
        .unwrap();

        assert!(
            imports.contains("--runtime") && imports.contains("other folders"),
            "{imports}"
        );
    }
}
