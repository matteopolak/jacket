//! Whole-program compilation: load Preload, `Runtime_Support` and the main
//! file, run top-level directives, and lower everything reachable from the
//! exported entry points.
use std::path::Path;
use std::sync::Arc;

use super::scope::{EntityId, EntityKind, EntityState, Resolved, ScopeKind};
use super::{
    BootstrapModule, Compiler, DeadCode, Diagnostic, FileId, ModuleId, PathBuf, PreludeType,
    ProcId, Result, ScopeId, Span, Sym, TypeId, Value, ast, err, err_help, ir, procs, value,
};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::lang_items;
use crate::sema::Diagnostics;
use crate::target::{TargetCpu, TargetOs};
use crate::types::TypeKind;

/// One input of a program: a file on the import file system or source text.
#[derive(Clone, Debug)]
pub enum ProgramSource {
    /// A file on the import file system.
    File(std::path::PathBuf),
    /// Source text with no file behind it.
    String(String),
    /// Source text that jaic writes itself (the settings prelude, the WASI runtime import, the `+Plugin`
    /// metaprogram). Unlike [`ProgramSource::String`] it may import the standard library's `internal/`
    /// modules.
    Generated(String),
    /// Source text added to a module of the workspace (`add_build_string` with a message).
    ModuleString(String, u32),
    /// Source added using a FILE message as the lexical scope selector.
    FileString(String, FileId),
    /// Source added to the running compiler using one of its Code values.
    CodeString(String, value::CodeId),
}

/// How many functions, globals and foreign symbols the program had at one point.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProgramMark {
    pub(super) funcs: usize,
    pub(super) globals: usize,
    pub(super) foreigns: usize,
}

/// The program a tool checks a module in: nothing but an empty entry point.
pub(super) const MODULE_ROOT_STUB: &str = "main :: () {}";

/// The parameters `Runtime_Support` is loaded with: what the options say about the entry point,
/// initialization and backtraces.
pub(super) fn runtime_support_params(options: &super::Options) -> Vec<(Sym, Value, TypeId)> {
    vec![
        (
            Sym::intern("DEFINE_SYSTEM_ENTRY_POINT"),
            Value::Bool(options.defines_system_entry_point()),
            TypeId::BOOL,
        ),
        (
            Sym::intern("DEFINE_INITIALIZATION"),
            Value::Bool(options.runtime_initialization()),
            TypeId::BOOL,
        ),
        (
            Sym::intern("ENABLE_BACKTRACE_ON_CRASH"),
            Value::Bool(options.backtrace_on_crash()),
            TypeId::BOOL,
        ),
    ]
}

impl Compiler {
    /// Load the bootstrap modules (Preload, `Runtime_Support`).
    pub fn load_bootstrap(&mut self) -> Result<()> {
        let span = Span::NONE;

        if let Some(preload) = self.options.preload().clone() {
            let m = self.load_module(lang_items::modules::PRELUDE, &preload, Vec::new(), span)?;

            self.ns.preload = Some(m);
        }

        if self.options.runtime_support() {
            let Some(entry) = self.runtime_support_entry() else {
                return err(
                    Code::RuntimeConfigurationInvalid,
                    span,
                    "Runtime_Support module not found on the import path",
                );
            };
            let params = self.runtime_support_params();
            let m =
                self.load_module(BootstrapModule::RuntimeSupport.name(), &entry, params, span)?;

            self.ns.runtime_support = Some(m);
            self.prepare_interpreter_assertion(span)?;
        }

        Ok(())
    }

    /// The parameters `Runtime_Support` is loaded with.
    pub fn runtime_support_params(&self) -> Vec<(Sym, Value, TypeId)> {
        runtime_support_params(&self.options)
    }

    /// Starts the parse workers on the files this compile loads first.
    fn start_parse_ahead(&mut self, sources: &[ProgramSource]) {
        if !self.ed.allows_parse_ahead() || self.src.ahead.is_some() || !self.src.fs.is_native() {
            return;
        }

        let mut roots: Vec<PathBuf> = Vec::new();

        roots.extend(self.options.preload().clone());

        if self.options.runtime_support() {
            roots.extend(self.runtime_support_entry());
        }

        for source in sources {
            if let ProgramSource::File(path) = source {
                roots.push(path.clone());
            }
        }

        let lints = self.ed.marks.is_some();

        self.src.ahead = crate::parse_ahead::ParseAhead::start(&self.options, roots, lints);
    }

    /// Compile a program whose main file is `path`.
    pub fn compile_program(&mut self, path: &Path) -> Result<()> {
        self.compile_sources(&[ProgramSource::File(path.to_path_buf())])
    }

    /// Compile a program made of several files and source strings, all loaded
    /// into the main module (a workspace's `add_build_file`/`add_build_string`).
    pub fn compile_sources(&mut self, sources: &[ProgramSource]) -> Result<()> {
        self.begin_sources(sources)?;
        self.finish_program()
    }

    /// Load the bootstrap modules and `sources`, then run every top-level
    /// directive: the program is parsed and its compile-time code has run.
    pub fn begin_sources(&mut self, sources: &[ProgramSource]) -> Result<()> {
        let result = self.prepare_sources(sources).and_then(|()| self.settle());
        self.diag.with_deferred_errors(result)
    }

    /// `begin_sources` in two parts, so that what the sources declare can be announced before any
    /// of their compile-time code runs: this loads them, `settle_parsed` runs them.
    pub fn parse_sources(&mut self, sources: &[ProgramSource]) -> Result<()> {
        let result = self.prepare_sources(sources);

        self.diag.with_deferred_errors(result)
    }

