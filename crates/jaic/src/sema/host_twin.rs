//! The host twin: a second compiler, with the host `OS` and `CPU`, that runs plain `#run` code
//! when this one cross-compiles. See `docs/maintainers/compiler/compile-time-host-execution.md`.
use super::lower::Operand;
use super::scope::ScopeKind;
use super::{
    Compiler, Diagnostic, FileInfo, HashMap, HashSet, ModuleId, Options, ProgramSource, Result,
    ScopeId, Span, Sym, TypeId, ast, ir,
};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::sema::err;

/// Where a cross build keeps its twin.
#[derive(Default)]
pub(crate) struct TwinSlot {
    compiler: Option<Box<Compiler>>,
    /// The twin could not be built (or the program does not load on the host); plain `#run`
    /// then executes on the target compiler.
    unavailable: bool,
    /// How many files of the source table were searched for `#no_reset`, and whether one has it.
    scanned: u32,
    no_reset_declared: bool,
    /// In the twin: what each constant `#run` it ran gave, by where it is written.
    /// A run the twin made while loading the program (an `#insert #run`) or for the target is
    /// not run again when the other asks for it.
    results: HashMap<RunKey, Vec<Operand>>,
    /// A run is in progress and the twin is out of its slot: a plain `#run` the target meets
    /// meanwhile runs on the target.
    lent: bool,
    /// In the twin, while it checks a run for the target: every name looked up.
    recording: bool,
    references: HashSet<Sym>,
}

impl TwinSlot {
    pub(super) fn recording(&self) -> bool {
        self.recording
    }

    pub(super) fn note_reference(&mut self, name: Sym) {
        self.references.insert(name);
    }
}

/// Where a run's scope lies in the twin.
struct TwinMapping {
    /// The twin's copy of the run's file scope.
    twin_scope: ScopeId,
    /// The run's file scope here.
    file_scope: ScopeId,
    /// The blocks and procedures between the run and its file scope here.
    local: Vec<ScopeId>,
}

/// A top-level constant `#run`: the file scope it is written in and its byte range there.
type RunKey = (ScopeId, u32, u32);

/// `Compiler`-module procedures that read or change state the target program owns; a run that
/// names one stays on the target compiler (`Operation::needs_target` catches the calls a
/// procedure makes on the way).
const TARGET_STATE_OPERATIONS: [&str; 5] = [
    "compiler_set_type_info_flags",
    "add_data_segment",
    "add_global_data",
    "get_runtime_info",
    "get_type_table",
];

/// Decides from the type of a run expression whether it runs; see `check_run_gated`.
pub(super) type RunGate<'a> = dyn FnMut(&mut Compiler, TypeId) -> bool + 'a;

/// `JAIC_NO_HOST_TWIN=1` turns the twin off, for timing and bisecting.
fn disabled_by_environment() -> bool {
    static DISABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DISABLED.get_or_init(|| {
        jacket_config::env::NO_HOST_TWIN
            .os()
            .is_some_and(|v| v != "0")
    })
}

/// The identifier-like words of `text`.
fn words(text: &str) -> HashSet<&str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .collect()
}

