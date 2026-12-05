//! The standard library declarations a program's own code uses, from what checking resolved.
//!
//! [`Compiler::ide_stdlib_references`] answers from the references the analysis recorded in
//! files outside the library (`IdeFacts::outside`): each name in such a file goes through
//! [`Compiler::ide_definition_in_sources`], the lookup go-to-definition uses, so an overloaded
//! call reports the overload it chose, a polymorphic procedure its header, and a field or enum
//! value its declaration. A declaration in a file of the library becomes one
//! [`StdlibReference`]; the rest are dropped.
use std::path::{Path, PathBuf};

use crate::fxhash::{HashMap, HashSet};
use crate::sema::scope::{EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, Value};
use crate::source::{FileId, Span};
use crate::types::TypeKind;

/// A use, in a program's own code, of a declaration in the standard library.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StdlibReference {
    /// The library module the declaration belongs to, as its folder under the library
    /// (`Basic`, `Math`, `Android/Toolchain`).
    pub module: String,
    /// The declaration's name; a struct field or enum value is `Owner.member`.
    pub name: String,
    /// `procedure`, `struct`, `union`, `enum`, `type`, `constant`, `variable`, `field`,
    /// `enum value` or `module`.
    pub kind: &'static str,
    /// The declaration's file, relative to the library, and its line.
    pub declared: (String, u32),
    /// The use's file, line and column (both from 1).
    pub used: (PathBuf, u32, u32),
    /// For a procedure called at the use: the parameters the call passed an argument for, in
    /// order; the rest took their defaults. `None` for anything that is not a direct call.
    pub passed: Option<Vec<String>>,
}

impl crate::ide::IdeFacts {
    /// The parameters the call at `span` passed an argument for, when it was recorded.
    pub fn passed_params(&self, span: Span) -> Option<&[String]> {
        self.passed.contributions(&span).next().map(Vec::as_slice)
    }

    /// Every call span with its passed parameters recorded.
    pub fn passed_sites(&self) -> impl Iterator<Item = Span> + '_ {
        self.passed.keys().copied()
    }

    /// Records that the running owner's call at `span` passed arguments for `names`.
    pub(crate) fn note_passed(&mut self, span: Span, names: Vec<String>) {
        self.passed.record(self.owner, span, names, |_, _| {});
    }
}

/// One declaration of a library file, for naming what a definition span belongs to.
struct Declared {
    span: Span,
    name: String,
    kind: &'static str,
}

impl Compiler {
    /// Every use in recorded files of a declaration in a file under `stdlib`, sorted and
    /// without duplicates. Empty when nothing is recorded.
    pub fn ide_stdlib_references(&mut self, stdlib: &Path) -> Vec<StdlibReference> {
        let stdlib = self.src.fs.canonical(stdlib);
        let mut positions: Vec<(FileId, u32)> = Vec::new();

        if let Some(ide) = self.ed.facts() {
            let mut seen: HashSet<(FileId, u32)> = HashSet::default();
            let refs = ide.refs.iter().filter(|r| !r.decl).map(|r| r.span);
            let members = ide.member_uses.iter().map(|(u, _)| *u);

            for span in refs.chain(members) {
                if seen.insert((span.file, span.start)) {
                    positions.push((span.file, span.start));
                }
            }
        }

        positions.sort_unstable_by_key(|(file, start)| (file.0, *start));

        let mut found: Vec<((FileId, u32), Span)> = Vec::new();

        for (file, start) in positions {
            if !self.ide_wants(file) {
                continue;
            }

            for decl in self.ide_definition_in_sources(file, start) {
                if self.in_stdlib(decl.file, &stdlib) {
                    found.push(((file, start), decl));
                }
            }
        }

        let calls = self.passed_calls();
        let files: HashSet<FileId> = found.iter().map(|(_, d)| d.file).collect();
        let declared = self.stdlib_declarations(&files);
        let modules = self.stdlib_modules(&stdlib);
        let mut out: Vec<StdlibReference> = Vec::new();

        for ((file, start), decl) in found {
            let Some(path) = self
                .src
                .sources
                .try_get(file)
                .and_then(|f| f.path.as_file())
            else {
                continue;
            };
            let used_path = path.to_path_buf();
            let Some((name, kind)) = self.stdlib_name(decl, declared.get(&decl.file)) else {
                continue;
            };
            let Some(module) = modules.get(&decl.file) else {
                continue;
            };
            let relative = self
                .src
                .sources
                .get(decl.file)
                .path
                .to_path()
                .strip_prefix(&stdlib)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let line = self.src.sources.get(decl.file).line_col(decl.start).0;
            let (use_line, use_col) = self.src.sources.get(file).line_col(start);
            let passed = if kind == "procedure" {
                self.passed_at(&calls, file, start)
            } else {
                None
            };

            out.push(StdlibReference {
                module: module.clone(),
                name,
                kind,
                declared: (relative, line),
                used: (used_path, use_line, use_col),
                passed,
            });
        }

        out.sort();
        out.dedup();
        out
    }

