//! The host twin: a second compiler, with the host `OS` and `CPU`, that runs `#run,host` code
//! when this one cross-compiles.
//!
//! In a cross build (`-os linux` on a Mac, `-cpu x64` on arm64) a plain `#run` describes the
//! target: `OS`, `CPU`, `#if`, layouts and `#import`s are the program's own, and the calls its
//! code makes are answered in the target's ABI (`interp/posix.rs`, `interp/windows.rs`).
//! `#run,host` describes the machine compiling. Native builds (target equals host) take none of
//! this path.
//!
//! ## Host and target
//!
//! | Question | Answered by |
//! |---|---|
//! | `OS`, `CPU`, `size_of`, `#if`, `#assert`, plain `#run`, layouts and codegen | the target: `Options::os`, `cpu`, `long_double` |
//! | `OS`, `CPU` and layouts seen by `#run,host`, `BUILD_OS`, `BUILD_CPU`, `IS_CROSS_COMPILING` | the host: `Options::host` |
//!
//! Sema never asks the operating system what the host is; it reads `Options::host`. A test can replace it.
//!
//! ## The host twin
//!
//! A cross build with a `#run,host` keeps a second compiler, the **host twin**: the same `Compiler` type with the host `OS`/`CPU`, its own type table, modules, IR and interpreter. It never generates code.
//!
//! ```text
//! target Compiler                          host twin Compiler (host OS/CPU)
//!   check_run / eval_const_all  --scope-->   check_run_inner_all(mapped scope)
//!   import_host_results <--Operand::Const---  results read back in host layout
//! ```
//!
//! - **Created on demand** by the first `#run,host` (`build_twin`); a cross build makes one. It loads bootstrap modules and the program sources the target was given, which runs the program's top-level `#insert #run`s again, with the host's view. It keeps the result of every constant `#run` written at a file's top level, by file scope and place in the file (`run_once_in_twin`), so a run made during the load is not repeated. A load that fails after compile-time code trapped reports that error; any other failure is reported at the `#run,host` with the reason.
//! - **Scope mapping**: a run is checked in the twin's copy of its file, matched by canonical path and module instance, wherever in the file it is written (a procedure, struct, macro, block with `using`, inserted text). In a file or module only the target loads, the run sees the module's declarations (or the main module's).
//! - **Names**: the twin records the names it looks up during the check (so names an `#insert` makes count, and words in comments do not). The run is refused when it names something that means otherwise where it is written than in the file (a declaration of a procedure, struct or block around it, or a `using`'s member), something the target's copy of the file declares and the host's lacks, or when it makes a `#code` value of its file.
//! - **Shared state**: both compilers share the workspace registry, so `add_build_string`, `compiler_wait_for_message` and friends act on the real workspaces. They also share one append-only source table, but each loads its own copy of a file, so the same file has a different `FileId` in each.
//! - **Results** (`import_host_results` in `sema/host_import.rs`) are converted to the target:
//!   - Types match by declaration (file path, span, name). A type crosses by value only if its layout is identical on both sides; otherwise it is an error naming the type. Return its fields instead.
//!   - `long double` is converted from the host's format to the target's.
//!   - Pointers into frozen data are copied as globals with the objects they reach. A pointer to a program global becomes the target's own global of that name. `*Type_Info` becomes the target's descriptor. A `*void` (or a pointer inside a union) into memory only the interpreter holds becomes null, because a host address would differ from build to build. On a 32-bit host (the browser engine) a union word cannot be told from an integer, so it stays as written. For a 32-bit target (wasm32) the compiler's data for compile-time code (syntax strings, records) is placed in the interpreter's address window so its 4-byte pointers are valid.
//!   - Numbers, strings, arrays and user structs without OS-dependent members flow freely.
//! - Executions, traps and placeholder misses the twin saw are added to the target's counters.
//!
//! ## Changing the host twin
//!
//! - Entry point: `Compiler::run_on_host_twin`, called from `check_run` and `eval_const_all`.
//! - To widen what crosses back, extend `ty`, `value` and `operand` in `sema/host_import.rs`.
//! - The twin is a separate type universe: a `TypeId`, `ProcId`, `ScopeId` or `FileId` from one compiler means nothing in the other. Keep `host_twin.rs` and `host_import.rs` the only places that move values across.
//! - State written by `#run` code lives in the compiler that ran it. Anything compile-time code writes that the program must see belongs in a plain `#run`.
//! - Test a cross build without running it with `-interp -os linux`; `crates/jaic-cli/tests/host_runs.rs` does this.
//!
//! ## Flags and environment
//!
//! No flags. `IS_CROSS_COMPILING` is true when the target `OS` or `CPU` differs from the host's. A `#run,host` the twin cannot run is an error (`run-host-unsupported`) that says why.
//!
//! ## Cost
//!
//! A build without `#run,host` pays nothing. With it, the twin costs a front end (bootstrap modules, the program's imports, bodies reached by `#run`) and no codegen. It parses its own copies of files, since library syntax trees are platform-specific.
//!
//! ## Related code
//!
//! `sema/host_import.rs`, `build/registry.rs`, `interp` (`Host::isolated_host`).
use super::lower::Operand;
use super::scope::{Found, ScopeKind, UsingEntry};
use super::{
    Compiler, Diagnostic, FileInfo, HashMap, HashSet, ModuleId, Options, ProgramSource, Result,
    ScopeId, Span, Sym, TypeId, ast, ir,
};
use crate::diagnostics::{Code, Data};
use crate::ide::Recorder;
use crate::sema::err;

