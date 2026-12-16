//! Isolated host-workspace evaluation and explicit primitive result transfer.
use super::lower::{Operand, Origin};
use super::{
    Arc, Compiler, Diagnostic, FileId, HashMap, Result, Span, TypeId, Value, ast, err, ir, scope,
};
use crate::diagnostics::Code;
use crate::types::TypeKind;

impl Compiler {
    /// Evaluate the original AST in a separate compiler, with a fresh bootstrap,
    /// module cache, context and type table. Source ids are shared only as source
    /// locations; no target scopes/entities are installed in that compiler.
    pub(super) fn check_isolated_host_run_all(
        &mut self,
        body: &ast::RunBody,
        span: Span,
    ) -> Result<Vec<Operand>> {
        if self.ed.type_probe {
            return err(
                Code::ContextualTypeInference,
                span,
                "contextual type inference requires compile-time execution",
            );
        }

        let mut options = self.options.clone();
        let host = options.host_platform();

        options.own_long_double = host.long_double != options.long_double();
        (options.os, options.cpu, options.long_double) = (host.os, host.cpu, host.long_double);
        options.msvc = host.msvc;
        options.layout = host.layout;
        let layout = options.layout();
        let mut host = Compiler::new(options.clone(), self.src.fs.clone());

        host.src.sources = self.src.sources.clone().into();
        let source_count = self.src.sources.len();

        // The host compiler only links to its registry; this evaluation owns it.
        let _host_workspaces = if let Some(parent) = self.ct.interp.workspaces() {
            let (shared, provider) =
                crate::build::isolated_host_environment(&parent, options, self.src.fs.clone());

            host.ct.interp = crate::interp::Interp::new(provider, layout).into();
            host.ct.interp.link_workspaces(&shared);
            Some(shared)
        } else {
            let provider = self.ct.interp.host.isolated_host().ok_or_else(|| {
                Box::new(Diagnostic::new(
                    Code::RunHostUnsupported,
                    span,
                    "this compiler host does not provide isolated #run,host execution",
                ))
            })?;

            host.ct.interp = crate::interp::Interp::new(provider, layout).into();
            None
        };

        let nested = self.meta.perf.running();

        self.ct.interp.lend_budget(&mut host.ct.interp, nested);
        let result = (|| {
            host.begin_sources(&[])?;
            let module = host.ns.main_module.unwrap();
            let module_scope = host.ns.modules[module.0 as usize].scope;
            let scope = host.new_scope(
                scope::ScopeKind::File,
                Some(module_scope),
                module,
                Some(span.file),
            );

            if let ast::RunBody::Expr(ast::Expr {
                kind:
                    ast::ExprKind::Call {
                        callee,
                        args,
                        ..
                    },
                ..
            }) = body
                && (!args.is_empty()
                    || matches!(&callee.kind, ast::ExprKind::Proc(procedure) if !procedure.header.params.is_empty()))
            {
                return crate::sema::err_help(
                    Code::IsolatedRunHost,
                    span,
                    "an isolated #run,host procedure must take no arguments",
                    "call a procedure that takes no arguments, or write the code in a `#run,host { ... }` block",
                );
            }

            let result = host.check_run_inner_all(scope, body, None, span)?;

            if let Some(shared) = host.ct.interp.workspaces() {
                crate::build::finish_all(&shared, &mut host.ct.interp.step_budget).map_err(
                    |message| Box::new(Diagnostic::new(Code::RuntimeTrap, span, message)),
                )?;

                if shared.borrow().any_failed() {
                    return err(
                        Code::RunHostUnsupported,
                        span,
                        "isolated #run,host workspace reported a compilation error",
                    );
                }
            }

            Ok(result)
        })();

        self.ct.interp.take_back_budget(&host.ct.interp);
        // The host compiler is dropped below: its runs are costs of this program's check.
        self.meta.perf.runs.append(&mut host.meta.perf.runs);
        // Dependency retries must observe real execution in the isolated
        // compiler too. Otherwise an effectful host run followed by a missing
        // target binding is incorrectly classified as an unstarted attempt.
        self.ct.executions += host.ct.executions;
        self.ct.traps += host.ct.traps;

        // Errors from newly loaded host files retain real source locations.
        for index in source_count..host.src.sources.len() {
            let file = host.src.sources.get(FileId(index as u32));

            self.src.sources.add(file.path.clone(), file.text.clone());
        }

        let mut globals = HashMap::default();

        result?
            .into_iter()
            .map(|op| {
                let Operand::Const {
                    ty,
                    value,
                    untyped,
                    ..
                } = op
                else {
                    return crate::sema::err_help(
                        Code::RunHostUnsupported,
                        span,
                        "#run,host must return a built-in primitive, string or primitive array",
                        "return a number, a bool, a string or an array of numbers or bools from `#run,host`",
                    );
                };
                let ty = self.import_host_result_type(&host, ty, span)?;
                let value = match value {
                    Value::Bytes(image) => {
                        let mut image = (*image).clone();

                        for relocation in &mut image.relocs {
                            relocation.target = self.import_host_data(
                                &host,
                                relocation.target,
                                &mut globals,
                                span,
                            )?;
                        }

                        Value::Bytes(Arc::new(image))
                    }
                    Value::Int(_) | Value::Float(..) | Value::Bool(_) | Value::String(_) => value,
                    _ => {
                        return err(
                            Code::RunHostUnsupported,
                            span,
                            "#run,host cannot transfer this result across workspaces",
                        );
                    }
                };

                Ok(Operand::Const {
                    ty,
                    value,
                    untyped,
                    origin: Origin::Computed,
                })
            })
            .collect()
    }

