//! Declarations of the program that a module it imports also exports.
//!
//! A program may not declare a name one of its own imports exports (in a scope other files see;
//! a `#scope_file` declaration may), unless both are procedures
//! whose parameters differ (an overload set). In a library the module's own declaration wins.
//! This sweep reports each such declaration of the program's own files, after
//! the program has settled, so it does not depend on the name being used.
use crate::diagnostics::Code;
use crate::sema::scope::{EntityId, Found, Resolved, ScopeId, ScopeKind, filter_name};
use crate::sema::{Compiler, Diagnostic, HashSet, ModuleId, Sym, Value, ast};
use crate::source::Span;
use crate::types::TypeId;

/// What a procedure declaration is told apart by.
type Parameters = (Vec<TypeId>, bool);

impl Compiler {
    /// Warn at each declaration of the program's own files that an import of the program also
    /// exports (see the module comment).
    pub(in crate::sema) fn reject_declarations_hiding_imports(&mut self) {
        let Some(main) = self.ns.main_module else {
            return;
        };
        let scopes: Vec<ScopeId> = (0..self.ns.scopes.len() as u32)
            .map(ScopeId)
            .filter(|&s| {
                let scope = self.scope(s);
                scope.module == main && matches!(scope.kind, ScopeKind::Module | ScopeKind::File)
            })
            .collect();

        for &scope in &scopes {
            // A declaration confined to its file (`#scope_file`) may share a name with an import:
            // the program's other files never see it.
            if self.scope(scope).kind == ScopeKind::File {
                continue;
            }

            let reaching: Vec<ScopeId> = if self.scope(scope).kind == ScopeKind::Module {
                scopes.clone()
            } else {
                scopes
                    .iter()
                    .copied()
                    .filter(|&s| s == scope || self.scope(s).kind == ScopeKind::Module)
                    .collect()
            };
            // Each module an unfiltered import names is asked once, however many files import it.
            let mut plain: HashSet<ModuleId> = HashSet::default();
            let mut imports: Vec<(ModuleId, ScopeId, usize)> = Vec::new();

            for &reached in &reaching {
                for (i, entry) in self.scope(reached).imports.iter().enumerate() {
                    let Some(module) = entry.module else {
                        continue;
                    };

                    if matches!(entry.filter, ast::UsingFilter::None) && !plain.insert(module) {
                        continue;
                    }

                    imports.push((module, reached, i));
                }
            }

            let mut names: Vec<(Sym, Vec<EntityId>)> = self
                .scope(scope)
                .names
                .iter()
                .map(|(&name, ids)| (name, ids.to_vec()))
                .collect();

            names.sort_by_key(|(name, _)| name.as_str());

            for (name, ids) in names {
                self.warn_if_imports_export(&imports, name, &ids);
            }
        }
    }

    fn warn_if_imports_export(
        &mut self,
        reaching: &[(ModuleId, ScopeId, usize)],
        name: Sym,
        ids: &[EntityId],
    ) {
        let own: Vec<EntityId> = ids
            .iter()
            .copied()
            .filter(|&id| {
                matches!(
                    self.entity(id).kind,
                    crate::sema::scope::EntityKind::Decl { .. }
                        | crate::sema::scope::EntityKind::Const { .. }
                ) && !self.is_module_root_stub(self.entity(id).span)
            })
            .collect();
        let Some(&first) = own.first() else {
            return;
        };
        let mut imported: Vec<(ModuleId, Sym)> = Vec::new();

        for &(module, scope, index) in reaching {
            let Some(target) = filter_name(Some(&self.scope(scope).imports[index].filter), name)
            else {
                continue;
            };

            if !imported.contains(&(module, target)) {
                imported.push((module, target));
            }
        }

        for (module, target) in imported {
            let Ok(Found::Entities(theirs)) = self.module_lookup(module, target) else {
                continue;
            };
            // `#poke_name M name;` adds the program's own declaration to the module's scope.
            let theirs: Vec<EntityId> = theirs
                .into_iter()
                .filter(|&id| {
                    let span = self.entity(id).span;

                    !own.iter()
                        .any(|&mine| self.is_same_declaration(self.entity(mine).span, span))
                })
                .collect();
            let Some(&their) = theirs.first() else {
                continue;
            };
            let procedures = own.iter().all(|&id| self.overloadable_entity(id))
                && theirs.iter().all(|&id| self.overloadable_entity(id));

            if procedures {
                let mine = self.parameter_lists(&own);
                let same = self
                    .parameter_lists(&theirs)
                    .iter()
                    .any(|signature| mine.contains(signature));

                if !same {
                    continue;
                }
            }

            self.report_hidden_import(first, their, module, name, procedures);

            return;
        }
    }

