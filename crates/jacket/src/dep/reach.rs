//! Which bindings a project's programs import, so `jacket dep sync` fetches no others.
//!
//! Every `#import` and `#load` is followed from the starting files, whatever `#if` it is under (a
//! binding imported for another system is fetched too), except the branch of a module parameter
//! that no import turns on.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use jaic::lexer::{P, Tok, Token, lex};
use jaic::source::FileId;

/// What an `#import` of a binding starts with.
const PREFIX: &str = "Extensions/Bindings/";

/// What the walk from the starting files found.
pub(super) struct Reached {
    /// The `<Name>`s of the `Extensions/Bindings/<Name>` imports, each with the files that import it.
    pub bindings: BTreeMap<String, Vec<PathBuf>>,
    /// A starting file, or a file one loads, adds a file to the build whose path only the
    /// compiler can work out.
    pub unfollowed: bool,
}

/// The bindings reached from `files`. A module is looked up in the `modules` folder beside the
/// importing file, then in `import_dirs`. The files a build script adds with `add_build_file`
/// are followed as its `#load`s are.
///
/// Every `#if` branch is followed but one: `#if NAME {`, where `NAME` is a parameter of the
/// module that is `false` by default and that no import passes anything else.
pub(super) fn bindings(files: &[PathBuf], import_dirs: &[PathBuf]) -> Reached {
    let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut unfollowed = false;
    let mut seen = BTreeSet::new();
    // The files still to read, and whether each is the program's own rather than a module's.
    let mut left: Vec<(PathBuf, Parameters, bool)> = files
        .iter()
        .map(|file| (file.clone(), Parameters::Off(BTreeSet::new()), true))
        .collect();

    for at in 0.. {
        let Some((file, parameters, own)) = left.get(at).cloned() else {
            break;
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let off = match parameters {
            Parameters::Off(off) => off,
            Parameters::Passed(on) => &off_by_default(&text) - &on,
        };

        if !seen.insert((file.clone(), off.clone())) {
            continue;
        }

        let folder = file.parent().unwrap_or(Path::new("."));
        let inherited = || Parameters::Off(off.clone());

        for target in targets(&text, &off) {
            match target {
                Target::Load(path) => left.push((folder.join(path), inherited(), own)),
                Target::Added(path) if own => {
                    match path
                        .map(|path| folder.join(path))
                        .filter(|path| path.is_file())
                    {
                        Some(path) => left.push((path, inherited(), own)),
                        None => unfollowed = true,
                    }
                }
                // A module's metaprogram adds to the programs it makes, not to this one.
                Target::Added(_) => {}
                Target::Dir(path) => {
                    let module = folder.join(path).join("module.jai");

                    left.push((module, Parameters::Passed(BTreeSet::new()), false));
                }
                Target::Module(name, on) => {
                    if let Some(rest) = name.strip_prefix(PREFIX) {
                        // A recipe's second module (`Vulkan/No_Prototypes`) is the same library.
                        if let Some(library) = rest.split('/').next() {
                            found
                                .entry(library.to_string())
                                .or_default()
                                .push(file.clone());
                        }

                        continue;
                    }

                    let dirs =
                        std::iter::once(folder.join("modules")).chain(import_dirs.iter().cloned());

                    left.extend(
                        find(&name, dirs).map(|file| (file, Parameters::Passed(on), false)),
                    );
                }
            }
        }
    }

    Reached {
        bindings: found,
        unfollowed,
    }
}

/// The shipped recipes whose module `files` import and that is in none of `folders`, in the layout of
/// `jacket dep fill --out`.
pub fn not_built(
    files: &[PathBuf],
    stdlib: &Path,
    folders: &[PathBuf],
) -> Result<Vec<crate::recipe::Recipe>, String> {
    let imported = bindings(files, &[stdlib.to_path_buf()]).bindings;
    let mut recipes = crate::recipe::Recipe::all()?;

    recipes.retain(|recipe| {
        let import = recipe.import();

        import
            .strip_prefix(PREFIX)
            .is_some_and(|module| imported.contains_key(module))
            && !folders
                .iter()
                .any(|dir| dir.join(&import).join("module.jai").is_file())
    });
    Ok(recipes)
}

/// What a file is read with.
#[derive(Clone)]
enum Parameters {
    /// A module's own file: the parameters its import turns on.
    Passed(BTreeSet<String>),
    /// A file that a module loads: the module's parameters that are off.
    Off(BTreeSet<String>),
}

/// The standard library a build of the project at `project` reads: `JAIC_STDLIB`, else the
/// project's own `stdlib/`, else the one the jaic beside jacket reports.
pub(super) fn stdlib(project: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = jacket_config::env::STDLIB.non_empty() {
        return std::path::absolute(dir).map_err(|e| e.to_string());
    }

    let own = project.join("stdlib");

    if own.join("Preload.jai").is_file() {
        return Ok(own);
    }

    let jaic = jacket_config::tools::locate("jaic")
        .ok_or("`jaic` is not beside `jacket`, so the standard library cannot be found: reinstall jacket, or set JAIC_STDLIB")?;
    let output = std::process::Command::new(&jaic)
        .arg("-print_stdlib")
        .output()
        .map_err(|e| format!("could not start `{}`: {e}", jaic.display()))?;
    let dir = String::from_utf8_lossy(&output.stdout).trim().to_string();

    if !output.status.success() || dir.is_empty() {
        return Err(format!(
            "`{} -print_stdlib` found no standard library",
            jaic.display()
        ));
    }

    Ok(PathBuf::from(dir))
}

/// The file of the module `name` in the first of `dirs` that has it.
fn find(name: &str, dirs: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    for dir in dirs {
        for file in [
            dir.join(name).join("module.jai"),
            dir.join(format!("{name}.jai")),
        ] {
            if file.is_file() {
                return Some(file);
            }
        }
    }

    None
}

#[derive(Debug, PartialEq)]
enum Target {
    /// `#import "Name"`, with the module parameters it turns on.
    Module(String, BTreeSet<String>),
    /// `#import,dir "path"`.
    Dir(String),
    /// `#load "path"` or `#import,file "path"`.
    Load(String),
    /// `add_build_file("path", ...)`; `None` when the path is not written out.
    Added(Option<String>),
}

/// The pieces between the commas of the parentheses that start `tokens`; none when they do not.
fn arguments(tokens: &[Token]) -> Vec<&[Token]> {
    let mut found = Vec::new();

    if !matches!(tokens.first().map(|t| t.tok), Some(Tok::Punct(P::LParen))) {
        return found;
    }

    let mut depth = 0usize;
    let mut start = 1;

    for (at, token) in tokens.iter().enumerate() {
        match token.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace) => depth += 1,
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth = depth.saturating_sub(1),
            _ => {}
        }

        let comma = depth == 1 && matches!(token.tok, Tok::Punct(P::Comma));

        if depth == 0 || comma {
            if at > start {
                found.push(&tokens[start..at]);
            }

            start = at + 1;
        }

        if depth == 0 {
            break;
        }
    }

    found
}

