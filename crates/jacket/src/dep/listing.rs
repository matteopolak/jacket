//! `jacket dep list`: each dependency's pin and the newer release its remote offers, as a muted
//! header over aligned rows.
use jacket_config::Dependency;
use jaic::progress::view::count;

use super::bindings;
use super::commands::{Gate, asked, path_of, resolved_tag, say, short, show, url_of};
use super::dedupe;
use super::inspect::requirements;
use super::resolve::{self, Asked, Reading};
use super::spec::RepoUrl;
use super::types::CommitId;
use super::view::{View, table};
use super::{Ctx, Project, Result};

/// What a remote offers beyond the pin, for `list`'s last column.
fn newer(
    ctx: &Ctx,
    gate: &Gate,
    entry: &Dependency,
    url: &RepoUrl,
    resolved: Option<&str>,
    commit: Option<&CommitId>,
) -> String {
    let Ok(tags) = ctx.git.remote_tags(url) else {
        return "unreachable".into();
    };
    let Ok(reading) = Reading::of(entry) else {
        return "-".into();
    };
    let asked = Asked::of(entry).unwrap_or(Asked::Unpinned);

    if let Asked::Range(requirement) = &asked {
        let range = requirement.range().clone();
        let current = resolved.and_then(|t| reading.parse(t));

        return match (
            resolve::matching(&reading, &tags, Some(&range)).first(),
            current,
        ) {
            (Some(best), Some(current)) if best.version > current => {
                format!(
                    "{}{}",
                    best.tag,
                    age_note(ctx, gate, &best.tag, &best.commit)
                )
            }
            (Some(best), None) if Some(&best.commit) != commit => {
                format!(
                    "{}{}",
                    best.tag,
                    age_note(ctx, gate, &best.tag, &best.commit)
                )
            }
            _ => "-".into(),
        };
    }

    if matches!(asked, Asked::Rev(_)) {
        return match ctx.git.remote_head(url) {
            Ok(head) if Some(&head) != commit => format!("{} new commits", short(&head)),
            _ => "-".into(),
        };
    }

    "-".into()
}

/// What the cache alone says about a version's age, for `list` (which never asks a forge).
fn age_note(ctx: &Ctx, gate: &Gate, tag: &str, commit: &CommitId) -> &'static str {
    if !gate.active() {
        return "";
    }

    match gate
        .repo
        .as_ref()
        .and_then(|r| ctx.cache.known(r, tag, commit))
    {
        Some(published) if ctx.now - published >= gate.policy.required(&gate.name, tag) => "",
        Some(_) => " held back",
        None => " age unchecked",
    }
}

/// Prints the dependencies; false when a requirement is not met by any copy.
pub(super) fn list(
    ctx: &mut Ctx,
    project: &Project,
    all_tags: bool,
    offline: bool,
) -> Result<bool> {
    let view = ctx.view;

    if project.config.dependencies.is_empty() {
        show(
            ctx,
            &[
                view.header("dependencies", "none"),
                view.ok("no dependencies"),
            ],
        );
        say(
            ctx,
            view.dim(
                "  `jacket dep search` lists the C and C++ libraries `jacket dep add` can add",
            ),
        );

        return Ok(true);
    }

    let known = ctx.git.submodules(&project.dir)?;
    let mut header = ["name", "asked", "resolved", "commit", "path"]
        .map(String::from)
        .to_vec();

    if !offline {
        header.push("newer".into());
    }

    let mut rows = vec![header];

    for (name, entry) in &project.config.dependencies {
        if bindings::is(entry) {
            let recipe = bindings::recipe(name)?;
            let mut row = vec![
                name.clone(),
                asked(entry),
                bindings::shown(entry, &recipe),
                "-".into(),
                recipe.import(),
            ];

            if !offline {
                row.push(bindings::newer(ctx, &recipe, entry));
            }

            rows.push(row);

            continue;
        }

        let path = path_of(name, entry)?;
        let sub = known.iter().find(|s| s.path == path);
        let (resolved, commit) = match sub {
            Some(sub) if ctx.git.initialised(&project.dir, &path)? => (
                resolved_tag(ctx.git, project, entry, &path, &sub.commit),
                short(&sub.commit).to_string(),
            ),
            Some(sub) => (None, short(&sub.commit).to_string()),
            None => (None, "-".into()),
        };
        let shown = match (sub, &resolved) {
            (None, _) => "not a submodule".to_string(),
            (Some(_), Some(tag)) => tag.clone(),
            (Some(_), None) if !ctx.git.initialised(&project.dir, &path)? => {
                "not checked out".into()
            }
            _ => "-".into(),
        };
        let mut row = vec![name.clone(), asked(entry), shown, commit, path.to_string()];

        if !offline {
            let full = sub.map(|s| &s.commit);
            let url = url_of(project, entry)?;
            let gate = Gate::new(project, name, entry, &url)?;

            row.push(newer(ctx, &gate, entry, &url, resolved.as_deref(), full));
        }

        rows.push(row);
    }

    let total = rows.len() - 1;
    let unready = rows
        .iter()
        .skip(1)
        .any(|row| matches!(row[2].as_str(), "not checked out" | "not a submodule"));

    show(
        ctx,
        &[view.header("dependencies", &count(total, "dependency", "dependencies"))],
    );
    show(ctx, &table(view, &rows, paint_cell));

    // Sharing routes each requirer to a copy, so what its own nested pins say does not apply.
    let mut met = true;

    if dedupe::enabled(project) {
        let served = dedupe::served(ctx, project)?;

        for line in served.lines {
            say(ctx, format!("  {}", view.dim(&line)));
        }

        for problem in &served.problems {
            met = false;
            let _ = writeln!(ctx.err, "{}", view.error(problem, &[]));
        }
    } else {
        for line in requirements(ctx, project, &known)? {
            say(ctx, format!("  {}", view.dim(&line)));
        }
    }

    if all_tags {
        for (name, entry) in project.submodule_entries() {
            let tags = ctx.git.remote_tags(&url_of(project, entry)?)?;
            let reading = Reading::of(entry)?;
            let skipped: Vec<&str> = tags
                .iter()
                .filter(|t| reading.parse(t.name.as_str()).is_none())
                .map(|t| t.name.as_str())
                .collect();

            if !skipped.is_empty() {
                say(
                    ctx,
                    view.info(
                        "tags",
                        &view.dim(&format!("{name}: not versions: {}", skipped.join(", "))),
                    ),
                );
            }
        }
    }

    let checkouts = project.submodule_entries().count();

    if met && !unready && checkouts > 0 {
        say(
            ctx,
            view.ok(&format!(
                "{} checked out",
                count(checkouts, "dependency", "dependencies")
            )),
        );
    } else if met && !unready {
        say(ctx, view.ok(&count(total, "library", "libraries")));
    }

    Ok(met)
}

/// One cell of `list`'s table in the colour of its column: the name bold, the resolved version
/// green, a newer release yellow, the rest plain or muted.
fn paint_cell(view: View, column: usize, cell: &str) -> String {
    match (column, cell) {
        (0, _) => view.bold(cell),
        (_, "-") => view.dim(cell),
        (2, "not checked out" | "not a submodule") => view.yellow(cell),
        (2, _) => view.green(cell),
        (5, _) => view.yellow(cell),
        _ => cell.to_string(),
    }
}
