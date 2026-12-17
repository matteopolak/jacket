//! The module's own assembly: the constant strings noted `@Module_Asm`.
use super::scope::{EntityId, EntityKind, EntityState, Resolved};
use super::{Compiler, Result, Value, err};
use crate::diagnostics::Code;
use crate::sema::MODULE_ASM_NOTE;

impl Compiler {
    /// The text of a string constant noted `@Module_Asm`; `None` for any other entity.
    pub(super) fn module_asm_text(
        &self,
        entity: EntityId,
        resolved: &Resolved,
    ) -> Result<Option<String>> {
        let EntityKind::Decl {
            decl, ..
        } = &self.entity(entity).kind
        else {
            return Ok(None);
        };

        if !decl.notes.iter().any(|n| n.is(MODULE_ASM_NOTE)) {
            return Ok(None);
        }

        let Resolved::Const {
            value: Value::String(text),
            ..
        } = resolved
        else {
            return err(
                Code::ModuleAsmNotString,
                self.entity(entity).span,
                "`@Module_Asm` goes on a constant string",
            );
        };
        Ok(Some(String::from_utf8_lossy(text).into_owned()))
    }

    /// The module's assembly: every `@Module_Asm` constant, in source order.
    pub(super) fn collect_module_asm(&mut self) -> Result<()> {
        let mut texts = Vec::new();

        for i in 0..self.ns.export_entities.len() {
            let entity = self.ns.export_entities[i];

            if let EntityState::Done(resolved) = self.entity(entity).state.clone()
                && let Some(text) = self.module_asm_text(entity, &resolved)?
            {
                texts.push(text);
            }
        }

        self.out.program.module_asm = texts;
        Ok(())
    }
}
