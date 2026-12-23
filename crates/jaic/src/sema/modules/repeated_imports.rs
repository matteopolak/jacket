//! A named `#import` written again in another `#load`ed file of the same module. The two are one
//! name when they name the same module instance, which is only known once their arguments can be
//! evaluated, so the repeat is noted here and compared after the declarations are in.
use crate::sema::scope::{EntityId, EntityKind, already_declared};
use crate::sema::{Compiler, Result, ScopeId, Sym, ast};

/// A repeat of a named import that has to name the module its first one names.
pub(in crate::sema) struct RepeatedImport {
    first: EntityId,
    again: ast::Import,
    again_from: ScopeId,
}

impl Compiler {
    /// Whether `import` repeats the named import that already binds its name in `target`, from
    /// another file. The repeat then declares nothing, and is compared later.
    pub(super) fn note_repeated_import(
        &mut self,
        target: ScopeId,
        file_scope: ScopeId,
        import: &ast::Import,
        name: ast::Ident,
        exported: bool,
    ) -> bool {
        let Some([first]) = self.scope_names(target, name.name).map(|ids| &ids[..]) else {
            return false;
        };
        let first = *first;
        let entity = self.entity(first);

        if !matches!(entity.kind, EntityKind::Import(_)) || entity.span.file == name.span.file {
            return false;
        }

        // Either file may be the one that exports the name.
        if exported {
            self.entity_mut(first).exported = true;
        }

        self.ns.repeated_imports.push(RepeatedImport {
            first,
            again: import.clone(),
            again_from: file_scope,
        });
        true
    }

    /// Fail for a repeated named import that names another module than its first.
    pub(in crate::sema) fn check_repeated_imports(&mut self) -> Result<()> {
        while let Some(repeat) = self.ns.repeated_imports.pop() {
            let entity = self.entity(repeat.first);
            let (first_span, first_from) = (entity.span, entity.home);
            let EntityKind::Import(first) = entity.kind.clone() else {
                continue;
            };
            let name: Sym = entity.name;
            let same = self.resolve_import(first_from, &first)?
                == self.resolve_import(repeat.again_from, &repeat.again)?;

            if !same {
                let again = repeat.again.name.map_or(repeat.again.span, |n| n.span);

                return Err(Box::new(
                    already_declared(name, again, first_span).with_help(
                        "two files may import under one name only when they name the same module \
                         with the same parameters",
                    ),
                ));
            }
        }

        Ok(())
    }
}