    fn import_host_result_type(
        &mut self,
        host: &Compiler,
        ty: TypeId,
        span: Span,
    ) -> Result<TypeId> {
        let kind = host.ty.types.kind(ty).clone();

        match kind {
            TypeKind::Bool
            | TypeKind::Int {
                ..
            }
            | TypeKind::Float {
                ..
            }
            | TypeKind::String => Ok(self.ty.types.intern(kind)),
            TypeKind::Array {
                elem,
                kind,
            } if matches!(
                host.ty.types.kind(elem),
                TypeKind::Bool | TypeKind::Int { .. } | TypeKind::Float { .. }
            ) =>
            {
                let elem = self.import_host_result_type(host, elem, span)?;
                Ok(self.ty.types.array(elem, kind))
            }
            _ => crate::sema::err_help(
                Code::RunHostUnsupported,
                span,
                "#run,host must return a built-in primitive, string or primitive array",
                "return a number, a bool, a string or an array of numbers or bools from `#run,host`",
            ),
        }
    }

    fn import_host_data(
        &mut self,
        host: &Compiler,
        target: ir::RelocTarget,
        globals: &mut HashMap<ir::GlobalId, ir::GlobalId>,
        span: Span,
    ) -> Result<ir::RelocTarget> {
        let ir::RelocTarget::Global(old) = target else {
            return err(
                Code::RunHostUnsupported,
                span,
                "#run,host cannot transfer a procedure or foreign storage address",
            );
        };

        if let Some(&copied) = globals.get(&old) {
            return Ok(ir::RelocTarget::Global(copied));
        }

        let mut global = host.out.program.globals[old.0 as usize].clone();

        let mut relocs = std::mem::take(&mut global.relocs);

        global.name = "host.run.data".into();
        global.export = None;
        let copied = self.out.program.add_global(global);

        globals.insert(old, copied);

        for relocation in &mut relocs {
            relocation.target = self.import_host_data(host, relocation.target, globals, span)?;
        }

        self.out.program.set_global_relocs(copied, relocs);
        Ok(ir::RelocTarget::Global(copied))
    }
}