    /// Every call with the parameters it passed, as (call span, names), sorted by start.
    fn passed_calls(&self) -> Vec<(Span, Vec<String>)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let mut calls: Vec<(Span, Vec<String>)> = ide
            .passed_sites()
            .filter_map(|s| ide.passed_params(s).map(|names| (s, names.to_vec())))
            .collect();

        calls.sort_by_key(|(s, _)| (s.file.0, s.start, s.end));
        calls
    }

    /// The parameters passed by the innermost call whose callee is written at `start`: the call
    /// begins there, or after a module path (`M.name(`).
    fn passed_at(
        &self,
        calls: &[(Span, Vec<String>)],
        file: FileId,
        start: u32,
    ) -> Option<Vec<String>> {
        calls
            .iter()
            .filter(|(s, _)| s.file == file && s.start <= start && start < s.end)
            .filter(|(s, _)| {
                let before =
                    self.src
                        .sources
                        .snippet(Span::new(file, s.start as usize, start as usize));

                before
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c.is_whitespace())
            })
            .min_by_key(|(s, _)| s.end - s.start)
            .map(|(_, names)| names.clone())
    }

    fn in_stdlib(&self, file: FileId, stdlib: &Path) -> bool {
        self.src
            .sources
            .try_get(file)
            .and_then(|f| f.path.as_file())
            .is_some_and(|p| p.starts_with(stdlib) || self.src.fs.canonical(p).starts_with(stdlib))
    }

    /// The library module of each file of the library that a module owns: its folder under the
    /// library, taken from the module's entry file.
    fn stdlib_modules(&self, stdlib: &Path) -> HashMap<FileId, String> {
        let mut out = HashMap::default();

        for module in &self.ns.modules {
            let Some(&entry) = module.files.first() else {
                continue;
            };
            let Some(entry_path) = self
                .src
                .sources
                .try_get(entry)
                .and_then(|f| f.path.as_file())
            else {
                continue;
            };
            let entry_path = self.src.fs.canonical(entry_path);
            let Ok(relative) = entry_path.strip_prefix(stdlib) else {
                continue;
            };
            let Some(folder) = relative.parent() else {
                continue;
            };
            let name = folder.to_string_lossy().replace('\\', "/");
            let name = if name.is_empty() {
                "prelude".to_string()
            } else {
                name
            };

            for &file in &module.files {
                out.entry(file).or_insert_with(|| name.clone());
            }
        }

        out
    }

    /// The named declarations (not locals) of the given files, by file, in no order.
    fn stdlib_declarations(&self, files: &HashSet<FileId>) -> HashMap<FileId, Vec<Declared>> {
        let mut out: HashMap<FileId, Vec<Declared>> = HashMap::default();

        for e in &self.ns.entities {
            if e.span == Span::NONE || !files.contains(&e.span.file) {
                continue;
            }

            let kind = match (&e.kind, &e.state) {
                (
                    EntityKind::Local {
                        ..
                    }
                    | EntityKind::Placeholder,
                    _,
                ) => continue,
                (EntityKind::Import(_), _) => "module",
                (
                    EntityKind::EnumMember {
                        ..
                    },
                    _,
                ) => "enum value",
                (_, EntityState::Done(resolved)) => self.resolved_kind(resolved),
                _ => "constant",
            };

            out.entry(e.span.file).or_default().push(Declared {
                span: e.span,
                name: e.name.to_string(),
                kind,
            });
        }

        out
    }

    fn resolved_kind(&self, resolved: &Resolved) -> &'static str {
        match resolved {
            Resolved::Proc(_) | Resolved::ProcSet(_) => "procedure",
            Resolved::Global {
                ..
            } => "variable",
            Resolved::Module(_) => "module",
            Resolved::PolyStruct(_) => "struct",
            Resolved::Library(_) => "constant",
            Resolved::Const {
                value: Value::Type(ty),
                ..
            } => match self.ty.types.kind(*ty) {
                TypeKind::Struct(s) if self.ty.types.struct_info(*s).is_union => "union",
                TypeKind::Struct(_) => "struct",
                TypeKind::Enum(_) => "enum",
                _ => "type",
            },
            Resolved::Const {
                value: Value::Proc(_),
                ..
            } => "procedure",
            Resolved::Const {
                ..
            } => "constant",
        }
    }

    /// The qualified name and kind of what the definition span `decl` names: a declaration of
    /// the file whose name it is, else a field or enum value. The structs and enums around it
    /// qualify the name (`Owner.member`).
    fn stdlib_name(
        &self,
        decl: Span,
        in_file: Option<&Vec<Declared>>,
    ) -> Option<(String, &'static str)> {
        let word = self.src.sources.snippet(decl).to_string();

        // The start of a module's entry file: a name that is a module, not a declaration.
        if word.is_empty() {
            return None;
        }

        let own = in_file.and_then(|all| {
            all.iter().find(|d| {
                let operator = d.name.starts_with("operator")
                    && d.name
                        == word
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .collect::<String>();

                (d.name == word || operator)
                    && d.span.start <= decl.start
                    && decl.end <= d.span.end
                    && (operator
                        || self
                            .ide_narrow_decls(vec![(d.span, d.name.clone())])
                            .first()
                            .is_some_and(|narrowed| *narrowed == decl))
            })
        });
        let types = &self.ty.types;
        let structs = types
            .structs
            .iter()
            .filter(|i| i.poly_parent.is_none())
            .map(|i| (i.span, i.name, false));
        let enums = types
            .enums
            .iter()
            .filter(|i| i.loose_of.is_none())
            .map(|i| (i.span, i.name, true));
        let mut around: Vec<(Span, String, bool)> = structs
            .chain(enums)
            .filter(|(span, name, _)| {
                span.file == decl.file
                    && span.start < decl.start
                    && decl.end <= span.end
                    && name.as_str() != "anonymous"
            })
            .map(|(span, name, is_enum)| (span, name.to_string(), is_enum))
            .collect();

        around.sort_by_key(|(span, ..)| std::cmp::Reverse(span.end - span.start));
        around.dedup_by(|a, b| a.0 == b.0);

        let kind = match own {
            Some(d) => d.kind,
            None if around.last().is_some_and(|(_, _, is_enum)| *is_enum) => "enum value",
            None => "field",
        };
        let mut parts: Vec<&str> = around.iter().map(|(_, name, _)| name.as_str()).collect();

        // An operator is named as the library index names it: `operator+`, whatever blank was written.
        let word: String = if word.starts_with("operator") {
            word.chars().filter(|c| !c.is_whitespace()).collect()
        } else {
            word
        };

        parts.push(&word);
        Some((parts.join("."), kind))
    }
}

/// `references` as JSON lines, one per use.
pub fn references_json_lines(references: &[StdlibReference]) -> String {
    let mut out = String::new();

    for r in references {
        out.push_str(&format!(
            "{{\"module\":{},\"name\":{},\"kind\":{},\"declared\":{{\"file\":{},\"line\":{}}},\"used\":{{\"file\":{},\"line\":{},\"column\":{}}}{}}}\n",
            json_string(&r.module),
            json_string(&r.name),
            json_string(r.kind),
            json_string(&r.declared.0),
            r.declared.1,
            json_string(&r.used.0.to_string_lossy()),
            r.used.1,
            r.used.2,
            passed_json(r.passed.as_deref()),
        ));
    }

    out
}

fn passed_json(passed: Option<&[String]>) -> String {
    match passed {
        None => String::new(),
        Some(names) => {
            let list: Vec<String> = names.iter().map(|n| json_string(n)).collect();

            format!(",\"passed\":[{}]", list.join(","))
        }
    }
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);

    out.push('"');

    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }

    out.push('"');
    out
}
