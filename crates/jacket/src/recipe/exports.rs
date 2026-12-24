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

        for symbol in file.symbols() {
            // ELF and Mach-O say which symbols stay inside the library; COFF has no such thing.
            let hidden = !coff && symbol.scope() == SymbolScope::Linkage;

            if !symbol.is_global() || symbol.is_undefined() || hidden {
                continue;
            }

            let Ok(name) = symbol.name() else {
                continue;
            };
            let name = written(file.format(), name);
            // `jai_byvalue_` is the generator's wrapper of a function that passes a SIMD vector.
            let mut wanted = own.contains(path)
                || name.starts_with("jai_byvalue_")
                || (!wrappers.is_empty() && name.starts_with(wrappers));

            for (prefix, seen) in prefixes.iter().zip(&mut matched) {
                if outermost(name).starts_with(prefix.as_str()) {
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

/// `symbol` as the compiler names it: Mach-O writes a `_` before every name.
fn written(format: object::BinaryFormat, symbol: &str) -> &str {
    if format == object::BinaryFormat::MachO {
        symbol.strip_prefix('_').unwrap_or(symbol)
    } else {
        symbol
    }
}

/// The name a prefix is compared with. A C symbol's is the symbol. That of a C++ function or
/// variable is the first part of its qualified name: `Small` for `Small::run()`, a method of the
/// class or a function of the namespace. What the compiler makes by itself (tables, templates and
/// what is inside a function) has none.
fn outermost(symbol: &str) -> &str {
    if let Some(mangled) = symbol.strip_prefix("_Z") {
        let name = mangled.strip_prefix('N').map_or(mangled, |nested| {
            nested.trim_start_matches(['r', 'V', 'K', 'R', 'O'])
        });
        let digits = name.len() - name.trim_start_matches(|c: char| c.is_ascii_digit()).len();

        return name[..digits]
            .parse::<usize>()
            .ok()
            .and_then(|length| name.get(digits..digits.checked_add(length)?))
            .unwrap_or_default();
    }

    let Some(mangled) = symbol.strip_prefix('?') else {
        return symbol;
    };
    // `??0Small@@` and `??1Small@@` are the constructor and the destructor, `??H` and the like
    // operators.
    let qualified = match mangled.strip_prefix('?') {
        Some(special) => special
            .strip_prefix(|c: char| c.is_ascii_alphanumeric())
            .unwrap_or_default(),
        None => mangled,
    };
    let Some((qualified, _)) = qualified.split_once("@@") else {
        return "";
    };
    let outer = qualified.rsplit('@').next().unwrap_or_default();

    if qualified.contains('?') || outer.starts_with(|c: char| c.is_ascii_digit()) {
        return "";
    }

    outer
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
    fn a_cpp_symbol_is_known_by_the_first_part_of_its_name() {
        for (symbol, name) in [
            ("small_run", "small_run"),
            // small_run(int), Small::run() const, Small::Small(), Outer::Small::run().
            ("_Z9small_runi", "small_run"),
            ("_ZNK5Small3runEv", "Small"),
            ("_ZN5SmallC1Ev", "Small"),
            ("_ZN5Outer5Small3runEv", "Outer"),
            ("?small_run@@YAHH@Z", "small_run"),
            ("?run@Small@@QEBAHXZ", "Small"),
            ("??0Small@@QEAA@XZ", "Small"),
            ("?run@Small@Outer@@QEAAHXZ", "Outer"),
            // The table of a class, std's own, a string, a template and a function's static.
            ("_ZTV5Small", ""),
            ("_ZNSt6vectorIiSaIiEED1Ev", ""),
            ("??_7Small@@6B@", ""),
            ("??_C@_05CJBACGMB@hello@", ""),
            ("??$run@H@Small@@QEAAHXZ", ""),
            ("?count@?1??run@Small@@QEAAHXZ@4HA", ""),
            ("_Z99small", ""),
        ] {
            assert_eq!(outermost(symbol), name, "{symbol}");
        }
    }

    #[test]
    fn a_mach_o_symbol_has_one_more_underscore() {
        use object::BinaryFormat::{Elf, MachO};

        for (format, symbol, name) in [
            (MachO, "_small_run", "small_run"),
            (MachO, "__ZN5Small3runEv", "Small"),
            (MachO, "__ZTV5Small", ""),
            (Elf, "_ZN5Small3runEv", "Small"),
            (Elf, "_small_run", "_small_run"),
        ] {
            assert_eq!(outermost(written(format, symbol)), name, "{symbol}");
        }
    }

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
