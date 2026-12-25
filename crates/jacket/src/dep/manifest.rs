//! Edits to `jacket.toml` that keep the rest of the file as it is: comments, order and spacing.
//! Only the dependency entries (`[dependencies]`, or `[workspace.dependencies]` in a workspace) and `[resolver] seed` are ever touched.
use jacket_config::Dependency;

use super::DepError;

fn quote(text: &str) -> String {
    let mut out = String::from("\"");

    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }

    out.push('"');
    out
}

/// Whether `name` can be written as a bare TOML key.
fn bare(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn key(name: &str) -> String {
    if bare(name) {
        name.to_string()
    } else {
        quote(name)
    }
}

/// `{ git = "...", version = "..." }`, or `{ bindings = "..." }` for a library built from a
/// recipe.
pub fn inline(entry: &Dependency) -> String {
    let mut parts = vec![match &entry.bindings {
        Some(library) => format!("bindings = {}", quote(library)),
        None => format!("git = {}", quote(&entry.git)),
    }];

    for (name, value) in [
        ("version", &entry.version),
        ("resolved", &entry.resolved),
        ("sha256", &entry.sha256),
        ("tag", &entry.tag),
        ("rev", &entry.rev),
        ("path", &entry.path),
        ("module", &entry.module),
        ("scheme", &entry.scheme),
        ("tag-prefix", &entry.tag_prefix),
        ("min-release-age", &entry.min_release_age),
    ] {
        if let Some(value) = value {
            parts.push(format!("{name} = {}", quote(value)));
        }
    }

    if entry.shared {
        parts.push("shared = true".to_string());
    }

    format!("{{ {} }}", parts.join(", "))
}

/// The line `[dependencies]` holds for `name`.
pub fn line(name: &str, entry: &Dependency) -> String {
    format!("{} = {}", key(name), inline(entry))
}

fn header(line: &str) -> Option<&str> {
    let line = line.trim();
    let inner = line.strip_prefix('[')?;

    if inner.starts_with('[') {
        return Some(line.trim_start_matches('[').trim_end_matches(']').trim());
    }

    Some(inner.split(']').next()?.trim())
}

/// The line range of table `name` (after its header, up to the next one).
fn table_span(lines: &[&str], name: &str) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| header(l) == Some(name))? + 1;
    let end = lines[start..]
        .iter()
        .position(|l| header(l).is_some())
        .map_or(lines.len(), |i| start + i);

    Some((start, end))
}

/// The index of the line `name = ...` within `lines[from..to]`.
fn entry_line(lines: &[&str], from: usize, to: usize, name: &str) -> Option<usize> {
    (from..to).find(|&i| {
        let line = lines[i].trim_start();
        let Some((k, _)) = line.split_once('=') else {
            return false;
        };

        k.trim().trim_matches('"') == name
    })
}

fn join(lines: &[String], text: &str) -> String {
    let mut out = lines.join("\n");

    if text.ends_with('\n') || text.is_empty() {
        out.push('\n');
    }

    out
}

/// Sets `name`'s entry under `[dependencies]`, replacing its line or adding one. An entry
/// written as its own `[dependencies.name]` table is an error: the file would have two.
pub fn set_dependency(
    text: &str,
    table: &str,
    name: &str,
    entry: &Dependency,
) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();

    if lines
        .iter()
        .any(|l| header(l).is_some_and(|h| h == format!("{table}.{name}")))
    {
        return Err(format!(
            "`[{table}.{name}]` is written as its own table; rewrite it as `{name} = {{ ... }}` under `[{table}]` first"
        ));
    }

    let line = format!("{} = {}", key(name), inline(entry));
    let mut out: Vec<String> = lines.iter().map(ToString::to_string).collect();

    if let Some((from, to)) = table_span(&lines, table) {
        if let Some(at) = entry_line(&lines, from, to, name) {
            out[at] = line;
        } else {
            let mut at = to;

            while at > from && lines[at - 1].trim().is_empty() {
                at -= 1;
            }

            out.insert(at, line);
        }
    } else {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }

        out.push(format!("[{table}]"));
        out.push(line);
    }

    Ok(join(&out, text))
}

/// The error for an entry [`remove_dependency`] does not find.
pub(super) fn not_a_line(name: &str) -> DepError {
    DepError::new(format!(
        "`{name}` is not written as a `{name} = ...` line in jacket.toml, so it cannot be removed from it"
    ))
    .note("write it as one `name = { ... }` line under its table, then remove it again")
}