/// Where a cross build keeps its twin.
#[derive(Default)]
pub(crate) struct TwinSlot {
    compiler: Option<Box<Compiler>>,
    /// Why a source added after the twin was made does not load on the host.
    broken: Option<String>,
    /// In the twin: what each constant `#run` it ran gave, by where it is written.
    /// A run the twin made while loading the program (an `#insert #run`) or for the target is
    /// not run again when the other asks for it.
    results: HashMap<RunKey, Vec<Operand>>,
    /// A run is in progress and the twin is out of its slot.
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
    /// Where the run is written here.
    run_scope: ScopeId,
    /// The struct bodies between the run and its file scope, whose fields are not names of
    /// their scopes.
    structs: Vec<ScopeId>,
}

/// A top-level constant `#run`: the file scope it is written in and its byte range there. For one
/// in the text of an `#insert`, its range in the text, then that of the `#insert`, and so on out to
/// the file.
type RunKey = (ScopeId, Vec<(u32, u32)>);

/// Decides from the type of a run expression whether it runs; see `check_run_gated`.
pub(super) type RunGate<'a> = dyn FnMut(&mut Compiler, TypeId) -> bool + 'a;

const OTHER_NAMES: &str = "it names a declaration the program compiled for this machine does not have at \
     file or module scope (a local of the procedure around it, a member of a struct or `using` around it, or \
     one in a branch only the target takes), or makes `#code`";

const FOREIGN_TYPE: &str = "its result's type cannot be brought back to the target";
const LOST: &str = "the host compiler was lost in an earlier failure";

/// Which `using` a name came through: the variable, type or module it brings the members of.
fn using_source(entry: &UsingEntry) -> (u8, u32) {
    match entry {
        UsingEntry::Place {
            entity, ..
        } => (0, entity.0),
        UsingEntry::Type(ty) => (1, ty.0),
        UsingEntry::Module(module, _) => (2, module.0),
        UsingEntry::Filtered(inner, _) => using_source(inner),
    }
}

