//! `import_unit`: declare a unit from its records instead of parsing and resolving it
//! ([module cache](../../../../../docs/compiler/module-cache.md#step-a-writing-and-loading-a-unit)).
//!
//! The unit's statements are read again one at a time from the byte ranges the records keep,
//! into this compile's own files, and declared by the code that declares them from source, so
//! what declaring does besides making the entity is done as it is for an uncached unit. An
//! entity whose answer the records hold in a form this part reads (an integer, boolean or
//! string constant) starts resolved; every other entity starts unresolved and resolves from its
//! syntax when something asks, as for an uncached unit.
use std::path::Path;

use super::export::unit_name;
use super::records::{
    Answer, EntityRecord, Outcome, ScopeSlot, ScopeStatement, StatementKind, SymValue, TypeRef,
    UnitRecords,
};
use crate::intern::Sym;
use crate::sema::scope::{EntityId, EntityState, Resolved, ScopeKind};
use crate::sema::{
    Compiler, FileInfo, ModuleId, Result, ScopeId, SourcePath, Span, TypeId, Value, ast,
};

impl Compiler {
    /// Makes the module for the unit `records` describe, whose entry file is `entry`, and
    /// declares its statements. A later `#import` of `entry` finds the module.
    pub fn import_unit(&mut self, records: &UnitRecords, entry: &Path) -> Result<ModuleId> {
        let name = unit_name(entry);
        let module = self.new_module(&name, Some(entry.to_path_buf()), Vec::new());
        let module_scope = self.ns.modules[module.0 as usize].scope;
        let dir = entry.parent().map(Path::to_path_buf).unwrap_or_default();
        let key = (self.src.canon(entry), Vec::new());

        self.ns.module_cache.insert(key, module);

        let mut files = Vec::new();
        let mut file_scopes = Vec::new();

        for record in &records.files {
            let path = dir.join(&record.path);
            let canonical = self.src.canon(&path);

            self.src.file_by_path.insert(
                (canonical, module),
                crate::sema::modules::FileLoadState::Ready,
            );
            let file = self.read_source(&path, Span::NONE)?;
            let scope = self.new_scope(ScopeKind::File, Some(module_scope), module, Some(file));

            self.src.files.push(FileInfo {
                id: file,
                path: SourcePath::File(path.clone()),
                module,
                scope,
            });
            self.ns.modules[module.0 as usize].files.push(file);
            files.push((file, scope, path));
            file_scopes.push(scope);
        }

        for (at, record) in records.files.iter().enumerate() {
            let (file, file_scope, path) = &files[at];
            let text = self.src.sources.get(*file).text.clone();
            let target = self.library_platform(path);
            let mut vis = ast::ScopeKind::Export;

            for statement in &record.statements {
                let range = statement.range.start as usize..statement.range.end as usize;

                match statement.kind {
                    StatementKind::Scope(kind) => {
                        vis = match kind {
                            ScopeStatement::File => ast::ScopeKind::File,
                            ScopeStatement::Export => ast::ScopeKind::Export,
                            ScopeStatement::Module => ast::ScopeKind::Module,
                        };
                    }
                    StatementKind::Declaration => {
                        let stmt = crate::parser::parse_decl_range(*file, &text, range, target)
                            .map_err(Box::new)?;

                        self.declare_stmt(module_scope, *file_scope, &stmt, vis)?;

                        for entity in &records.entities {
                            if entity.declaration == Some(statement.range) {
                                self.preset_entity(entity, module_scope, &file_scopes);
                            }
                        }
                    }
                }
            }
        }

        self.apply_program_params(module);
        Ok(module)
    }

    /// Gives the entity `record` describes its answer, when the record holds one this part
    /// reads. The entity is found by name, ordinal and where it sits; one that is not where the
    /// record says (or whose declaration is not the one recorded) stays unresolved.
    fn preset_entity(&mut self, record: &EntityRecord, module_scope: ScopeId, files: &[ScopeId]) {
        let scope = match record.scope {
            ScopeSlot::Module => module_scope,
            ScopeSlot::File(at) => files[at as usize],
        };
        let Some(id) = self
            .scope_names(scope, Sym::intern(&record.name))
            .and_then(|ids| ids.get(record.ordinal as usize).copied())
        else {
            return;
        };

        if !self.is_recorded_decl(id, record) {
            return;
        }

        let Outcome::Resolved(Answer::Const {
            value,
            ty,
        }) = &record.outcome
        else {
            return;
        };
        let (Some(value), Some(ty)) = (scalar_value(value), scalar_type(ty)) else {
            return;
        };

        self.entity_mut(id).untyped_const = record.untyped_const;
        self.entity_mut(id).state = EntityState::Done(Resolved::Const {
            value,
            ty,
        });
    }

    /// Whether entity `id` is the one `record` names: the same name span and the same place in
    /// its declaration, and a declaration with nothing a resolution would do besides answer.
    fn is_recorded_decl(&self, id: EntityId, record: &EntityRecord) -> bool {
        let e = self.entity(id);
        let crate::sema::scope::EntityKind::Decl {
            decl,
            index,
        } = &e.kind
        else {
            return false;
        };

        *index as u32 == record.index
            && decl.notes.is_empty()
            && record
                .span
                .is_some_and(|s| s.start == e.span.start && s.end == e.span.end)
    }
}

/// The compile-time value for a record this part reads: an integer, boolean or string.
/// A float is left out: its record keeps one of the three flags that say how it converts.
fn scalar_value(value: &SymValue) -> Option<Value> {
    match value {
        SymValue::Int(v) => Some(Value::Int(*v)),
        SymValue::Bool(v) => Some(Value::Bool(*v)),
        SymValue::String(v) => Some(Value::String(v.as_slice().into())),
        _ => None,
    }
}

fn scalar_type(ty: &TypeRef) -> Option<TypeId> {
    match ty {
        TypeRef::Bool => Some(TypeId::BOOL),
        TypeRef::String => Some(TypeId::STRING),
        TypeRef::Int {
            bits,
            signed,
        } if matches!(bits, 8 | 16 | 32 | 64) => Some(crate::types::Types::int(*bits, *signed)),
        _ => None,
    }
}
