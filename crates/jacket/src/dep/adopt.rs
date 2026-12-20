//! `jacket dep init`: adopting the submodules a project already has.
use jacket_config::Dependency;

use super::commands::{Gate, Verdict, asked, path_of, resolved_tag, short, show, url_of};
use super::{Ctx, DepError, Project, Result, manifest};

/// The module folders a compile searches by itself: `<dir>/modules` and `[project] import_path`.
pub(super) fn module_folders(project: &Project) -> Vec<String> {
    let mut folders = vec!["modules".to_string()];

    for dir in &project.config.project.import_path.0 {
        let dir = dir.trim_end_matches('/').trim_start_matches("./");

        if !dir.is_empty() && !folders.iter().any(|f| f == dir) {
            folders.push(dir.to_string());
        }
    }

    folders
}

/// A random lowercase-and-digit text, for `[resolver] seed`.
pub(super) fn fresh_seed() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut seed = String::new();
    let state = std::collections::hash_map::RandomState::new();

    while seed.len() < 8 {
        let mut hasher = state.build_hasher();

        hasher.write_usize(seed.len());
        let mut n = hasher.finish();

        for _ in 0..4 {
            seed.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
            n /= 36;
        }
    }

    seed
}

pub(super) fn init(ctx: &mut Ctx, project: &mut Project, reseed: bool) -> Result<()> {
    let known = ctx.git.submodules(&project.dir)?;
    let folders = module_folders(project);

    // The seed is part of the policy the adopted versions are checked against, so it is chosen
    // first and written with the entries.
    let fresh = (reseed || project.config.resolver.seed.is_none()).then(fresh_seed);
    let resolver = jacket_config::Resolver {
        seed: fresh
            .clone()
            .or_else(|| project.config.resolver.seed.clone()),
        ..project.config.resolver.clone()
    };
    let mut text = project.text.clone();
    let mut adopted = 0;
    let mut rows = Vec::new();

    for sub in &known {
        let folder = sub.path.parent().unwrap_or("");

        if !folders.iter().any(|f| f == folder) {
            continue;
        }

        let name = sub.path.name().to_string();
        let mut listed = false;

        for e in project.config.dependencies.values() {
            listed |= path_of(&name, e)? == sub.path;
        }

        if listed || project.config.dependencies.contains_key(&name) {
            continue;
        }

        let Some(url) = &sub.url else {
            continue;
        };
        let mut entry = Dependency {
            git: url.to_string(),
            path: (sub.path.as_str() != format!("modules/{name}")).then(|| sub.path.to_string()),
            ..Dependency::default()
        };
        let tag = if ctx.git.initialised(&project.dir, &sub.path)? {
            resolved_tag(ctx.git, project, &entry, &sub.path, &sub.commit)
        } else {
            None
        };

        match tag {
            Some(tag) => entry.tag = Some(tag),
            None => entry.rev = Some(short(&sub.commit).to_string()),
        }

        let gate = Gate::from_resolver(&resolver, &name, &entry, &url_of(project, &entry)?)?;
        let (subject, verdict) = match &entry.tag {
            Some(tag) => (tag.clone(), gate.check(ctx, tag, &sub.commit)),
            None if gate.active() => (
                format!("rev {}", short(&sub.commit)),
                Verdict::Unknown("a commit has no release, so no recorded publish time".into()),
            ),
            None => (String::new(), Verdict::Allowed),
        };

        if !matches!(verdict, Verdict::Allowed) {
            let error = gate.refuse(&subject, &verdict, &entry);

            let _ = writeln!(
                ctx.err,
                "{}",
                ctx.view.warning_with(&error.message, &error.notes)
            );
        }

        text =
            manifest::set_dependency(&text, project.table, &name, &entry).map_err(DepError::new)?;
        rows.push(ctx.view.info(
            "adopted",
            &format!("{name}  {}", ctx.view.dim(&asked(&entry))),
        ));
        adopted += 1;
    }

    for folder in &folders {
        let dir = project.dir.join(folder);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut vendored: Vec<String> = entries
            .filter_map(std::result::Result::ok)
            .filter(|e| {
                let path = e.path();

                !known.iter().any(|s| project.dir.join(&s.path) == path)
                    && (path.join("module.jai").is_file()
                        || path.extension().is_some_and(|x| x == "jai"))
            })
            .map(|e| format!("{folder}/{}", e.file_name().to_string_lossy()))
            .filter(|p| {
                !project
                    .config
                    .dependencies
                    .iter()
                    .any(|(n, e)| path_of(n, e).is_ok_and(|own| own.as_str() == p))
            })
            .collect();

        vendored.sort();

        for path in vendored {
            rows.push(ctx.view.info(
                "vendored",
                &format!("{path}  {}", ctx.view.dim("not managed")),
            ));
        }
    }

    if let Some(seed) = &fresh {
        text = manifest::set_seed(&text, seed);
    }

    if text != project.text {
        project.save(text)?;
    }

    let view = ctx.view;
    let mut lines = vec![view.header("init", "jacket.toml")];

    lines.extend(rows);
    lines.push(view.ok(&if adopted == 0 {
        "no submodules to adopt".to_string()
    } else {
        format!(
            "adopted {}",
            jaic::progress::view::count(adopted, "dependency", "dependencies")
        )
    }));
    show(ctx, &lines);
    Ok(())
}