    /// Decide the `#exists` conditions that wait for a name a metaprogram may still add: nothing
    /// else can progress, so the names it did not add do not exist. Code added later is asked
    /// again.
    pub fn decide_waiting_exists(&mut self) -> Result<()> {
        self.epochs.exists_decided = true;

        let result = self.settle();

        self.epochs.exists_decided = false;
        self.diag.with_deferred_errors(result)
    }

    /// Settle the sources `parse_sources` loaded, and any added since.
    pub fn settle_parsed(&mut self) -> Result<()> {
        let result = self.settle();

        self.diag.with_deferred_errors(result)
    }

    /// Load bootstrap and program declarations without settling top-level code or
    /// lowering program exports. Tools may expand imports to discover configured modules,
    /// then add further sources before `settle` and `finish_program`. In particular,
    /// all module context extensions must be present before compile-time execution.
    pub fn prepare_sources(&mut self, sources: &[ProgramSource]) -> Result<()> {
        self.ed.selected_entry = if self.ed.is_live() {
            sources.iter().find_map(|source| match source {
                ProgramSource::File(path) => Some(self.src.canon(path)),
                _ => None,
            })
        } else {
            None
        };
        self.start_parse_ahead(sources);
        self.load_bootstrap()?;
        let m = self.new_module("main", None, Vec::new());

        self.ns.main_module = Some(m);

        for source in sources {
            self.add_source(source)?;
        }

        Ok(())
    }

    /// Compile the module whose entry file is `entry` as the program a tool checks it in: an
    /// empty `main` plus `extra`, then the import `stub` loads the module (see
    /// `project::module_root_stub`) unless the bootstrap already imported it. The bootstrap
    /// imports are discovered before the module is added, since their dependencies may carry
    /// required parameters; nothing runs or finishes before the module is in, either of which
    /// could freeze `Context` before the module registers its extensions. Every procedure of
    /// the module is checked, called or not.
    pub fn compile_module_root(
        &mut self,
        entry: &Path,
        stub: &Path,
        extra: &[ProgramSource],
    ) -> Result<()> {
        let sources: Vec<_> = std::iter::once(ProgramSource::String(MODULE_ROOT_STUB.into()))
            .chain(extra.iter().cloned())
            .collect();

        self.prepare_sources(&sources)?;
        self.expand_all()?;
        let entry = self.src.canon(entry);
        let loaded = self.ns.modules.iter().any(|module| {
            module
                .path
                .as_ref()
                .is_some_and(|path| self.src.canon(path) == entry)
        });

        if !loaded {
            self.add_source(&ProgramSource::File(stub.to_path_buf()))?;
        }

        self.settle()?;
        self.finish_program()
    }

    /// Load one more file or string into the main module; `settle` runs it.
    pub fn add_source(&mut self, source: &ProgramSource) -> Result<()> {
        self.share_source_with_twin(source);
        self.add_source_local(source)
    }

    /// `add_source` without telling the host twin.
    pub(super) fn add_source_local(&mut self, source: &ProgramSource) -> Result<()> {
        let Some(m) = self.ns.main_module else {
            return err(
                Code::InternalError,
                Span::NONE,
                "internal compiler error: no main module to add sources to",
            );
        };

        self.src.added += 1;

        match source {
            ProgramSource::File(path) => self.load_file(path, m, Span::NONE),
            ProgramSource::String(text) | ProgramSource::Generated(text) => {
                let label = format!("added string {}", self.src.added);
                let scope = self.ns.modules[m.0 as usize].scope;
                let generated = matches!(source, ProgramSource::Generated(_));

                self.load_string_from(&label, text, scope, generated)
            }
            ProgramSource::ModuleString(text, module) => {
                let label = format!("added string {}", self.src.added);
                self.load_string(&label, text, ModuleId(*module))
            }
            ProgramSource::FileString(text, file) => {
                let Some(scope) = self
                    .src
                    .files
                    .iter()
                    .find(|f| f.id == *file)
                    .map(|f| f.scope)
                else {
                    return err_help(
                        Code::BuildStringScopeInvalid,
                        Span::NONE,
                        "add_build_string: file scope does not belong to this workspace",
                        "pass the file of a message this workspace received",
                    );
                };
                let label = format!("added file string {}", self.src.added);

                self.load_string_in_scope(&label, text, scope)
            }
            ProgramSource::CodeString(text, code) => {
                self.adopt_made_codes();
                let Some(&scope) = self.pr.code_scopes.get(code.0 as usize) else {
                    return err_help(
                        Code::BuildStringScopeInvalid,
                        Span::NONE,
                        "add_build_string: Code scope does not belong to this workspace",
                        "pass a `Code` value this workspace created",
                    );
                };
                let label = format!("added code string {}", self.src.added);

                self.load_string_in_scope(&label, text, scope)
            }
        }
    }

    /// Expand declarations and run pending top-level directives.
    pub fn settle(&mut self) -> Result<()> {
        self.expand_all()?;
        self.apply_pokes()?;
        self.run_top_level()?;
        self.run_deferred_struct_modifies()
    }

    /// `settle`, with the bodies a metaprogram replaced lowered again once the new sources are
    /// expanded (they may use what those declare) and before the `#run`s that call them.
    pub fn settle_relowering(&mut self) -> Result<()> {
        self.expand_all()?;
        self.apply_pokes()?;
        self.relower_modified()?;
        self.run_top_level()?;
        self.run_deferred_struct_modifies()
    }

    /// Load sources that compile-time code added to this compiler's own
    /// workspace (`add_build_string(s)` from inside a `#run`).
    pub(super) fn pull_workspace_sources(&mut self) -> Result<bool> {
        if self.meta.twin {
            return self.pull_sources_for_twin();
        }

        let Some(workspaces) = self.ct.interp.workspaces() else {
            return Ok(false);
        };
        let added = crate::build::take_own_sources(&workspaces, self.meta.workspace);

        if added.is_empty() {
            return Ok(false);
        }

        for source in &added {
            self.add_source(source)?;
        }

        self.expand_all()?;
        Ok(true)
    }