    fn report_hidden_import(
        &mut self,
        own: EntityId,
        their: EntityId,
        module: ModuleId,
        name: Sym,
        procedures: bool,
    ) {
        let at = self.entity(own).span;
        let their_span = self.entity(their).span;
        let module_name = self.ns.modules[module.0 as usize].name.clone();
        let message = if procedures {
            format!("`{name}` has the same parameters as the one `{module_name}` exports")
        } else {
            format!("`{name}` is also exported by `{module_name}`, which this program imports")
        };
        let d = Diagnostic::new(Code::HidesImport, at, message);
        let alias = if self.module_name(module).is_some() {
            "M"
        } else {
            "Imported"
        };
        let d: Diagnostic = d
            .with_label("this declaration is the one used")
            .with_note(their_span, "also declared here")
            .with_help(format!(
                "rename it, or import the module under a name (`{alias} :: #import \"{module_name}\";`) and write `{alias}.{name}` for the imported one"
            ));

        self.reject(d);
    }

    /// Is `span` in the empty `main` a tool adds to check a module as a program? The module's
    /// own files may declare a `main` of their own beside it.
    fn is_module_root_stub(&self, span: Span) -> bool {
        self.src.sources.try_get(span.file).is_some_and(|file| {
            file.path.is_virtual() && &*file.text == super::driver::MODULE_ROOT_STUB
        })
    }

    /// Do the spans stand at the same place of the same text? A file the program also imports
    /// as a module (a library's test program, which is compiled as the program and as a module
    /// of the library) is read twice, under two file ids.
    fn is_same_declaration(&self, a: Span, b: Span) -> bool {
        if a.file == b.file {
            return a == b;
        }

        let text = |span: Span| self.src.sources.try_get(span.file).map(|f| f.text.clone());

        a.start == b.start && a.end == b.end && text(a).is_some() && text(a) == text(b)
    }

    /// Is the entity a procedure, or an alias of one?
    fn overloadable_entity(&mut self, id: EntityId) -> bool {
        self.entity_is_overloadable(id)
            || matches!(
                self.resolve_entity(id),
                Ok(Resolved::Proc(_)
                    | Resolved::ProcSet(_)
                    | Resolved::Const {
                        value: Value::Proc(_),
                        ..
                    })
            )
    }

    /// The parameter types of the monomorphic procedures among `ids`.
    fn parameter_lists(&mut self, ids: &[EntityId]) -> Vec<Parameters> {
        let mut lists = Vec::new();

        for &id in ids {
            let procs = match self.resolve_entity(id) {
                Ok(Resolved::Proc(p)) => vec![p],
                Ok(Resolved::ProcSet(set)) => set,
                Ok(Resolved::Const {
                    value: Value::Proc(p),
                    ..
                }) => vec![p],
                _ => continue,
            };

            for p in procs {
                if self.proc(p).is_poly {
                    continue;
                }

                let span = self.entity(id).span;
                let Ok(signature) = self.signature(p, span) else {
                    continue;
                };
                let crate::types::TypeKind::Proc(ty) = self.ty.types.kind(signature.ty).clone()
                else {
                    continue;
                };

                lists.push((ty.params.clone(), ty.variadic));
            }
        }

        lists
    }
}
