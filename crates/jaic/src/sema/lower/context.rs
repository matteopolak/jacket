//! The running `context` of the procedure being lowered: the parameter it arrives in, the slot
//! it lives in once something replaces or reads it, and where a debugger finds it.
use super::FnCtx;
use crate::ir::{Ty, Val};

impl FnCtx {
    pub fn context_binding(&self) -> Option<Val> {
        self.context
    }

    /// Restore lexical availability while compiling another control-flow path.
    /// Runtime restoration is emitted by the cleanup action, not this method.
    pub fn restore_context_binding(&mut self, binding: Option<Val>) {
        self.context = binding;
    }

    /// Context selection is runtime state: caller-owned macros can push a
    /// context on only one arm of a branch. SSA pointers chosen while walking
    /// the syntax cannot represent that join.
    pub fn current_context(&mut self) -> Option<Val> {
        self.context?;
        let slot = self.context_slot();

        Some(self.b.load(Ty::Ptr, slot))
    }

    /// The context slot, made in the entry block holding the entry context (null when the
    /// procedure takes none) the first time it is needed.
    fn context_slot(&mut self) -> Val {
        *self
            .context_slot
            .get_or_insert_with(|| self.b.entry_slot(Ty::Ptr, 8, 8, self.entry_context))
    }

    /// Where the running context's address is: the slot that holds it (`true`), or the entry
    /// context itself when the body made no slot (`false`). `None` without a context.
    pub fn context_home(&self) -> Option<(Val, bool)> {
        self.context_slot
            .map(|slot| (slot, true))
            .or_else(|| self.entry_context.map(|param| (param, false)))
    }

    /// The context arrives in the parameter `param` (the first one): it is current from the
    /// procedure's entry on. Call it before any code is emitted.
    pub fn take_context_param(&mut self, param: Val) {
        debug_assert!(self.context_slot.is_none() && self.context.is_none());
        self.entry_context = Some(param);
        self.context = Some(param);

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                crate::ide::lifetimes::LifetimeEvent::ContextSet {
                    value: param,
                },
            );
        }
    }

    /// Capture an address used as a semantic place or saved for runtime restoration.
    /// Ordinary implicit ABI context arguments need no additional sidecar event.
    pub fn lifetime_current_context(&mut self) -> Option<Val> {
        let value = self.current_context()?;

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                crate::ide::lifetimes::LifetimeEvent::ContextRead {
                    value,
                },
            );
        }

        Some(value)
    }

    pub fn set_context(&mut self, context: Option<Val>) {
        let slot = self.context_slot();
        let value = context.unwrap_or_else(|| self.b.iconst(Ty::Ptr, 0));

        self.b.store(Ty::Ptr, slot, value);

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                crate::ide::lifetimes::LifetimeEvent::ContextSet {
                    value,
                },
            );
        }

        self.context = context;
    }
}