impl Compiler {
    pub(super) fn check_run_inner_all(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Vec<Operand>> {
        self.check_run_gated(scope, body, expected, span, None)
    }

    /// Like `check_run_inner_all`; `gate` sees the type of a run expression (`void` for a block)
    /// before it runs, and declining it (`false`) skips the run, returning no operands.
    pub(super) fn check_run_gated(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        expected: Option<TypeId>,
        span: Span,
        gate: Option<&mut RunGate>,
    ) -> Result<Vec<Operand>> {
        let tscope = self.thunk_scope(scope);
        let file = self.scope_file(scope);

        match body {
            ast::RunBody::Expr(e) => {
                let mut f = self.thunk_ctx(ir::FuncOrigin::Run, file);
                let op = self.check_expr(&mut f, tscope, e, expected)?;

                match op {
                    Operand::Const {
                        ..
                    }
                    | Operand::Type(_)
                    | Operand::Procs(_) => Ok(vec![op]),
                    other => {
                        let ty = other.ty();

                        if let Some(gate) = gate
                            && !gate(self, ty)
                        {
                            return Ok(Vec::new());
                        }

                        let result = self.run_thunk_all(f, other, span);

                        if result.is_err() {
                            self.ed.run_failed(span, ty);
                        }

                        result
                    }
                }
            }
            ast::RunBody::Block(block) => {
                let mut f = self.thunk_ctx(ir::FuncOrigin::Run, file);
                let inner = self.new_block_scope(tscope, block.span);

                self.check_block_stmts(&mut f, inner, &block.stmts)?;
                self.ide_require_parsed_body(block.span)?;

                if !f.b.is_terminated() {
                    self.emit_defers(&mut f, 0, span)?;
                }

                if let Some(gate) = gate
                    && !gate(self, TypeId::VOID)
                {
                    return Ok(Vec::new());
                }

                self.run_thunk_all(f, Operand::Void, span)
            }
        }
    }

    fn is_cross_build(&self) -> bool {
        self.options.is_cross_build()
    }

    /// Remember a source the program was given, and hand it to the twin if one exists. Only a
    /// cross build keeps anything.
    pub(super) fn share_source_with_twin(&mut self, source: &ProgramSource) {
        if self.meta.twin || !self.is_cross_build() {
            return;
        }

        // Sources that name target-side ids (`Code`, a file or module of this compiler) have no
        // counterpart in the twin.
        if !matches!(source, ProgramSource::File(_) | ProgramSource::String(_)) {
            return;
        }

        self.src.program_sources.push(source.clone());

        if let Some(twin) = self.ct.twin.compiler.as_mut()
            && let Err(reason) = twin.add_source(source).and_then(|()| twin.expand_all())
        {
            self.ct.twin.unavailable = true;
            self.warn_twin_unavailable(Span::NONE, &reason);
        }
    }

    /// Say that compile-time code now runs on the target compiler, and why.
    fn warn_twin_unavailable(&mut self, span: Span, reason: &Diagnostic) {
        self.warn(Diagnostic::new(
            Code::HostTwinUnavailable,
            span,
            format!(
                "compile-time code runs on the target compiler: the host compiler could not be made: {}",
                reason.message
            ),
        ));
    }

    fn host_twin_wanted(&self, flags: &[ast::Ident]) -> bool {
        !self.meta.twin
            && !self.ct.twin.unavailable
            && self.is_cross_build()
            && !self.ed.is_live()
            && !flags.iter().any(|flag| flag.name.as_str() == "host")
            && self.ct.interp.host.native_linking()
            && !disabled_by_environment()
    }

    /// Make the twin: bootstrap modules and the program's declarations in a compiler with the
    /// host `OS` and `CPU`. Top-level code is not settled and no body is lowered, but an
    /// `#insert #run` among the declarations runs. Fails with whether compile-time code trapped
    /// on the way: then the error is the program's own.
    fn build_twin(&mut self) -> std::result::Result<Box<Compiler>, (Box<Diagnostic>, bool)> {
        crate::stats::HOST_TWINS_BUILT.bump();
        let host = self.options.host_platform();
        let (os, cpu) = (host.os, host.cpu);
        let mut options: Options = self.options.clone();

        options.os = os;
        options.cpu = cpu;
        options.own_long_double = host.long_double != options.long_double();
        options.long_double = host.long_double;
        options.msvc = host.msvc;
        options.layout = host.layout;
        let layout = options.layout();
        let mut twin = Box::new(Compiler::new(options, self.src.fs.clone()));

        twin.meta.twin = true;
        twin.meta.workspace = self.meta.workspace;
        // One file table, so a span of either compiler names the same file in both.
        twin.src.sources = self.src.sources.share();
        let workspaces = self.ct.interp.workspaces();
        let provider = match &workspaces {
            Some(shared) => crate::build::host_provider(shared, os),
            None => self.ct.interp.host.isolated_host().ok_or_else(|| {
                let reason = Diagnostic::new(
                    Code::RunHostUnsupported,
                    Span::NONE,
                    "this compiler host provides no host interpreter",
                );
                (Box::new(reason), false)
            })?,
        };

        twin.ct.interp = crate::interp::Interp::new(provider, layout);
        twin.ct.interp.in_host_twin = true;

        if let Some(shared) = workspaces {
            twin.attach_workspaces(&shared);
        }

        let sources = self.src.program_sources.clone();
        let loaded = twin
            .prepare_sources(&sources)
            .and_then(|()| twin.expand_all())
            .and_then(|()| twin.apply_pokes());

        match loaded {
            Ok(()) => Ok(twin),
            Err(reason) => Err((reason, twin.ct.traps != 0)),
        }
    }

    /// Run a plain `#run` in the twin. `None`: this run stays on the target compiler (not a
    /// cross build, or its scope has no counterpart in the host program).
    pub(super) fn run_on_host_twin(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        flags: &[ast::Ident],
        span: Span,
    ) -> Result<Option<Vec<Operand>>> {
        if !self.host_twin_wanted(flags) {
            return Ok(None);
        }

        if self.runs_need_target(span) {
            self.note_unit(
                span,
                super::Reason::HostTwin,
                "works on state the target program owns".into(),
            );

            return Ok(None);
        }

        // `#run () { ... }` without a call evaluates to the procedure itself and runs nothing:
        // the result is a procedure of the host program, which cannot cross, and there is
        // nothing to execute on the host either.
        if matches!(body, ast::RunBody::Expr(expr) if matches!(expr.kind, ast::ExprKind::Proc(_))) {
            return Ok(None);
        }

        if self.ed.type_probe {
            return err(
                Code::ContextualTypeInference,
                span,
                "contextual type inference requires compile-time execution",
            );
        }

        let twin = match self.ct.twin.compiler.take() {
            Some(twin) => twin,
            None if self.ct.twin.lent => {
                // The twin is in the middle of a run. Another twin would repeat the whole
                // program load for each such request.
                return Ok(None);
            }
            None => match self.build_twin() {
                Ok(twin) => twin,
                // Compile-time code of the program failed on the host, where a cross build runs
                // it. Running it again on the target would repeat what it did before failing.
                Err((reason, true)) => {
                    self.ct.twin.unavailable = true;
                    return Err(reason);
                }
                Err((reason, false)) => {
                    self.ct.twin.unavailable = true;
                    self.warn_twin_unavailable(span, &reason);

                    return Ok(None);
                }
            },
        };
        let mut twin = Some(twin);
        let was_lent = std::mem::replace(&mut self.ct.twin.lent, true);
        let result = self.run_in_twin(&mut twin, scope, body, span);

        self.ct.twin.lent = was_lent;

        // The twin ran this evaluation instead of the target compiler: its cost is recorded here.
        if let Some(twin) = twin.as_mut() {
            self.meta.perf.runs.append(&mut twin.meta.perf.runs);
        }

        if twin
            .as_ref()
            .is_none_or(|twin| twin.ct.interp.twin_declined)
        {
            // The run needed state of the target program, which the twin holds its own copy
            // of; whatever it wrote there is meaningless. Every later run stays on the target,
            // so none of them sees the twin's copy.
            self.ct.twin.unavailable = true;
            self.note_unit(
                span,
                super::Reason::HostTwin,
                "needs the target program".into(),
            );

            return Ok(None);
        }

        self.ct.twin.compiler = twin;
        result
    }

    /// Whether the run at `span` must execute on this compiler because it works on state the
    /// program being built owns, and the twin would change only its own copy:
    /// - a `#no_reset` global anywhere in the program (compiled output starts from what
    ///   compile-time code stored in it, and later runs read it back);
    /// - a direct call of a `Compiler` operation on the program's type table or global data
    ///   (a call inside a procedure is caught when the twin's interpreter makes it).
    fn runs_need_target(&mut self, span: Span) -> bool {
        let sources = &self.src.sources;

        while (self.ct.twin.scanned as usize) < sources.len() {
            let file = sources.get(crate::source::FileId(self.ct.twin.scanned));

            self.ct.twin.no_reset_declared |= file.text.contains("#no_reset");
            self.ct.twin.scanned += 1;
        }

        if self.ct.twin.no_reset_declared {
            return true;
        }

        let text = self.src.sources.snippet(span);

        words(text)
            .iter()
            .any(|word| TARGET_STATE_OPERATIONS.contains(word))
    }

    fn run_in_twin(
        &mut self,
        slot: &mut Option<Box<Compiler>>,
        scope: ScopeId,
        body: &ast::RunBody,
        span: Span,
    ) -> Result<Option<Vec<Operand>>> {
        let Some(twin) = slot.as_deref_mut() else {
            return Ok(None);
        };
        let Some(mapping) = self.map_scope_to_twin(twin, scope) else {
            return Ok(None);
        };
        let twin_scope = mapping.twin_scope;
        // A top-level run maps to the twin's copy of its file, where the twin keeps its result.
        let key = self
            .twin_run_key(scope, body, span)
            .map(|(_, start, end)| (twin_scope, start, end));

        if let Some(found) = key.and_then(|key| twin.ct.twin.results.get(&key).cloned()) {
            // The twin ran it while loading the program, or for an earlier request.
            if !found
                .iter()
                .all(|operand| self.can_import_host_type(twin, operand.ty(), span))
            {
                return Ok(None);
            }

            self.load_twin_sources(slot)?;

            let Some(twin) = slot.as_deref_mut() else {
                return Ok(None);
            };

            return self.import_host_results(twin, found, span).map(Some);
        }

        let nested = self.meta.perf.running();

        self.ct.interp.lend_budget(&mut twin.ct.interp, nested);
        let before = (
            twin.ct.executions,
            twin.ct.traps,
            twin.epochs.placeholder_misses,
        );
        let mut declined = false;
        let mut gated = false;
        let codes_before = twin.pr.codes.len();

        twin.ct.twin.references.clear();
        twin.ct.twin.recording = true;

        let result = {
            let mut gate = |twin: &mut Compiler, ty: TypeId| {
                gated = true;
                // The run is about to execute: what it looks up from here on is its callees'.
                twin.ct.twin.recording = false;

                let agrees = self.references_agree(twin, &mapping, codes_before);
                let importable = agrees && self.can_import_host_type(twin, ty, span);

                declined = !importable;
                importable
            };
            twin.check_run_gated(twin_scope, body, None, span, Some(&mut gate))
        };

        twin.ct.twin.recording = false;

        // A run that needed no execution (a constant, a type) has no gate to ask.
        declined |=
            !gated && result.is_ok() && !self.references_agree(twin, &mapping, codes_before);

        if declined {
            // Nothing ran: the target compiler runs it.
            return Ok(None);
        }

        if result.is_err() && twin.ct.executions == before.0 {
            // The run failed to check before anything ran: it names something the host program
            // does not have (a member a module exports only for the target's OS, say). The
            // target compiler checks it against the target and reports what is really wrong.
            return Ok(None);
        }

        self.ct.interp.take_back_budget(&twin.ct.interp);
        // A retry decision must see that code ran, and what it was waiting for.
        self.ct.executions += twin.ct.executions - before.0;
        self.ct.traps += twin.ct.traps - before.1;
        self.epochs.placeholder_misses += twin.epochs.placeholder_misses - before.2;
        self.load_twin_sources(slot)?;

        let Some(twin) = slot.as_deref_mut() else {
            return Ok(None);
        };

        match result {
            Ok(operands) => {
                self.meta.perf.twin_runs += 1;

                if let Some(key) = key {
                    twin.ct.twin.results.insert(key, operands.clone());
                }

                self.import_host_results(twin, operands, span).map(Some)
            }
            Err(diagnostic) => Err(diagnostic),
        }
    }

    /// The file scope of a run checked in `scope`, when the run is the file's own: written at
    /// its top level, so checked in the file scope or the thunk scope made for it. A run inside
    /// a procedure has none, since it may run once for each instance of the procedure.
    fn top_level_file_scope(&self, scope: ScopeId) -> Option<ScopeId> {
        let found = self.scope(scope);

        match found.kind {
            ScopeKind::File => Some(scope),
            ScopeKind::Proc => {
                let parent = found.parent?;
                let thunk = self.ns.thunk_scopes.get(&parent) == Some(&scope);

                (thunk && self.scope(parent).kind == ScopeKind::File).then_some(parent)
            }
            _ => None,
        }
    }

    /// The key under which the twin keeps the result of the constant `#run` at `span`, checked
    /// in `scope`, when it is a top-level expression run: its file scope and its place in the
    /// file. The two compilers number files apart, so the span's file is not part of it.
    fn twin_run_key(&self, scope: ScopeId, body: &ast::RunBody, span: Span) -> Option<RunKey> {
        self.top_level_file_scope(scope)
            .filter(|_| matches!(body, ast::RunBody::Expr(_)))
            .map(|file| (file, span.start, span.end))
    }

    /// In the twin: run the constant `#run` at `span`, checked in `scope`, with `run`, unless
    /// the twin ran this top-level run before (while loading the program, or for the target),
    /// and give what it gave.
    pub(super) fn run_once_in_twin(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        span: Span,
        run: impl FnOnce(&mut Compiler) -> Result<Vec<Operand>>,
    ) -> Result<Vec<Operand>> {
        let key = self.twin_run_key(scope, body, span);

        if let Some(found) = key.and_then(|key| self.ct.twin.results.get(&key)) {
            return Ok(found.clone());
        }

        let results = run(self)?;

        if let Some(key) = key {
            self.ct.twin.results.insert(key, results.clone());
        }

        Ok(results)
    }

    /// Load the sources the twin's code added to the workspace into the target as well. The twin
    /// sits in its slot while the target loads them: loading expands pending items, and a plain
    /// `#run` among them runs in this twin.
    fn load_twin_sources(&mut self, slot: &mut Option<Box<Compiler>>) -> Result<()> {
        let Some(twin) = slot.as_deref_mut() else {
            return Ok(());
        };
        let mut loads = Vec::new();

        for (source, scope) in std::mem::take(&mut twin.src.twin_outbox) {
            match (&source, scope) {
                (ProgramSource::CodeString(text, _), Some(scope)) => {
                    let Some(own) = self.scope_from_twin(twin, scope) else {
                        return super::err(
                            Code::BuildStringScopeInvalid,
                            Span::NONE,
                            "add_build_string: the Code scope has no counterpart in the target program",
                        );
                    };

                    loads.push((text.clone(), Some(own), source));
                }
                (ProgramSource::ModuleString(..), _) => {
                    return super::err(
                        Code::BuildStringScopeInvalid,
                        Span::NONE,
                        "add_build_string: a module scope cannot be named from a plain #run on the host",
                    );
                }
                _ => loads.push((String::new(), None, source)),
            }
        }

        let was_lent = std::mem::replace(&mut self.ct.twin.lent, false);

        self.ct.twin.compiler = slot.take();

        let loaded = (|| {
            for (text, scope, source) in loads {
                match scope {
                    Some(own) => {
                        self.src.added += 1;
                        let label = format!("added code string {}", self.src.added);

                        self.load_string_in_scope(&label, &text, own)?;
                    }
                    None => self.add_source_local(&source)?,
                }
            }

            self.expand_all()
        })();

        *slot = self.ct.twin.compiler.take();
        self.ct.twin.lent = was_lent;
        loaded
    }

    /// The target's file scope for a file scope of the twin.
    fn scope_from_twin(&self, twin: &Compiler, scope: ScopeId) -> Option<ScopeId> {
        let info = twin.src.file_of_scope(scope)?;
        let host = &twin.ns.modules[info.module.0 as usize];
        let main = twin.ns.main_module == Some(info.module);

        self.src
            .files
            .iter()
            .find(|file| {
                if file.path != info.path {
                    return false;
                }

                if main || self.ns.main_module == Some(file.module) {
                    return main && self.ns.main_module == Some(file.module);
                }

                let own = &self.ns.modules[file.module.0 as usize];
                own.path == host.path && own.params == host.params
            })
            .map(|file| file.scope)
    }

    /// In the twin: take what its code added to the workspace, load it here, and queue it for
    /// the target.
    pub(super) fn pull_sources_for_twin(&mut self) -> Result<bool> {
        let Some(workspaces) = self.ct.interp.workspaces() else {
            return Ok(false);
        };
        let added = crate::build::take_own_sources(&workspaces, self.meta.workspace);

        if added.is_empty() {
            return Ok(false);
        }

        for source in added {
            self.add_source_local(&source)?;
            let scope = match &source {
                ProgramSource::CodeString(_, code) => {
                    self.pr.code_scopes.get(code.0 as usize).copied()
                }
                _ => None,
            };

            self.src.twin_outbox.push((source, scope));
        }

        self.expand_all()?;
        Ok(true)
    }

    /// The twin's scope that stands for `scope`, which must be a file scope or lie inside
    /// procedures and blocks whose declarations the run may not use (`references_agree`).
    fn map_scope_to_twin(&mut self, twin: &mut Compiler, scope: ScopeId) -> Option<TwinMapping> {
        let mut current = scope;
        let mut local = Vec::new();

        loop {
            let found = self.scope(current);

            match found.kind {
                ScopeKind::File => break,
                ScopeKind::Block | ScopeKind::Proc => {
                    if !found.usings.is_empty()
                        || !found.fallbacks.is_empty()
                        || found.inserted_into.is_some()
                    {
                        return None;
                    }

                    local.push(current);
                    current = found.parent?;
                }
                _ => return None,
            }
        }

        let (path, module) = {
            let info = self.src.file_of_scope(current)?;
            (info.path.clone(), info.module)
        };
        let twin_module = self.map_module_to_twin(twin, module)?;
        // A file the twin did not load itself is one the host program does not have: an OS- or
        // CPU-specific file the `#if` chain left out. Loading it would hand the twin the target's
        // libraries and declarations, so the run stays on the target compiler.
        let twin_scope = twin
            .src
            .files
            .iter()
            .find(|file: &&FileInfo| file.module == twin_module && file.path == path)
            .map(|file| file.scope)?;

        Some(TwinMapping {
            twin_scope,
            file_scope: current,
            local,
        })
    }

    /// Whether the run the twin just checked means the same here. It does when it names nothing
    /// a procedure or block around it declares (the twin sees only the file), nothing the
    /// target's copy of the file or its modules declares and the host's copy lacks (an `#if`
    /// branch only the target takes), and makes no `#code`, which names a scope of this program.
    /// The names are the lookups the twin made while checking, so names an `#insert` made count
    /// and a word in a comment does not.
    fn references_agree(
        &self,
        twin: &Compiler,
        mapping: &TwinMapping,
        codes_before: usize,
    ) -> bool {
        if twin.pr.codes.len() != codes_before {
            return false;
        }

        // The file's names live in its scope and, up to the module, in the scopes above it.
        let declared = |compiler: &Compiler, mut scope: ScopeId, name: Sym| -> bool {
            loop {
                let found = compiler.scope(scope);

                if compiler.scope_names(scope, name).is_some()
                    || found
                        .imports
                        .iter()
                        .any(|entry| entry.import.name.is_some_and(|n| n.name == name))
                {
                    return true;
                }

                match (found.kind, found.parent) {
                    (ScopeKind::File, Some(parent)) => scope = parent,
                    _ => return false,
                }
            }
        };

        twin.ct.twin.references.iter().all(|&name| {
            !mapping
                .local
                .iter()
                .any(|&scope| self.scope_names(scope, name).is_some())
                && (!declared(self, mapping.file_scope, name)
                    || declared(twin, mapping.twin_scope, name))
        })
    }

    /// The twin's instance of `module`: the same entry file with the same arguments.
    fn map_module_to_twin(&mut self, twin: &mut Compiler, module: ModuleId) -> Option<ModuleId> {
        if Some(module) == self.ns.main_module {
            return twin.ns.main_module;
        }

        let found = &self.ns.modules[module.0 as usize];
        let path = found.path.clone()?;
        let params = found.params.clone();
        let name = found.name.clone();
        // An argument that names one of this compiler's types means nothing to the twin.
        let portable = params.iter().all(|(_, value, ty)| {
            ty.0 <= TypeId::POLY_PARAM.0
                && matches!(
                    value,
                    super::Value::Int(_)
                        | super::Value::Bool(_)
                        | super::Value::String(_)
                        | super::Value::Float(..)
                )
        });

        if !portable {
            return None;
        }

        let key = (twin.src.canon(&path), params.clone());

        if let Some(&id) = twin.ns.module_cache.get(&key) {
            return Some(id);
        }

        twin.load_module(&name, &path, params, Span::NONE).ok()
    }
}
