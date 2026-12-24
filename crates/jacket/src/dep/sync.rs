//! `jacket dep sync`: the submodules of a project and the libraries its programs, or one program, import.
use std::path::Path;

use jaic::progress::view::{NARROW, count};

use super::commands::{extras, path_of, show};
use super::{Ctx, DepError, Project, Result, bindings, dedupe};

/// `dep sync <file>`: the libraries the program `file` imports, in its project or, with none, recorded beside it.
pub(super) fn single(ctx: &mut Ctx, file: &Path, targets: &[String]) -> Result<()> {
    if !file.is_file() {
        return Err(DepError::new(format!("{} is not a file", file.display())));
    }

    let (mut project, _) = Project::of_file(file)?;

    sync(ctx, &mut project, targets, Some(file))
}

pub(super) fn sync(
    ctx: &mut Ctx,
    project: &mut Project,
    targets: &[String],
    file: Option<&Path>,
) -> Result<()> {
    // With a file, only its libraries are built; the submodules are the whole project's.
    let known = match file {
        Some(_) => Vec::new(),
        None => ctx.git.submodules(&project.dir)?,
    };
    let mut paths = Vec::new();

    for (name, entry) in project.submodule_entries().filter(|_| file.is_none()) {
        let path = path_of(name, entry)?;

        if !known.iter().any(|s| s.path == path) {
            return Err(DepError::new(format!(
                "{name} is in jacket.toml but {path} is not a submodule"
            ))
            .note(format!("run `jacket dep remove {name}` and add it again")));
        }

        if !paths.contains(&path) {
            paths.push(path);
        }
    }

    if !paths.is_empty() {
        ctx.git.sync(&project.dir, &paths)?;
        dedupe::checkout_nested(ctx, project)?;
    }

    let libraries = bindings::sync(ctx, project, targets, file)?;
    let view = ctx.view;
    let total = paths.len() + libraries.len();

    if total == 0 {
        show(
            ctx,
            &[view.header("sync", "none"), view.ok("no dependencies")],
        );
        return Ok(());
    }

    let mut lines = vec![view.header("sync", &count(total, "dependency", "dependencies"))];

    lines.extend(paths.iter().map(|path| view.info("path", path.as_str())));
    lines.extend(libraries.iter().map(|(name, how)| view.info(name, how)));
    lines.extend(extras(ctx, NARROW));

    if !paths.is_empty() {
        lines.push(view.ok(&format!(
            "checked out {}",
            count(paths.len(), "dependency", "dependencies")
        )));
    }

    if !libraries.is_empty() {
        lines.push(view.ok(&format!(
            "{} ready",
            count(libraries.len(), "library", "libraries")
        )));
    }

    show(ctx, &lines);
    Ok(())
}
