//! Headers a project writes when it is configured, written for the generator and the build with nothing configured.

use std::path::{Component, Path};

/// Writes the header `name` of the source in `tree` from `<name>.in`, as the project's configure step does when no
/// option is on: `#cmakedefine X` leaves `X` undefined and `#cmakedefine01 X` makes it 0. `CMake`'s variables of the
/// project's version (`@PROJECT_VERSION_MAJOR@`) take theirs from `version`. A template that wants any other value
/// is an error, since there is none to give.
///
/// ```ignore
/// write("include/x/config.h", "1.2.0", tree)?;
/// ```
pub(super) fn write(name: &str, version: &str, tree: &Path) -> Result<(), String> {
    if !Path::new(name)
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("`{name}` is not a path inside the source"));
    }

    let template = format!("{name}.in");
    let read =
        std::fs::read_to_string(tree.join(&template)).map_err(|e| format!("{template}: {e}"))?;
    let mut text = String::new();

    for (number, line) in read.lines().enumerate() {
        let line = &versioned(line, version);

        if let Some(variable) = wanted(line) {
            return Err(format!(
                "{template}: line {} wants a value for `{variable}`",
                number + 1
            ));
        }

        text.push_str(&unset(line).unwrap_or_else(|| line.clone()));
        text.push('\n');
    }

    std::fs::write(tree.join(name), text).map_err(|e| format!("{name}: {e}"))
}

/// `line` with the variables `CMake` sets from a project's version.
fn versioned(line: &str, version: &str) -> String {
    let mut parts = version.split('.');
    let mut line = line.replace("@PROJECT_VERSION@", version);

    for name in ["MAJOR", "MINOR", "PATCH"] {
        if let Some(part) = parts.next() {
            line = line.replace(&format!("@PROJECT_VERSION_{name}@"), part);
        }
    }

    line
}

/// What a `#cmakedefine` line is with its option off.
fn unset(line: &str) -> Option<String> {
    let directive = line.trim_start().strip_prefix('#')?.trim_start();
    let mut words = directive.split_whitespace();
    let (kind, name) = (words.next()?, words.next()?);

    match kind {
        "cmakedefine" => Some(format!("/* #undef {name} */")),
        "cmakedefine01" => Some(format!("#define {name} 0")),
        _ => None,
    }
}

/// The first `@NAME@` of `line`, which only a configure step can fill.
fn wanted(line: &str) -> Option<&str> {
    line.match_indices('@').find_map(|(start, _)| {
        let rest = &line[start + 1..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;

        (end > 0 && rest[end..].starts_with('@')).then(|| &line[start..start + end + 2])
    })
}

#[cfg(test)]
mod tests {
    use test_support::TempDir;

    use super::write;

    fn written(template: &str) -> Result<String, String> {
        let dir = TempDir::new("recipe-configured");

        dir.write("a/config.h.in", template);
        write("a/config.h", "4.8.1", dir.path())?;

        Ok(std::fs::read_to_string(dir.path().join("a/config.h")).unwrap())
    }

    #[test]
    fn the_header_is_the_template_with_nothing_configured() {
        let template =
            "#pragma once\n#cmakedefine WIDE 1\n  #  cmakedefine01 FAST\n#define NAME \"a@b.c\"\n";

        assert_eq!(
            written(template).unwrap(),
            "#pragma once\n/* #undef WIDE */\n#define FAST 0\n#define NAME \"a@b.c\"\n"
        );
    }

    #[test]
    fn a_template_that_wants_a_value_is_an_error_saying_which() {
        let error = written("#define VERSION @VERSION_MAJOR@\n").unwrap_err();

        assert!(
            error.contains("a/config.h.in: line 1 wants a value for `@VERSION_MAJOR@`"),
            "{error}"
        );
    }

    #[test]
    fn the_projects_version_is_the_recipes() {
        let template = "#define V @PROJECT_VERSION_MAJOR@.@PROJECT_VERSION_MINOR@.@PROJECT_VERSION_PATCH@ \"@PROJECT_VERSION@\"\n";

        assert_eq!(written(template).unwrap(), "#define V 4.8.1 \"4.8.1\"\n");
    }

    #[test]
    fn the_header_is_inside_the_source() {
        let error = write("../config.h", "1.0", std::path::Path::new(".")).unwrap_err();

        assert!(error.contains("not a path inside the source"), "{error}");
    }
}