    /// Lower everything reachable from the program's exports.
    pub fn finish_program(&mut self) -> Result<()> {
        let result = self
            .finish_program_inner()
            .and_then(|()| self.fail_on_rejections())
            .and_then(|()| self.check_asm_target());

        self.diag.with_deferred_errors(result)
    }

    /// An `#asm` block that goes into the program must be the target's. One that only compile
    /// time runs is computed by the interpreter, on any machine.
    fn check_asm_target(&self) -> Result<()> {
        let cpu = self.options.cpu();
        let Some(block) = self.out.asm_blocks_in_program().into_iter().find(|block| {
            cpu != if block.source.arm {
                TargetCpu::Arm64
            } else {
                TargetCpu::X64
            }
        }) else {
            return Ok(());
        };
        let span = self
            .pr
            .asm_spans
            .get(&(Arc::as_ptr(&block) as usize))
            .copied()
            .unwrap_or(Span::NONE);
        let (written, guard) = if block.source.arm {
            ("arm64", ".ARM64")
        } else {
            ("x86-64", ".X64")
        };

        err_help(
            Code::AsmTargetMismatch,
            span,
            format!(
                "this `#asm` block is {written} and the program is built for {}",
                crate::target::target_name(self.options.os, self.options.cpu)
            ),
            format!("put it in `#if CPU == {guard}`, with a plain path in the `else`"),
        )
    }

    /// Fail with the first construct recorded by `reject`, taking it off the list the others
    /// are printed from.
    fn fail_on_rejections(&mut self) -> Result<()> {
        let first = self
            .diag
            .warnings
            .iter()
            .position(|d| d.severity == crate::diagnostics::Severity::Error);

        match first {
            Some(index) => Err(Box::new(self.diag.warnings.remove(index))),
            None => Ok(()),
        }
    }

    /// Lower the procedures reachable from the program's exports, without generating
    /// the program: their bodies may declare more (`#insert,scope(...)`) for a
    /// metaprogram to see before it stops adding code.
    /// Lenient: a body that fails (it may need a `#placeholder` the metaprogram defines
    /// later) stays queued, and `finish_program` reports it if it still fails.
    pub fn lower_reachable(&mut self) {
        let _ = self.lower_reachable_inner(true);
    }

    /// False when there is no program to lower.
    fn lower_reachable_inner(&mut self, lenient: bool) -> Result<bool> {
        self.refresh_entry_point();
        // A program made only of `#run`/`#assert` directives has nothing to lower.
        let Some(m) = self.ns.main_module else {
            return Ok(false);
        };
        let scope = self.ns.modules[m.0 as usize].scope;
        let has_entry = !self
            .lookup(scope, Sym::intern(self.options.entry_point()))?
            .is_empty();
        let mut i = 0;

        while i < self.ns.export_entities.len() {
            let e = self.ns.export_entities[i];
            let resolved = self.resolve_entity(e)?;

            self.module_asm_text(e, &resolved)?;
            i += 1;
        }

        self.collect_module_asm()?;
        // A freestanding program, or a shared library, with no entry point still has code to
        // lower when it exports procedures: it starts at a symbol of its own. A hosted
        // executable starts at the runtime's `main`, which calls the entry point, so without
        // one (only `#run` and `#assert` directives) there is nothing to lower.
        let starts_by_itself = (self.options.os() == TargetOs::None || self.writes_a_library())
            && !self.pr.exports.is_empty();

        if !has_entry && !starts_by_itself {
            return Ok(false);
        }

        let mut i = 0;

        while i < self.pr.exports.len() {
            let p = self.pr.exports[i];

            self.proc_func(p, self.proc(p).span)?;
            i += 1;
        }

        if let Some(workspaces) = self.ct.interp.workspaces() {
            for header in crate::build::take_live_requests(&workspaces, self.meta.workspace) {
                self.make_procedure_live(header);
            }
        }

        let mut i = 0;

        while i < self.pr.live_procs.len() {
            let p = self.pr.live_procs[i];

            i += 1;

            if self.proc(p).is_poly || self.proc(p).is_macro {
                continue;
            }

            self.proc_func(p, self.proc(p).span)?;
        }

        if lenient {
            // A metaprogram looks for procedures by their notes (`@glsl`, `@thread`) whether
            // or not the program calls them: lower those whose headers it was shown. Only the
            // program's own files count; a noted procedure in an imported module stays unchecked
            // until something calls it (Vk-Engine's `Common` has an uncalled `@PrintLike`
            // procedure whose body names a procedure that does not exist).
            let noted: Vec<ProcId> = (self.meta.export.pending_procs())
                .filter(|&p| {
                    let proc = self.proc(p);

                    Some(self.scope(proc.scope).module) == self.ns.main_module
                        && (!proc.lit.header.notes.is_empty()
                            || self.pr.proc_decl_notes.contains_key(&p))
                })
                .collect();

            for p in noted {
                let _ = self.proc_func(p, self.proc(p).span);
            }

            self.lower_ready_bodies();
        } else {
            self.drain_bodies()?;
        }

        Ok(true)
    }

    /// Whether the top-level program is built as a shared library (`-shared`).
    fn writes_a_library(&self) -> bool {
        let Some(workspaces) = self.ct.interp.workspaces() else {
            return false;
        };

        workspaces.borrow().top_level_settings().output_type
            == crate::builtin_keys::OutputType::DynamicLibrary
    }