/// Removes `name`'s entry; `false` when there was none.
pub fn remove_dependency(text: &str, table: &str, name: &str) -> (String, bool) {
    let lines: Vec<&str> = text.lines().collect();
    let Some((from, to)) = table_span(&lines, table) else {
        return (text.to_string(), false);
    };
    let Some(at) = entry_line(&lines, from, to, name) else {
        return (text.to_string(), false);
    };
    let out: Vec<String> = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != at)
        .map(|(_, l)| l.to_string())
        .collect();

    (join(&out, text), true)
}

/// Writes `seed = "..."` under `[resolver]`, replacing a seed already there.
pub fn set_seed(text: &str, seed: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let line = format!("seed = {}", quote(seed));
    let mut out: Vec<String> = lines.iter().map(ToString::to_string).collect();

    if let Some((from, to)) = table_span(&lines, "resolver") {
        if let Some(at) = entry_line(&lines, from, to, "seed") {
            out[at] = line;
        } else {
            out.insert(from, line);
        }
    } else {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }

        out.push("[resolver]".into());
        out.push(line);
    }

    join(&out, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(git: &str, tag: &str) -> Dependency {
        Dependency {
            git: git.into(),
            tag: Some(tag.into()),
            ..Dependency::default()
        }
    }

    #[test]
    fn an_entry_is_added_under_a_new_table_at_the_end() {
        let text = "[project]\nentry = [\"main.jai\"]\n";
        let out = set_dependency(text, "dependencies", "jaison", &entry("a/jaison", "v1")).unwrap();

        assert_eq!(
            out,
            "[project]\nentry = [\"main.jai\"]\n\n[dependencies]\njaison = { git = \"a/jaison\", tag = \"v1\" }\n"
        );
    }

    #[test]
    fn an_entry_joins_its_table_keeps_comments_and_replaces_in_place() {
        let text = "[dependencies]\n# json\njaison = { git = \"a/jaison\", tag = \"v1\" }\n\n[lint]\nmax-nesting = 3\n";
        let out = set_dependency(text, "dependencies", "utf8", &entry("a/utf8", "v2")).unwrap();

        assert_eq!(
            out,
            "[dependencies]\n# json\njaison = { git = \"a/jaison\", tag = \"v1\" }\nutf8 = { git = \"a/utf8\", tag = \"v2\" }\n\n[lint]\nmax-nesting = 3\n"
        );
        let again =
            set_dependency(&out, "dependencies", "jaison", &entry("a/jaison", "v3")).unwrap();

        assert!(again.contains("jaison = { git = \"a/jaison\", tag = \"v3\" }"));
        assert_eq!(again.matches("jaison").count(), 2, "{again}");
    }

    #[test]
    fn workspace_entries_go_under_their_own_table() {
        let text = "[workspace]\nmembers = [\"a\"]\n";
        let out = set_dependency(
            text,
            "workspace.dependencies",
            "json",
            &entry("a/json", "v1"),
        )
        .unwrap();

        assert_eq!(
            out,
            "[workspace]\nmembers = [\"a\"]\n\n[workspace.dependencies]\njson = { git = \"a/json\", tag = \"v1\" }\n"
        );
        assert!(remove_dependency(&out, "workspace.dependencies", "json").1);
    }

    #[test]
    fn a_dependency_written_as_its_own_table_is_refused() {
        let text = "[dependencies.jaison]\ngit = \"a/jaison\"\n";

        assert!(set_dependency(text, "dependencies", "jaison", &entry("a/jaison", "v1")).is_err());
    }

    #[test]
    fn removing_drops_one_line_only() {
        let text = "[dependencies]\na = { git = \"x/a\" }\nb = { git = \"x/b\" }\n";
        let (out, found) = remove_dependency(text, "dependencies", "a");

        assert!(found);
        assert_eq!(out, "[dependencies]\nb = { git = \"x/b\" }\n");
        assert!(!remove_dependency(text, "dependencies", "zzz").1);
    }

    #[test]
    fn the_seed_goes_under_resolver() {
        assert_eq!(set_seed("", "k"), "[resolver]\nseed = \"k\"\n");
        let text = "[resolver]\nmin-release-age = \"3d\"\n";

        assert_eq!(
            set_seed(text, "k"),
            "[resolver]\nseed = \"k\"\nmin-release-age = \"3d\"\n"
        );
        assert_eq!(
            set_seed("[resolver]\nseed = \"old\"\n", "new"),
            "[resolver]\nseed = \"new\"\n"
        );
    }
}