fn word(token: &Token) -> Option<&str> {
    match token.tok {
        Tok::Ident(word) => Some(word.as_str()),
        _ => None,
    }
}

/// The names of the pieces of `arguments` whose value is (`is_false`) or is not `false`.
fn named(arguments: &[&[Token]], is_false: bool) -> BTreeSet<String> {
    arguments
        .iter()
        .filter(|piece| (piece.last().and_then(word) == Some("false")) == is_false)
        .filter_map(|piece| piece.first().and_then(word).map(str::to_string))
        .collect()
}

/// The module parameters of `text` that are `false` unless an import says otherwise.
fn off_by_default(text: &str) -> BTreeSet<String> {
    let Ok(list) = lex(FileId(0), text) else {
        return BTreeSet::new();
    };
    let (tokens, _) = list.into_parts();

    tokens
        .iter()
        .position(|t| t.tok.directive() == Some("module_parameters"))
        .map_or_else(BTreeSet::new, |at| {
            named(&arguments(&tokens[at + 1..]), true)
        })
}

/// How many tokens the block that starts `tokens` has, its braces included.
fn block(tokens: &[Token]) -> usize {
    let mut depth = 0usize;

    for (at, token) in tokens.iter().enumerate() {
        match token.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => depth += 1,
            Tok::Punct(P::RBrace) => {
                depth = depth.saturating_sub(1);

                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }

    tokens.len()
}

/// What `text` imports and loads, but for the blocks of the parameters in `off`. Text that does
/// not lex has nothing: the build reports it.
fn targets(text: &str, off: &BTreeSet<String>) -> Vec<Target> {
    let Ok(list) = lex(FileId(0), text) else {
        return Vec::new();
    };
    let (tokens, literals) = list.into_parts();
    let mut found = Vec::new();
    // The end of the last block of a parameter that is off.
    let mut skip = 0;

    for (at, token) in tokens.iter().enumerate() {
        if at < skip {
            continue;
        }

        let rest = &tokens[at + 1..];

        if token.tok.directive() == Some("if")
            && let [name, open, ..] = rest
            && word(name).is_some_and(|name| off.contains(name))
            && matches!(open.tok, Tok::Punct(P::LBrace))
        {
            skip = at + 2 + block(&rest[1..]);
            continue;
        }

        if word(token) == Some("add_build_file")
            && let [open, path, ..] = rest
            && matches!(open.tok, Tok::Punct(P::LParen))
        {
            let written = match path.tok {
                Tok::Str(value)
                    if matches!(
                        rest.get(2).map(|t| t.tok),
                        Some(Tok::Punct(P::Comma | P::RParen))
                    ) =>
                {
                    Some(String::from_utf8_lossy(literals.str(value)).into_owned())
                }
                _ => None,
            };

            found.push(Target::Added(written));

            continue;
        }

        let Some(directive @ ("import" | "load")) = token.tok.directive() else {
            continue;
        };
        let modifier = match rest {
            [comma, next, ..] if matches!(comma.tok, Tok::Punct(P::Comma)) => {
                word(next).map(str::to_string)
            }
            _ => None,
        };
        let skipped = if modifier.is_some() {
            2
        } else {
            0
        };
        let Some(Tok::Str(value)) = rest.get(skipped).map(|t| t.tok) else {
            continue;
        };
        let value = String::from_utf8_lossy(literals.str(value)).into_owned();

        found.push(match (directive, modifier.as_deref()) {
            ("load", _) | (_, Some("file")) => Target::Load(value),
            (_, Some("dir")) => Target::Dir(value),
            (_, None) => {
                let passed = arguments(&rest[skipped + 1..]);

                Target::Module(value, named(&passed, false))
            }
            _ => continue,
        });
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_under_a_binding_is_the_same_library() {
        let dir = test_support::TempDir::new("reach-nested");
        let main = dir.path().join("main.jai");

        std::fs::write(
            &main,
            "#import \"Extensions/Bindings/Vulkan/No_Prototypes\";\n",
        )
        .unwrap();

        assert_eq!(
            bindings(std::slice::from_ref(&main), &[]).bindings,
            BTreeMap::from([("Vulkan".to_string(), vec![main])])
        );
    }

    /// A module that loads a backend only when its parameter asks, as `Extensions/Audio` does.
    #[test]
    fn a_branch_of_a_module_parameter_no_import_turns_on_is_not_followed() {
        let dir = test_support::TempDir::new("reach-parameters");
        let write = |path: &str, text: &str| {
            let file = dir.path().join(path);

            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();

            file
        };

        write(
            "modules/Player/module.jai",
            "#load \"device.jai\";\n#module_parameters(OTHER := false, LOUD: bool = false);\n",
        );
        write(
            "modules/Player/device.jai",
            "#if OS == .WASM { x :: .{1}; } else #if OTHER { #load \"other.jai\"; } else { #load \"native.jai\"; }\n",
        );
        write(
            "modules/Player/other.jai",
            "#import \"Extensions/Bindings/Other\";\n",
        );
        write(
            "modules/Player/native.jai",
            "#import \"Extensions/Bindings/Native\";\n",
        );
        let found = |main: &str| {
            let file = write("main.jai", main);

            bindings(&[file], &[])
                .bindings
                .into_keys()
                .collect::<Vec<_>>()
        };

        assert_eq!(found("#import \"Player\";\n"), ["Native"]);
        assert_eq!(
            found("#import \"Extensions/Bindings/Native/No_Prototypes\";\n"),
            ["Native"]
        );
        assert_eq!(found("#import \"Player\"(LOUD = true);\n"), ["Native"]);
        assert_eq!(found("#import \"Player\"(OTHER = false);\n"), ["Native"]);

        // What is not written as `false` could be on.
        for on in ["true", "WANTED"] {
            assert_eq!(
                found(&format!("#import \"Player\"(OTHER = {on});\n")),
                ["Native", "Other"],
                "{on}"
            );
        }

        // One import that asks is enough.
        assert_eq!(
            found("#import \"Player\";\nA :: #import \"Player\"(OTHER = true);\n"),
            ["Native", "Other"]
        );
    }

    #[test]
    fn imports_and_loads_are_read_and_comments_and_strings_are_not() {
        let text = r##"
A :: #import "Basic";
#import,dir "lib/x";
#import,file "one.jai";
#load "two.jai";
// #import "Commented";
s := "#import \"Quoted\"";
"##;

        assert_eq!(
            targets(text, &BTreeSet::new()),
            [
                Target::Module("Basic".into(), BTreeSet::new()),
                Target::Dir("lib/x".into()),
                Target::Load("one.jai".into()),
                Target::Load("two.jai".into()),
            ]
        );
    }
}