    /// Whether the top-level program turned its output off (`do_output = false`).
    fn writes_no_program(&self) -> bool {
        let Some(workspaces) = self.ct.interp.workspaces() else {
            return false;
        };
        let settings = workspaces.borrow().top_level_settings();

        !settings.do_output || settings.output_type == crate::builtin_keys::OutputType::NoOutput
    }

    /// Overload sets of the program's own files are checked even when nothing calls them.
    pub(crate) fn check_declared_overloads(&mut self) -> Result<()> {
        let Some(m) = self.ns.main_module else {
            return Ok(());
        };
        let mut sets: Vec<Vec<EntityId>> = Vec::new();

        for index in 0..self.ns.scopes.len() {
            let id = ScopeId(index as u32);

            if self.scope(id).module != m {
                continue;
            }

            for ids in self.scope_all_names(id).values() {
                if ids.len() > 1 {
                    sets.push(ids.to_vec());
                }
            }
        }

        // Declaration order: the first set that fails is the one reported.
        sets.sort_unstable_by_key(|ids| self.declaration_key(ids[0]));

        // An editor hears of the first as well, and of every name that clashes.
        let mut first = Ok(());

        for ids in sets {
            let checked = self.check_identical_overloads(&ids);

            if self.ed.facts().is_none() {
                checked?;
            } else {
                first = first.and(checked);
            }
        }

        first
    }

    fn finish_program_inner(&mut self) -> Result<()> {
        // No more code is coming: items still waiting for a `#placeholder` fail now.
        self.epochs.placeholders_final = true;
        self.settle()?;
        self.flush_deferred_infos(crate::sema::Span::NONE, super::typeinfo::InfoFlush::End)?;
        // Every body something lowered refers to is checked, also when no `main` reaches it:
        // a procedure that only compile-time code calls, on a branch that never ran, is still
        // part of the program.
        let lowered = match self
            .lower_reachable_inner(false)
            .and_then(|lowered| self.drain_bodies().map(|()| lowered))
        {
            Ok(lowered) => lowered,
            // A program its own metaprogram never writes can reach code that waits on a
            // `#placeholder` only the metaprogram's unrun branch would define.
            Err(error)
                if self.writes_no_program() && error.code == Code::PlaceholderNeverDefined =>
            {
                false
            }
            Err(error) => return Err(error),
        };

        // A program with no `main` writes no executable: the CLI says so when one is wanted
        // (`lacks_main`).
        self.finish_pending_entry()?;

        self.check_declared_structs()?;

        // A clash of overloads is the program's error. An editor keeps the compile and edits it,
        // so there the rest is checked all the same.
        let clash = self.check_declared_overloads();

        if self.ed.facts().is_none() {
            clash?;

            return self.finish_checked(lowered);
        }

        let rest = self.finish_checked(lowered);

        clash.and(rest)
    }

    /// What is left of `finish_program` once every declaration is checked.
    fn finish_checked(&mut self, lowered: bool) -> Result<()> {
        self.reject_main_returning_a_value();

        if lowered {
            self.fill_runtime_info()?;
        }

        // Last: the runtime information above lists only what the program reaches.
        // Body-only imports can register header contracts and further top-level
        // work. Settle those dependencies normally, then check anything that
        // work declared, until body checking discovers no more module scopes.
        loop {
            self.settle()?;
            self.check_unreferenced()?;

            if self.ns.unsettled.is_empty() {
                break;
            }
        }

        // Types used while checking the last bodies may have unparked layout checks.
        self.run_top_level()?;

        // Root workspace setters may have changed target initialization options
        // while settling or lowering. Update the private target data last.
        self.finalize_runtime_configuration()
    }

    /// Type-check the declarations that nothing the program reaches names but that
    /// `Build_Options.dead_code_elimination` still wants checked: by default everything declared
    /// in the program's own files (globals, constants, struct constants, nested and top-level
    /// procedure bodies), with `.NONE` the modules' too. Polymorphic procedures and macros wait
    /// for a use, as always. Declarations and bodies are checked in creation order, so the first
    /// error reported does not depend on hashing. The code this lowers is dropped from compiled
    /// output unless reachable code uses it (`drop_unreferenced_code`).
    fn check_unreferenced(&mut self) -> Result<()> {
        // The program may have set its own workspace's options while it compiled.
        if let Some(workspaces) = self.ct.interp.workspaces()
            && let Some(mode) = crate::build::dead_code_setting(&workspaces, self.meta.workspace)
        {
            self.options.dead_code = mode;
        }

        if self.options.dead_code() == DeadCode::All {
            return Ok(());
        }

        self.out.unreferenced_from.get_or_insert(ProgramMark {
            funcs: self.out.program.funcs.len(),
            globals: self.out.program.globals.len(),
            foreigns: self.out.program.foreigns.len(),
        });
        // Checking creates more of both (a body's nested procedures, the declarations of an
        // `#insert`): go on until a round finds nothing new.
        let (mut entity_index, mut proc_index) = (0, 0);

        while entity_index < self.ns.entities.len() || proc_index < self.pr.procs.len() {
            while entity_index < self.ns.entities.len() {
                let id = EntityId(entity_index as u32);

                entity_index += 1;

                if self.unreferenced_entity_wanted(id)
                    && !self.in_probed_expansion(self.entity(id).scope)
                {
                    // A struct constant may name the struct's members (`size_of(type_of(info))`),
                    // which are only known while or after the struct is laid out; a use of the
                    // struct lays it out first, so do the same here.
                    let scope = self.entity(id).scope;

                    if let ScopeKind::Struct(t) = self.scope(scope).kind
                        && let TypeKind::Struct(s) = self.ty.types.kind(t).clone()
                    {
                        let span = self.entity(id).span;

                        self.layout_struct(s, span)?;
                    }

                    let resolved = self.resolve_entity(id)?;

                    if matches!(self.scope(scope).kind, ScopeKind::Proc | ScopeKind::Block) {
                        self.check_body_struct(id, &resolved)?;
                    }
                }
            }

            let queued = self.pr.body_queue.len();

            while let Some(id) = self.pr.next_from(&mut proc_index) {
                self.check_unreferenced_proc(id)?;
            }

            // All at once, since one body may use what another declares (`#insert,scope`), and
            // in creation order: the queue is taken from the back.
            self.pr.body_queue[queued..].reverse();
            self.drain_bodies()?;
        }

        Ok(())
    }

