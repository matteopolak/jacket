//! `jacket dep check`: the project, its submodules and the remotes' tags agree.
use std::collections::BTreeSet;

use jacket_config::Dependency;

use super::adopt::module_folders;
use super::bindings;
use super::commands::{moved, path_of, short, source_of, url_of};
use super::dedupe;
use super::git::Submodule;
use super::resolve::{self, Asked, Reading};
use super::types::{RefName, Revision, SubPath};
use super::{Ctx, DepError, Project, Result};

pub(super) fn check(ctx: &mut Ctx, project: &Project, offline: bool) -> Result<bool> {
    let known = ctx.git.submodules(&project.dir)?;
    let mut problems: Vec<String> = Vec::new();

    for (name, entry) in &project.config.dependencies {
        if bindings::is(entry) {
            problems.extend(bindings::problems(ctx, name, entry, offline)?);
            continue;
        }

        let path = path_of(name, entry)?;
        let Some(sub) = known.iter().find(|s| s.path == path) else {
            problems.push(format!("{name}: {path} is not a submodule"));
            continue;
        };

        if let Some(url) = &sub.url
            && !source_of(entry).is_ok_and(|own| own.same_repo(url))
        {
            problems.push(format!(
                "{name}: .gitmodules has {url}, jacket.toml has {}",
                entry.git
            ));
        }

        if !ctx.git.initialised(&project.dir, &path)? {
            problems.push(format!(
                "{name}: {path} is not checked out; run `jacket dep sync`"
            ));
            continue;
        }

        match ctx.git.head(&project.dir, &path) {
            Ok(head) if head != sub.commit => problems.push(format!(
                "{name}: {path} is at {}, the pin is {}; run `jacket dep sync`",
                short(&head),
                short(&sub.commit)
            )),
            Err(error) => problems.push(format!("{name}: {error}")),
            Ok(_) => {}
        }

        check_pin(ctx, project, name, entry, sub, offline, &mut problems);
    }

    let managed: BTreeSet<SubPath> = project
        .submodule_entries()
        .map(|(n, e)| path_of(n, e))
        .collect::<Result<_>>()?;
    let folders = module_folders(project);

    for sub in &known {
        if !managed.contains(&sub.path)
            && folders.iter().any(|f| f == sub.path.parent().unwrap_or(""))
        {
            problems.push(format!(
                "{} is a submodule that jacket.toml does not list; run `jacket dep init`",
                sub.path
            ));
        }
    }

    for (file, name) in inherited(project)? {
        if !project.config.dependencies.contains_key(&name) {
            problems.push(format!(
                "{name}: {file} takes it from the workspace, and [workspace.dependencies] has no such entry"
            ));
        }
    }

    problems.extend(dedupe::problems(ctx, project)?);

    if problems.is_empty() {
        let view = ctx.view;
        let total = project.config.dependencies.len();

        super::commands::show(
            ctx,
            &[
                view.header(
                    "check",
                    &jaic::progress::view::count(total, "dependency", "dependencies"),
                ),
                view.ok(&if total == 1 {
                    "1 dependency agrees with its pin".to_string()
                } else {
                    format!("{total} dependencies agree with their pins")
                }),
            ],
        );

        return Ok(true);
    }

    for problem in problems {
        let _ = writeln!(ctx.err, "{}", ctx.view.error(&problem, &[]));
    }

    Ok(false)
}

/// The `{ workspace = true }` entries of a workspace's packages: the file of each, from the
/// root, and the dependency it names. Nothing outside a workspace.
pub(super) fn inherited(project: &Project) -> Result<Vec<(String, String)>> {
    if project.table != "workspace.dependencies" {
        return Ok(Vec::new());
    }

    let members = jacket_config::workspace::members(&jacket_config::Disk, &project.dir)
        .map_err(|e| DepError::new(e.to_string()))?;
    let dirs = std::iter::once(project.dir.clone()).chain(members.into_iter().map(|m| m.dir));
    let mut out = Vec::new();

    for dir in dirs {
        let file = dir.join(jacket_config::FILE_NAME);
        let text = std::fs::read_to_string(&file)
            .map_err(|e| DepError::new(format!("{}: {e}", file.display())))?;
        let (config, _) = jacket_config::parse_noting(&text)
            .map_err(|e| DepError::new(format!("{}: {e}", file.display())))?;
        let shown = file.strip_prefix(&project.dir).unwrap_or(&file);
        let shown = shown.display().to_string().replace('\\', "/");

        out.extend(
            config
                .dependencies
                .into_iter()
                .filter(|(_, entry)| entry.workspace)
                .map(|(name, _)| (shown.clone(), name)),
        );
    }

    Ok(out)
}

fn check_pin(
    ctx: &Ctx,
    project: &Project,
    name: &str,
    entry: &Dependency,
    sub: &Submodule,
    offline: bool,
    problems: &mut Vec<String>,
) {
    let path = &sub.path;
    let tag: RefName = match Asked::of(entry) {
        Err(why) => {
            problems.push(format!("{name}: {why}"));
            return;
        }
        Ok(Asked::Rev(rev)) => {
            if !sub.commit.starts_with(&rev) {
                problems.push(format!(
                    "{name}: rev {rev} does not match the pinned commit {}",
                    short(&sub.commit)
                ));
            }

            return;
        }
        Ok(Asked::Unpinned) => return,
        Ok(Asked::Tag(tag)) => {
            match ctx
                .git
                .local_commit(&project.dir, path, &Revision::from(&tag))
            {
                Ok(Some(local)) if local != sub.commit => problems.push(format!(
                    "{name}: tag {tag} is {} in the checkout, the pin is {}",
                    short(&local),
                    short(&sub.commit)
                )),
                Ok(None) => problems.push(format!("{name}: the checkout has no tag {tag}")),
                _ => {}
            }

            tag
        }
        Ok(Asked::Range(requirement)) => {
            let at = ctx
                .git
                .tags_at(&project.dir, path, &sub.commit)
                .unwrap_or_default();
            let Ok(reading) = Reading::of(entry) else {
                return;
            };
            let admitted: Vec<RefName> = at
                .into_iter()
                .filter(|t| {
                    reading
                        .parse(t.as_str())
                        .is_some_and(|v| requirement.range().matches(&v))
                })
                .collect();

            if admitted.is_empty() {
                problems.push(format!(
                    "{name}: the pinned commit {} has no tag satisfying {requirement}; run `jacket dep update {name}`",
                    short(&sub.commit)
                ));
                return;
            }

            match resolve::resolved(&reading, &admitted) {
                Some(tag) => tag.clone(),
                None => return,
            }
        }
    };

    if offline {
        return;
    }

    let asked = url_of(project, entry).and_then(|u| ctx.git.remote_tags(&u));

    match asked {
        Ok(remote) => match remote.iter().find(|t| t.name == tag) {
            Some(t) if t.commit != sub.commit => {
                problems.push(moved(name, &tag, &t.commit, &sub.commit).message);
            }
            None => problems.push(format!("{name}: the remote no longer has tag {tag}")),
            _ => {}
        },
        Err(error) => problems.push(format!("{name}: {error}")),
    }
}
