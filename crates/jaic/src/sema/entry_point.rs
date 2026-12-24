//! The procedure a program starts with: which one it is, and what is said when there is none.
use super::scope::Resolved;
use super::{Compiler, ProcId, Result, Span, Sym, Value, err};
use crate::diagnostics::Code;

impl Compiler {
    /// Tell the workspaces whether the top-level program declares an entry point, before its
    /// `#run`s build any.
    pub(super) fn note_entry_point(&mut self) -> Result<()> {
        if self.meta.workspace != crate::build::TOP_LEVEL_WORKSPACE {
            return Ok(());
        }

        let (Some(workspaces), Some(m)) = (self.ct.interp.workspaces(), self.ns.main_module) else {
            return Ok(());
        };
        let scope = self.ns.modules[m.0 as usize].scope;
        let has_entry = !self
            .lookup(scope, Sym::intern(self.options.entry_point()))?
            .is_empty();

        workspaces.borrow_mut().set_top_has_entry(has_entry);
        Ok(())
    }

    /// The program may have named its own entry point (`set_build_options` with
    /// `entry_point_name`) while it compiled.
    pub(super) fn refresh_entry_point(&mut self) {
        if let Some(workspaces) = self.ct.interp.workspaces()
            && let Some(name) = crate::build::entry_point_setting(&workspaces, self.meta.workspace)
        {
            self.options.entry_point = name;
        }
    }

    /// The `main` procedure of the main module (or the one `entry_point_name` names), `None`
    /// until the program has one.
    pub fn program_main(&mut self, span: Span) -> Result<Option<ProcId>> {
        self.refresh_entry_point();
        let Some(m) = self.ns.main_module else {
            return err(
                Code::InternalError,
                span,
                "internal compiler error: no main module",
            );
        };
        let scope = self.ns.modules[m.0 as usize].scope;
        let name = self.options.entry_point().clone();
        let ids = self.lookup(scope, Sym::intern(&name))?;

        for id in ids {
            match self.resolve_entity(id)? {
                Resolved::Proc(p) => return Ok(Some(p)),
                Resolved::Const {
                    value: Value::Proc(p),
                    ..
                } => return Ok(Some(p)),
                _ => {}
            }
        }

        Ok(None)
    }

    /// Whether the finished program has no `main`, so its entry point (made before that was
    /// known) only stops it and there is no executable to write.
    pub fn lacks_main(&self) -> bool {
        self.pr.lacks_main
    }

    /// Whether an executable of the finished program would have nothing to start: the runtime
    /// defines the system entry point, which calls `main`, and there is no usable `main`. A
    /// freestanding program, or one that defines its own entry point, needs none.
    pub fn misses_main(&self) -> bool {
        self.options.defines_system_entry_point()
            && (self.exported_func("main").is_none() || self.lacks_main())
    }

    /// The file of the program whose `#scope_file` part declares a `main`, which the program
    /// therefore cannot start with.
    pub fn private_main(&self) -> Option<crate::source::FileId> {
        let main = self.ns.main_module?;
        let name = Sym::intern(self.options.entry_point());

        self.ns
            .file_scopes
            .iter()
            .filter(|&(_, &scope)| {
                self.scope(scope).module == main && self.scope_all_names(scope).contains_key(&name)
            })
            .map(|(&file, _)| file)
            .min_by_key(|file| file.0)
    }
}