    /// Whether unreferenced declarations of `module` are type-checked.
    fn checks_unreferenced_in(&self, module: ModuleId) -> bool {
        match self.options.dead_code() {
            DeadCode::None => true,
            DeadCode::ModulesOnly => self.is_checked_whole(module),
            DeadCode::All => false,
        }
    }

    /// Whether `module` is the program's own, or one to check as if it were.
    fn is_checked_whole(&self, module: ModuleId) -> bool {
        Some(module) == self.ns.main_module
            || self.options.check_unused_in().is_some_and(|dir| {
                // The compiler's own declarations are in no module.
                self.ns
                    .modules
                    .get(module.0 as usize)
                    .and_then(|m| m.path.as_ref())
                    .is_some_and(|path| path.starts_with(dir))
            })
    }

    /// Whether the structs of `module` are laid out though nothing names them: the program's
    /// own always (`.ALL` drops them from the output, not the check), the others under `.NONE`.
    fn checks_declared_structs_in(&self, module: ModuleId) -> bool {
        self.options.dead_code() == DeadCode::None || self.is_checked_whole(module)
    }

    fn unreferenced_entity_wanted(&self, id: EntityId) -> bool {
        let e = self.entity(id);
        let EntityKind::Decl {
            decl, ..
        } = &e.kind
        else {
            return false;
        };

        if !matches!(e.state, EntityState::Unresolved) {
            return false;
        }

        let scope = self.scope(e.scope);

        if self.ns.abandoned_scopes.contains(&e.scope)
            || !self.checks_unreferenced_in(scope.module)
            || self.inside_instance(e.scope)
        {
            return false;
        }

        let is_const = decl.kind == ast::DeclKind::Const;

        match scope.kind {
            // Globals and constants alike.
            ScopeKind::Module | ScopeKind::File => true,
            // Struct constants; members are checked by laying the struct out.
            ScopeKind::Struct(_) => is_const,
            // A body's constants, used or not; its variables are checked as statements.
            ScopeKind::Proc | ScopeKind::Block => is_const,
            ScopeKind::Root | ScopeKind::StructParams | ScopeKind::Macro => false,
        }
    }

    /// Is `scope` part of a polymorphic instance (a struct's or a procedure's) or of a macro
    /// expansion? What is declared there is checked as that instance is used.
    pub(crate) fn inside_instance(&self, mut scope: ScopeId) -> bool {
        loop {
            let s = self.scope(scope);

            match s.kind {
                ScopeKind::Macro | ScopeKind::StructParams => return true,
                ScopeKind::Struct(t) => {
                    if let TypeKind::Struct(st) = self.ty.types.kind(t)
                        && self.ty.types.struct_info(*st).poly_parent.is_some()
                    {
                        return true;
                    }
                }
                ScopeKind::Proc => {
                    if s.proc.is_some_and(|p| self.proc(p).bindings.is_some()) {
                        return true;
                    }
                }
                ScopeKind::Module | ScopeKind::File | ScopeKind::Root => return false,
                ScopeKind::Block => {}
            }

            match s.parent {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }

    /// Check one procedure nothing called: its header, and queue its body unless it is
    /// polymorphic or a macro.
    fn check_unreferenced_proc(&mut self, id: ProcId) -> Result<()> {
        let p = self.proc(id);

        if p.is_macro
            && p.lit.header.foreign.is_some()
            && self.checks_unreferenced_in(self.scope(p.scope).module)
        {
            return err(
                Code::ProcMacroForeign,
                p.span,
                format!(
                    "macro `{}` cannot be `#foreign`: it is expanded at the call, so it has no symbol to link",
                    p.name
                ),
            );
        }

        if p.is_macro
            && p.bindings.is_none()
            && p.target.is_none()
            && self.ed.is_live()
            && self.checks_unreferenced_in(self.scope(p.scope).module)
        {
            self.ide_note_unchecked_header(id);
        }

        let p = self.proc(id);

        if p.is_macro
            || p.bindings.is_some()
            || p.target.is_some()
            || p.body_state != procs::BodyState::NotNeeded
            || !self.checks_unreferenced_in(self.scope(p.scope).module)
            || self.inside_instance(p.scope)
        {
            return Ok(());
        }

        let span = p.span;

        self.refresh_implicit_poly(id)?;

        if self.proc(id).is_poly {
            if self.ed.is_live() {
                self.ide_note_unchecked_header(id);
            }

            return Ok(());
        }

        if !self.proc(id).lit.has_body() {
            // `#foreign`, `#compiler`, `#intrinsic`: only the types. Reserving a target would
            // add a foreign symbol (and link its library).
            self.signature(id, span)?;
            return Ok(());
        }

        if self.waits_for_a_call(id) {
            self.signature(id, span)?;
            return Ok(());
        }

        self.proc_func(id, span)?;
        Ok(())
    }

    /// Whether the body of unreferenced procedure `id` is left alone until something calls it: a
    /// procedure that a file-scope `#insert` declares has its header checked at once, but not
    /// its body, so generated overloads nothing uses may name things that do not exist. Only
    /// the default `dead_code_elimination` leaves them; `.NONE` checks every body.
    fn waits_for_a_call(&self, id: ProcId) -> bool {
        let p = self.proc(id);

        self.options.dead_code() == DeadCode::ModulesOnly
            && matches!(
                self.scope(p.scope).kind,
                ScopeKind::Module | ScopeKind::File
            )
            && self.src.insert_depth.contains_key(&p.span.file)
    }

    /// Lay out every top-level struct and union declaration, also those nothing uses, and
    /// check their member defaults.
    /// Jai type-checks all declarations (dead-code elimination only skips procedure
    /// bodies), so a member typed by an undefined name, or a default of the wrong type, is an
    /// error even in a struct the program never touches; demand-driven checking alone would
    /// miss it.
    /// Polymorphic structs are checked per instance, when one is made.
    /// Only where `checks_declared_structs_in` says; the others are laid out when named.
    fn check_declared_structs(&mut self) -> Result<()> {
        let mut index = 0;

        while index < self.ns.entities.len() {
            let id = EntityId(index as u32);

            index += 1;
            let e = self.entity(id);

            if !matches!(
                self.scope(e.scope).kind,
                ScopeKind::Module | ScopeKind::File | ScopeKind::Root
            ) || !self.checks_declared_structs_in(self.scope(e.scope).module)
            {
                continue;
            }

            let EntityKind::Decl {
                decl, ..
            } = &e.kind
            else {
                continue;
            };
            // A library file's parse leaves the value for later; it is read now.
            let scope = e.scope;
            let decl = decl.clone();

            self.parse_decl_value(scope, &decl)?;

            if !Self::declares_plain_struct(&decl) {
                continue;
            }

            let resolved = self.resolve_entity(id)?;

            self.check_struct_constant(id, &resolved)?;
        }

        Ok(())
    }

    fn declares_plain_struct(decl: &ast::Decl) -> bool {
        decl.kind == ast::DeclKind::Const
            && matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Struct(lit)) if lit.params.is_empty()
            )
    }