fn host_run_failed<T>(span: Span, reason: &str) -> Result<T> {
    err(
        Code::RunHostUnsupported,
        span,
        format!("`#run,host` cannot run here: {reason}"),
    )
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

                self.with_open_block(|c| c.check_block_stmts(&mut f, inner, &block.stmts))?;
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
            self.ct.twin.broken = Some(reason.message);
        }
    }

    /// The compiler that ran this cross build's `#run,host` code, if any did: what only that
    /// code reaches shows in its lowered program, not in this one's.
    pub fn host_twin(&self) -> Option<&Compiler> {
        self.ct.twin.compiler.as_deref()
    }

    /// Is this a `#run,host` that has to run apart from the target's compile-time code?
    fn needs_host_twin(&self, flags: &[ast::Ident]) -> bool {
        !self.meta.twin
            && self.is_cross_build()
            && flags.iter().any(|flag| flag.name.as_str() == "host")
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
        options.abi = crate::target::Target::host_abi(os, cpu);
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
        // The interpreter's table of `Code` values matches the program's, entry for entry.
        twin.ct.interp.codes.clone_from(&twin.pr.codes);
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
            Err(mut reason) => {
                twin.hand_back(&mut reason);

                Err((reason, twin.ct.traps != 0))
            }
        }
    }

    /// Run a `#run,host` of a cross build in the twin. `None`: not one, so the run is this
    /// compiler's own.
    pub(super) fn run_on_host_twin(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        flags: &[ast::Ident],
        span: Span,
    ) -> Result<Option<Vec<Operand>>> {
        if !self.needs_host_twin(flags) {
            return Ok(None);
        }

        // `#run,host () { ... }` without a call evaluates to the procedure itself and runs
        // nothing.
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

        if let Some(reason) = &self.ct.twin.broken {
            return host_run_failed(
                span,
                &format!("the program does not load for this machine: {reason}"),
            );
        }

        let twin = match self.ct.twin.compiler.take() {
            Some(twin) => twin,
            None if self.ct.twin.lent => {
                return host_run_failed(
                    span,
                    "it is reached while another `#run,host` of this program is running",
                );
            }
            None => match self.build_twin() {
                Ok(twin) => twin,
                // Compile-time code of the program failed while loading for this machine.
                Err((reason, true)) => return Err(reason),
                Err((reason, false)) => {
                    return host_run_failed(
                        span,
                        &format!(
                            "the program does not load for this machine: {}",
                            reason.message
                        ),
                    );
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
            .is_some_and(|twin| twin.ct.interp.twin_declined)
        {
            return host_run_failed(
                span,
                "it calls a metaprogram procedure that needs the program being built",
            );
        }

        self.ct.twin.compiler = twin;
        result.map(Some)
    }

    fn run_in_twin(
        &mut self,
        slot: &mut Option<Box<Compiler>>,
        scope: ScopeId,
        body: &ast::RunBody,
        span: Span,
    ) -> Result<Vec<Operand>> {
        let Some(twin) = slot.as_deref_mut() else {
            return host_run_failed(span, LOST);
        };
        let Some(mapping) = self.map_scope_to_twin(twin, scope, span) else {
            return host_run_failed(
                span,
                "it is written in a scope that lies in no file, which the host compiler does not see",
            );
        };
        let twin_scope = mapping.twin_scope;
        // A top-level run maps to the twin's copy of its file, where the twin keeps its result.
        let key = self
            .twin_run_key(scope, body, span)
            .map(|(_, places)| (twin_scope, places));

        if let Some(found) = key
            .as_ref()
            .and_then(|key| twin.ct.twin.results.get(key).cloned())
        {
            // The twin ran it while loading the program, or for an earlier request.
            if !found
                .iter()
                .all(|operand| self.can_import_host_type(twin, operand.ty(), span))
            {
                return host_run_failed(span, FOREIGN_TYPE);
            }

            self.load_twin_sources(slot)?;

            let Some(twin) = slot.as_deref_mut() else {
                return host_run_failed(span, LOST);
            };

            return self.import_host_results(twin, found, span);
        }

        let nested = self.meta.perf.running();

        self.ct.interp.lend_budget(&mut twin.ct.interp, nested);
        let before = (
            twin.ct.executions,
            twin.ct.traps,
            twin.epochs.placeholder_misses,
        );
        let mut declined = None;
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

                declined = if !agrees {
                    Some(OTHER_NAMES)
                } else if !self.can_import_host_type(twin, ty, span) {
                    Some(FOREIGN_TYPE)
                } else {
                    None
                };
                declined.is_none()
            };
            twin.check_run_gated(twin_scope, body, None, span, Some(&mut gate))
        };

        twin.ct.twin.recording = false;

        // A run that needed no execution (a constant, a type) has no gate to ask.
        if !gated && result.is_ok() && !self.references_agree(twin, &mapping, codes_before) {
            declined = Some(OTHER_NAMES);
        }

        if let Some(reason) = declined {
            return host_run_failed(span, reason);
        }

        self.ct.interp.take_back_budget(&twin.ct.interp);
        // A retry decision must see that code ran, and what it was waiting for.
        self.ct.executions += twin.ct.executions - before.0;
        self.ct.traps += twin.ct.traps - before.1;
        self.epochs.placeholder_misses += twin.epochs.placeholder_misses - before.2;
        self.load_twin_sources(slot)?;

        let Some(twin) = slot.as_deref_mut() else {
            return host_run_failed(span, LOST);
        };

        match result {
            Ok(operands) => {
                self.meta.perf.twin_runs += 1;

                if let Some(key) = key {
                    twin.ct.twin.results.insert(key, operands.clone());
                }

                self.import_host_results(twin, operands, span)
            }
            Err(mut diagnostic) => {
                twin.hand_back(&mut diagnostic);

                Err(diagnostic)
            }
        }
    }

    /// Ready `d`, found by this twin, for the target compiler to report: the scope, module,
    /// operator or local it names is an index of the twin's own tables, so the suggestion is worked
    /// out here.
    fn hand_back(&self, d: &mut Diagnostic) {
        if let Some(suggested) = self.with_name_suggestion(d) {
            *d = suggested;
        }

        if matches!(
            d.data,
            Data::Scope(_) | Data::Module(_) | Data::Operator(_) | Data::Local(_)
        ) {
            d.data = Data::None;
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
    /// file. The two compilers number files apart, so no file is part of it.
    fn twin_run_key(&self, scope: ScopeId, body: &ast::RunBody, span: Span) -> Option<RunKey> {
        self.top_level_file_scope(scope)
            .filter(|_| matches!(body, ast::RunBody::Expr(_)))
            .map(|file| {
                let mut places = vec![(span.start, span.end)];
                let mut at = span.file;

                while let Some(site) = self.src.insert_sites.get(&at) {
                    places.push((site.start, site.end));
                    at = site.file;
                }

                (file, places)
            })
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

        if let Some(found) = key.as_ref().and_then(|key| self.ct.twin.results.get(key)) {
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
                        "add_build_string: a module scope cannot be named from a `#run,host`",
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

    /// The twin's scope that stands for `scope`: that of its file. What the scopes between them
    /// declare or bring in, the run may not use (`references_agree`).
    fn map_scope_to_twin(
        &mut self,
        twin: &mut Compiler,
        scope: ScopeId,
        span: Span,
    ) -> Option<TwinMapping> {
        let mut current = scope;
        let mut structs = Vec::new();

        loop {
            let found = self.scope(current);

            match found.kind {
                ScopeKind::File => break,
                ScopeKind::Block | ScopeKind::Proc | ScopeKind::Macro | ScopeKind::StructParams => {
                    current = found.parent?;
                }
                ScopeKind::Struct(_) => {
                    structs.push(current);
                    current = found.parent?;
                }
                ScopeKind::Module | ScopeKind::Root => return None,
            }
        }

        let (path, module) = {
            let info = self.src.file_of_scope(current)?;
            (info.path.clone(), info.module)
        };
        // A module only the target imports has no counterpart either.
        let twin_module = self
            .map_module_to_twin(twin, module)
            .or(twin.ns.main_module)?;
        let loaded = twin
            .src
            .files
            .iter()
            .find(|file: &&FileInfo| file.module == twin_module && file.path == path)
            .map(|file| file.scope);
        // A file the twin did not load is one the host program does not have, such as an
        // OS-specific file behind an `#if`. Loading it would hand the twin the target's
        // libraries and declarations, so the run sees the module's declarations only.
        let twin_scope = loaded.unwrap_or_else(|| {
            let module_scope = twin.ns.modules[twin_module.0 as usize].scope;

            twin.new_scope(
                ScopeKind::File,
                Some(module_scope),
                twin_module,
                Some(span.file),
            )
        });

        Some(TwinMapping {
            twin_scope,
            file_scope: current,
            run_scope: scope,
            structs,
        })
    }

    /// Whether the run the twin just checked means the same here. It does when each name means
    /// here what it means in the file (the twin sees only that, so nothing a procedure, struct or
    /// `using` around the run declares or brings in), it names nothing the
    /// target's copy of the file or its modules declares and the host's copy lacks (an `#if`
    /// branch only the target takes), and makes no `#code` of the file, which names a scope of this
    /// program. A module's `#code` that the run is the first to use (a constant, code the module
    /// inserts) is the twin's own.
    /// The names are the lookups the twin made while checking, so names an `#insert` made count
    /// and a word in a comment does not.
    fn references_agree(
        &mut self,
        twin: &Compiler,
        mapping: &TwinMapping,
        codes_before: usize,
    ) -> bool {
        let run_file = twin.file_scope_of(mapping.twin_scope);

        if twin.pr.code_scopes[codes_before..]
            .iter()
            .any(|&scope| twin.file_scope_of(scope) == run_file)
        {
            return false;
        }

        let shadowed = twin.ct.twin.references.iter().any(|&name| {
            mapping.structs.iter().any(|scope| {
                self.ty
                    .field_declarations
                    .get(scope)
                    .is_some_and(|fields| fields.contains_key(&name))
            }) || !self.means_the_same(mapping.run_scope, mapping.file_scope, name)
        });

        if shadowed {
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
            !declared(self, mapping.file_scope, name) || declared(twin, mapping.twin_scope, name)
        })
    }

    /// Whether `name` looked up from `inner` finds what it finds from `outer`. Nothing pending
    /// is expanded for the question: that could run code.
    fn means_the_same(&mut self, inner: ScopeId, outer: ScopeId, name: Sym) -> bool {
        if inner == outer {
            return true;
        }

        let expansion = std::mem::replace(&mut self.epochs.lookup_without_expansion, true);
        let found = (self.lookup_full(inner, name), self.lookup_full(outer, name));

        self.epochs.lookup_without_expansion = expansion;

        match found {
            (Ok(Found::Entities(a)), Ok(Found::Entities(b))) => a[..] == b[..],
            (Ok(Found::Using(a, x)), Ok(Found::Using(b, y))) => {
                x == y && using_source(&a) == using_source(&b)
            }
            _ => false,
        }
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
