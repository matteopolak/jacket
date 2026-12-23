//! What a shared library exports when its recipe names prefixes (`build.exports`): the same names
//! on every system, read from the compiled objects.
use std::collections::BTreeMap;
use std::path::PathBuf;

use object::{Object, ObjectSymbol, SymbolKind, SymbolScope};

use super::{Resolved, System};

/// The names to export, each with whether it is data: what `objects` define that starts with a
/// prefix of the recipe's, and everything `own` defines. A prefix that matches nothing is an error.
pub(super) fn names(
    resolved: &Resolved,
    objects: &[PathBuf],
    own: &[PathBuf],
) -> Result<BTreeMap<String, bool>, String> {
    let prefixes = &resolved.build.exports;
    let wrappers = resolved.bindings.wrapper_prefix.as_str();
    let mut matched = vec![false; prefixes.len()];
    let mut found = BTreeMap::new();

    for path in objects {
        let failed = |e: String| format!("{}: {e}", path.display());
        let bytes = std::fs::read(path).map_err(|e| failed(e.to_string()))?;
        let file = object::File::parse(&*bytes).map_err(|e| failed(e.to_string()))?;
        let coff = file.format() == object::BinaryFormat::Coff;
        let mach = file.format() == object::BinaryFormat::MachO;

        for symbol in file.symbols() {
            // ELF and Mach-O say which symbols stay inside the library; COFF has no such thing.
            let hidden = !coff && symbol.scope() == SymbolScope::Linkage;

            if !symbol.is_global() || symbol.is_undefined() || hidden {
                continue;
            }

            let Ok(name) = symbol.name() else {
                continue;
            };
            // Mach-O writes a `_` before every C name.
            let name = if mach {
                name.strip_prefix('_').unwrap_or(name)
            } else {
                name
            };
            let mut wanted =
                own.contains(path) || (!wrappers.is_empty() && name.starts_with(wrappers));

            for (prefix, seen) in prefixes.iter().zip(&mut matched) {
                if name.starts_with(prefix.as_str()) {
                    *seen = true;
                    wanted = true;
                }
            }

            if wanted {
                found.insert(name.to_string(), symbol.kind() == SymbolKind::Data);
            }
        }
    }

    match prefixes.iter().zip(matched).find(|(_, seen)| !seen) {
        Some((prefix, _)) => Err(format!(
            "the {} recipe exports `{prefix}`, but {} {} defines no symbol that starts with it",
            resolved.name, resolved.name, resolved.version
        )),
        None => Ok(found),
    }
}

/// The file the linker of `system` reads `names` from.
pub(super) fn list(system: System, names: &BTreeMap<String, bool>) -> String {
    match system {
        System::Windows => names
            .iter()
            .fold("EXPORTS\n".to_string(), |text, (name, data)| {
                let data = if *data {
                    " DATA"
                } else {
                    ""
                };

                format!("{text}    {name}{data}\n")
            }),
        System::Macos => names.keys().map(|name| format!("_{name}\n")).collect(),
        _ => {
            let listed: String = names.keys().map(|name| format!("    {name};\n")).collect();

            format!("{{\n  global:\n{listed}  local:\n    *;\n}};\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_linker_reads_the_same_names() {
        let names = BTreeMap::from([("x_run".to_string(), false), ("x_table".to_string(), true)]);

        assert_eq!(
            list(System::Windows, &names),
            "EXPORTS\n    x_run\n    x_table DATA\n"
        );
        assert_eq!(list(System::Macos, &names), "_x_run\n_x_table\n");
        assert_eq!(
            list(System::Linux, &names),
            "{\n  global:\n    x_run;\n    x_table;\n  local:\n    *;\n};\n"
        );
    }
}