    /// Lay out the struct that the body constant `id` declares, though nothing may name it.
    fn check_body_struct(&mut self, id: EntityId, resolved: &Resolved) -> Result<()> {
        let EntityKind::Decl {
            decl, ..
        } = &self.entity(id).kind
        else {
            return Ok(());
        };

        if Self::declares_plain_struct(decl) {
            self.check_struct_constant(id, resolved)?;
        }

        Ok(())
    }

    fn check_struct_constant(&mut self, id: EntityId, resolved: &Resolved) -> Result<()> {
        if let Resolved::Const {
            value: Value::Type(t),
            ..
        } = resolved
            && let TypeKind::Struct(s) = self.ty.types.kind(*t).clone()
        {
            let span = self.entity(id).span;

            self.layout_struct(s, span)?;
            // Member defaults are otherwise evaluated when a value is first made.
            self.default_initializer(*t, span)?;
        }

        Ok(())
    }

    /// The program may have named its own entry point (`set_build_options` with
    /// `entry_point_name`) while it compiled.
    fn refresh_entry_point(&mut self) {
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

    /// The exported IR function named `name` (e.g. `"main"`).
    pub fn exported_func(&self, name: &str) -> Option<ir::FuncId> {
        self.pr
            .exports
            .iter()
            .find(|&&p| self.proc(p).export.as_deref() == Some(name))
            .and_then(|&p| match self.proc(p).target {
                Some(procs::ProcTarget::Func(f)) => Some(f),
                _ => None,
            })
    }

    /// Tell the interpreter where `context.stack_trace` is and how to name source files.
    pub(super) fn enable_stack_traces(&mut self, span: Span) {
        if !self.options.stack_trace() {
            return;
        }

        if self.out.program.stack_trace.is_none() {
            let Some(layout) = self.trace_layout(span) else {
                return;
            };

            self.out.program.stack_trace = Some(layout);
        }

        self.name_source_files();
    }

    /// Make `Program::file_paths` name every source file. A file's id never changes, so only the
    /// files added since the last call are copied.
    pub(super) fn name_source_files(&mut self) {
        let named = self.out.program.file_paths.len();

        for i in named..self.src.sources.len() {
            crate::stats::FILE_PATH_COPIES.bump();

            let source = self.src.sources.get(FileId(i as u32));
            let mut name = source.path.to_string();

            // A debugger names generated text by its address, so a breakpoint in it survives
            // a rebuild that makes the same text.
            if source.is_virtual()
                && let Some(hub) = crate::debugger::attached()
            {
                if let Some(address) = self.src.insert_addresses.get(&FileId(i as u32)) {
                    name.clone_from(address);
                }

                hub.add_source(name.clone(), source.text.to_string());
            }

            self.out.program.file_paths.push(name);
        }
    }

    /// `context.stack_trace`'s place and its node types' layout, from their declarations;
    /// `None` when they are missing or their fields are not the sizes the nodes are written
    /// with.
    fn trace_layout(&mut self, span: Span) -> Option<ir::TraceLayout> {
        let context = self.context_type(span).ok()?;
        let node = self.preload_type(PreludeType::StackTraceNode, span).ok()?;
        let info = self
            .preload_type(PreludeType::StackTraceProcedureInfo, span)
            .ok()?;
        let location = self.location_layout(span).ok()?;
        let layout = self.options.layout();
        let (pointer, view) = (layout.ptr_bytes(), layout.builtins().view.size);
        let field = |s: &mut Self, ty: TypeId, name: &str, size: u64| -> Option<u64> {
            let (offset, fty) = s.member_offset(ty, name, span).ok()??;
            (s.size_of(fty, span).ok()? == size).then_some(offset)
        };
        let location_ty = self
            .preload_type(PreludeType::SourceCodeLocation, span)
            .ok()?;
        let (location_at, ty) = self.member_offset(info, "location", span).ok()??;

        if ty != location_ty {
            return None;
        }

        Some(ir::TraceLayout {
            context: field(self, context, "stack_trace", pointer)?,
            node: ir::TraceNodeLayout {
                size: self.size_of(node, span).ok()?,
                next: field(self, node, "next", pointer)?,
                info: field(self, node, "info", pointer)?,
                hash: field(self, node, "hash", 8)?,
                call_depth: field(self, node, "call_depth", 4)?,
                line_number: field(self, node, "line_number", 4)?,
            },
            info: ir::TraceInfoLayout {
                size: self.size_of(info, span).ok()?,
                name: field(self, info, "name", view)?,
                path: location_at + location.path,
                line: location_at + location.line,
                column: location_at + location.column,
                procedure_address: field(self, info, "procedure_address", pointer)?,
            },
        })
    }

    /// Leaves the runtime checks `off` names out of the program this compiler writes, after its
    /// bodies were lowered with them, and with `stack_trace` its stack traces too. A build
    /// profile reaches the top-level program this way when its code is generated
    /// (`docs/tools/build-profiles.md`).
    pub fn turn_off_runtime_checks(&mut self, off: ir::Checks, stack_trace: bool) {
        if off.bounds {
            self.options.array_bounds_check = false;
        }

        if off.null_pointer {
            self.options.null_pointer_check = false;
        }

        if off.cast {
            self.options.cast_bounds_check = 0;
        }

        if off.overflow {
            self.options.arithmetic_overflow_check = 0;
        }

        if stack_trace {
            self.options.stack_trace = false;
            self.out.program.stack_trace = None;
        }

        ir::turn_off_checks(&mut self.out.program, off);
    }

    /// Before a backend writes the program: compiled code keeps `context.stack_trace` itself
    /// (`stack_trace::instrument`; the interpreter does it at run time). Idempotent.
    pub fn prepare_compiled_output(&mut self) -> Result<()> {
        self.prepare_compiled_output_for(&ir::Capabilities::ALL)
    }

    /// [`Self::prepare_compiled_output`] for a backend that lowers what `caps` say: the
    /// `float16`, `float128` and `long double` operations it lacks get the soft-numbers
    /// procedures `ir::legalize_func` calls for them.
    pub fn prepare_compiled_output_for(&mut self, caps: &ir::Capabilities) -> Result<()> {
        self.finalize_runtime_configuration()?;
        self.bake_no_reset_globals();

        // Reading a lane loop can run code, such as an `#if` in its body: before the code only
        // compile time reaches is dropped, which that code may call and is part of.
        if caps.vectors != ir::VectorOps::None {
            self.read_lane_candidates();
        }

        let reachable = self.out.reachable_code();

        let described = reachable
            .as_ref()
            .and_then(|r| self.take_described(&r.globals));

        // The types the kept code names are described while the code that runs their `#modify`
        // still exists: laying one out may call procedures only compile-time code reaches.
        if self.options.debug_info() {
            self.collect_debug_types_of(reachable.as_ref().map(|r| r.funcs.as_slice()));
        }

        self.out.drop_unreferenced_code(reachable);

        if self.options.names_without_positions {
            self.name_functions_without_positions();
        }

        // What is left is what uses the globals that are alike: name them by it, not by the
        // code that was lowered and dropped.
        self.out.program.settle_global_keys();

        if let Some(described) = described {
            self.describe_program(described);
        }

        self.instantiate_soft_routines(*caps)?;
        self.reject_c_library_calls_without_a_c_library()?;
        self.enable_stack_traces(Span::NONE);
        ir::sink_initializers(&mut self.out.program);
        self.use_vector_ops(caps.vectors);

        if let Some(layout) = self.out.program.stack_trace {
            crate::stack_trace::instrument(&mut self.out.program, &layout, &self.options.layout);
        }

        // After the trace is in: a body moved into its caller brings none of its lines into the
        // caller's record.
        if caps.inline_calls {
            self.inline_calls();
        }

        if self.options.debug_info() {
            self.collect_debug_types();
        }

        Ok(())
    }

    /// Puts the bodies of `inline` procedures at their calls. With debug information a program's
    /// own are still called, to be stepped into and broken on.
    fn inline_calls(&mut self) {
        let debug = self.options.debug_info();
        let library: crate::fxhash::HashSet<u32> = self
            .out
            .program
            .funcs
            .iter()
            .flatten()
            .map(|f| f.source_file)
            .filter(|&file| !debug || self.is_library_file(FileId(file)))
            .collect();

        ir::inline_calls(&mut self.out.program, |f| library.contains(&f.source_file));
    }

    /// Puts a vector instruction in place of each lane loop the backend has one for. With
    /// debug information a program's own procedure keeps its loop, to be stepped through.
    fn use_vector_ops(&mut self, ops: ir::VectorOps) {
        let debug = self.options.debug_info();

        for lanes in &self.pr.lane_procs {
            if ops.has(lanes.spec)
                && (lanes.library || !debug)
                && let Some(Some(func)) = self.out.program.funcs.get_mut(lanes.func.0 as usize)
            {
                ir::use_vector_op(func, lanes.spec);
            }
        }
    }

    /// A freestanding target has no C library: a reachable `#foreign` procedure that a system
    /// library provides (`write`, `malloc`) is a compile error naming it, not a link error or a
    /// stub. Bind a board's own symbols with `#elsewhere`, or a static library of your own.
    fn reject_c_library_calls_without_a_c_library(&self) -> Result<()> {
        if self.options.os() != TargetOs::None {
            return Ok(());
        }

        let program = &self.out.program;

        for foreign in &program.foreigns {
            let Some(library) = foreign.library.and_then(|i| program.libraries.get(i)) else {
                continue;
            };

            if library.system {
                return err(
                    Code::UnsupportedOperation,
                    Span::NONE,
                    format!(
                        "cannot call `{}` on a freestanding target: it comes from the system library `{}`, and there is no operating system or C library",
                        foreign.symbol, library.name
                    ),
                );
            }
        }

        Ok(())
    }

    /// A `#no_reset` global keeps what compile-time code stored in it: its initializer becomes
    /// the interpreter's current bytes, with pointers frozen into relocations the way `#run`
    /// results are. Globals no compile-time code touched keep their declared initializer.
    fn bake_no_reset_globals(&mut self) {
        for (global, ty) in std::mem::take(&mut self.out.no_reset_globals) {
            let Some(addr) = self.ct.interp.materialized_global(global) else {
                continue;
            };
            let Ok(Value::Bytes(agg)) = self.read_aggregate(addr, ty, Span::NONE) else {
                continue;
            };
            let g = &mut self.out.program.globals[global.0 as usize];

            g.init.clone_from(&agg.bytes);
            g.relocs.clone_from(&agg.relocs);
        }
    }

    /// Run the compiled program in the interpreter; returns its exit code.
    pub fn run_program(&mut self) -> Result<i32> {
        self.run_program_with_args(&[])
    }

    /// Run the compiled program with a C-style `argc`/`argv` (what
    /// `get_command_line_arguments` returns). `args[0]` is conventionally the program name;
    /// an empty slice passes `argc = 0, argv = null`. The strings live for the whole process.
    pub fn run_program_with_args(&mut self, args: &[String]) -> Result<i32> {
        self.finalize_runtime_configuration()?;
        self.refresh_entry_point();
        self.ct.interp.run_arguments = args.to_vec();
        let (argc, argv) = if args.is_empty() {
            (0, 0)
        } else {
            let interp = &mut self.ct.interp;
            let mut pointers = Vec::with_capacity(args.len() + 1);

            for arg in args {
                let mut bytes = arg.as_bytes().to_vec();

                bytes.push(0);
                let Some(address) = interp.keep(&bytes, 1) else {
                    return err(
                        Code::InternalError,
                        Span::NONE,
                        "internal compiler error: cannot allocate the program's arguments",
                    );
                };

                pointers.push(address);
            }

            pointers.push(0);
            let Some(argv) = interp.keep_pointers(&pointers) else {
                return err(
                    Code::InternalError,
                    Span::NONE,
                    "internal compiler error: cannot allocate the program's arguments",
                );
            };
            (args.len() as u64, argv)
        };
        let Some(main) = self.exported_func("main") else {
            // Compile-time-only program: everything already ran. (`#program_export` procedures
            // alone do not make it a program to run.)
            let declares_main = match self.ns.main_module {
                Some(m) => {
                    let scope = self.ns.modules[m.0 as usize].scope;

                    !self
                        .lookup(scope, Sym::intern(self.options.entry_point()))?
                        .is_empty()
                }
                None => false,
            };

            if self.pr.exports.is_empty() || !declares_main {
                return Ok(0);
            }

            return err(
                Code::RuntimeConfigurationInvalid,
                Span::NONE,
                "`main` is declared, but no entry point calls it (is Runtime_Support loaded?)",
            );
        };

        self.ct.interp.compile_time = false;
        self.enable_stack_traces(Span::NONE);

        if let Err(trap) = self.ct.interp.reset_globals(&self.out.program) {
            return Err(Box::new(self.runtime_error(&trap)));
        }

        let mut result = self.ct.interp.call(&self.out.program, main, &[argc, argv]);

        // The program is over: what it registered with `atexit` runs, as the C runtime would.
        let ended = match &result {
            Ok(_) => true,
            Err(trap) => matches!(trap.kind, Some(crate::interp::TrapKind::Exit(_))),
        };

        if ended && let Err(trap) = self.ct.interp.run_exit_hooks(&self.out.program) {
            result = Err(trap);
        }

        match result {
            Ok(values) => Ok(values.first().map_or(0, |&v| v as u32 as i32)),
            // `exit` in a sandbox host (the browser playground) ends the program as returning
            // from `main` does.
            Err(trap) => match trap.kind {
                Some(crate::interp::TrapKind::Exit(code)) => Ok(code),
                _ => Err(Box::new(self.runtime_error(&trap))),
            },
        }
    }

    /// A trap that stopped the running program, as a diagnostic of kind `Runtime` (unless the
    /// trap has a more specific kind, such as a foreign procedure the host cannot provide).
    fn runtime_error(&self, trap: &crate::interp::Trap) -> Diagnostic {
        let d = self.trap_diagnostic(trap, "runtime error", None);

        if d.code == Code::RuntimeTrap {
            d.with_code(Code::Runtime)
        } else {
            d
        }
    }
}

impl Diagnostics {
    /// A failure while top-level items still wait for a retry may be a consequence of
    /// one of them (a missing import leaves a name undefined): show why they failed.
    fn with_deferred_errors<T>(&mut self, result: Result<T>) -> Result<T> {
        result.map_err(|mut e| {
            for d in std::mem::take(&mut self.deferred_errors) {
                for (span, message) in d.secondary_labels() {
                    e = Box::new((*e).with_secondary_label(*span, message.clone()));
                }

                e.notes.push((
                    d.span,
                    format!("a top-level item failed earlier: {}", d.message),
                ));
                e.notes.extend(d.notes);
            }

            e
        })
    }
}
