//! Facts about metaprogramming and calls. While `Compiler::ed` records, checking records what
//! each `#insert`, `#run`, `#if` and `#expand` macro call of the user's files produced, and which
//! procedure and parameters each call resolved to. The language server builds expansion hovers,
//! inlay hints, signature help and format-string hovers from these.
mod call_info;
mod classes;
mod expansions;
mod notes;
mod references;
mod text;

use std::sync::Arc;

pub use self::text::dedent;
use crate::intern::Sym;
use crate::sema::lower::Operand;
use crate::sema::scope::EntityId;
use crate::sema::value::ProcId;
use crate::sema::{Compiler, ModuleId, ProcTypeParams, Value};
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;

/// Expansions kept per analysis: an edit that makes a metaprogram generate a lot stays bounded.
pub(crate) const MAX_EXPANSIONS: usize = 4096;

/// Calls kept per analysis.
pub(crate) const MAX_CALLS: usize = 16384;

/// Distinct results kept for one site (a polymorphic body can expand differently per instance).
pub(crate) const MAX_VARIANTS: usize = 4;

/// Whether `span` overlaps or borders the byte offsets `within`, as a query asked about only
/// part of a file keeps what may show there.
fn touches(span: Span, within: &std::ops::Range<u32>) -> bool {
    span.start <= within.end && span.end >= within.start
}

/// Longest expansion text kept.
const MAX_TEXT: usize = 64 * 1024;

/// What kind of metaprogramming site an `IdeExpansion` records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdeExpansionKind {
    /// `#insert`: the code inserted.
    Insert,
    /// `#run`: the value computed.
    Run,
    /// `#if` / `#ifx` / `#assert`: whether the condition held.
    If,
    /// A call of an `#expand` procedure: its body with the arguments substituted.
    Macro,
}

/// What one `#insert`, `#run`, `#if` or macro call produced.
#[derive(Clone, Debug)]
pub struct IdeExpansion {
    /// From the directive (or the macro call's callee) to the end of its operand.
    pub span: Span,
    pub kind: IdeExpansionKind,
    /// Distinct results, in the order they were seen (several when a polymorphic body or a
    /// macro inside one expands differently per instance).
    pub texts: Vec<String>,
    /// `#run`: the value's type. Macro: its name.
    pub detail: String,
    /// `#run`: what the compile-time code printed.
    pub output: String,
    /// `#run`: the value as source text, when it is a scalar, string or type (safe to inline).
    pub literal: Option<String>,
    /// `#run`: what the code asked of its host that the editor cannot answer for real.
    pub effects: IdeEffects,
}

/// What a `#run` asked of its host: the clock, which is read for real and so a snapshot, programs
/// the editor started for real (also a snapshot), and what a sandbox answers with a stand-in. A
/// `#run` that tried to start a process the editor refused, or read an environment variable the
/// sandbox hides, did not compute a value the build would.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdeEffects {
    /// Seconds since 1970 when the code read the clock (the last time it was evaluated).
    pub clock_at: Option<u64>,
    /// It tried to start a process, which the sandbox refused.
    pub process: bool,
    /// It read an environment variable the sandbox hides.
    pub environment: bool,
    /// The last program it started for real, as a command line, and the seconds since 1970 it
    /// was started at.
    pub ran: Option<(String, u64)>,
    /// A program it started ran past the time limit and was killed.
    pub timed_out: bool,
    /// Its programs wrote more than the editor reads, and were killed.
    pub too_much_output: bool,
}

impl IdeEffects {
    /// What the host was asked between the readings `before` and `after`; `command` is the
    /// last program the host started.
    pub fn between(
        before: crate::interp::Effects,
        after: crate::interp::Effects,
        command: Option<String>,
    ) -> Self {
        let now = || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        };

        Self {
            clock_at: (after.clock != before.clock).then(now),
            process: after.process != before.process,
            environment: after.environment != before.environment,
            ran: command
                .filter(|_| after.spawned != before.spawned)
                .map(|command| (command, now())),
            timed_out: after.timed_out != before.timed_out,
            too_much_output: after.capped != before.capped,
        }
    }

    /// The value would differ in the build: a stand-in answered for something the sandbox
    /// cannot do.
    pub fn stand_in(&self) -> bool {
        self.process || self.environment
    }

    /// A program it started was stopped before it finished, so the value is not its answer.
    pub fn cut_short(&self) -> bool {
        self.timed_out || self.too_much_output
    }

    fn merge(&mut self, other: Self) {
        self.clock_at = other.clock_at.or(self.clock_at);
        self.process |= other.process;
        self.environment |= other.environment;
        self.ran = other.ran.or(self.ran.take());
        self.timed_out |= other.timed_out;
        self.too_much_output |= other.too_much_output;
    }
}

/// A string literal passed to a parameter of a procedure noted `@Interpolates`: its `%` holes
/// are code. Recorded even when the literal has none, so an editor knows what a `%` typed there
/// starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdeInterpolation {
    /// The literal, quotes (or the `#string` header and terminator) included.
    pub string: Span,
    pub mode: crate::interpolate::Mode,
}

/// One call and how it resolved.
#[derive(Clone, Debug)]
pub struct IdeCall {
    pub span: Span,
    /// The overload set the call chose from.
    pub candidates: Vec<ProcId>,
    /// The procedure called (an instance when the chosen one is polymorphic).
    pub chosen: ProcId,
    /// Several candidates fitted equally well and `chosen` is only the first of them.
    pub ambiguous: bool,
    pub args: Vec<IdeArg>,
}

/// One argument of a recorded call.
#[derive(Clone, Debug)]
pub struct IdeArg {
    pub span: Span,
    /// Index into the chosen procedure's header parameters.
    pub param: usize,
    pub named: bool,
    pub variadic: bool,
    /// The argument is `..value`, which spreads an array into variadic arguments.
    pub spread: bool,
    pub ty: Option<TypeId>,
}

/// A call, described for an editor.
#[derive(Clone, Debug)]
pub struct IdeCallInfo {
    pub span: Span,
    /// One label per candidate (`name :: (a: int, b: string) -> int`), and per candidate its
    /// parameters' source text.
    pub signatures: Vec<IdeSignature>,
    /// Index of the chosen procedure in `signatures`.
    pub active: usize,
    pub args: Vec<IdeArgInfo>,
    /// Header parameter that takes the format string, when the procedure is declared
    /// `@PrintLike`: its `string` parameter followed by a variadic `Any` one.
    pub format_param: Option<usize>,
}

/// One candidate procedure of a call, as a signature-help row.
#[derive(Clone, Debug)]
pub struct IdeSignature {
    pub label: String,
    /// Source text of each parameter.
    pub params: Vec<String>,
    /// Name of each parameter; empty for an unnamed one.
    pub param_names: Vec<String>,
    pub span: Span,
}

/// One argument of a call, with the parameter it binds to.
#[derive(Clone, Debug)]
pub struct IdeArgInfo {
    pub span: Span,
    /// Index into the header parameters of the chosen procedure.
    pub param: usize,
    pub param_name: String,
    pub named: bool,
    pub variadic: bool,
    /// The argument is `..value`, which spreads an array into variadic arguments.
    pub spread: bool,
    pub ty: Option<String>,
}

/// How an editor colors an identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdeClass {
    Variable,
    Constant,
    Function,
    Macro,
    Type,
    Module,
    Field,
    EnumMember,
}

/// What a reference names, for find-references: overloads and aliases of one procedure, the
/// declaration of a type and its uses, the uses of a local.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Entity(EntityId),
    /// A local, parameter or constant by where it is declared: a polymorphic procedure's or
    /// struct's parameter is one entity in each instance, and one more where a result type is
    /// checked.
    Declared(Span, Sym),
    Proc(ProcId),
    Type(TypeId),
    Module(ModuleId),
}

/// The checked callee's selected procedures and declaration-bound value header.
/// Structural type identity alone never supplies parameter names.
pub struct IdeCallTarget {
    pub procedures: Vec<ProcId>,
    pub parameters: Option<(TypeId, Arc<ProcTypeParams>)>,
}

impl Compiler {
    /// The editor's tree of `file`, an open document the compile kept the tree of (see
    /// `IdeFacts`), as it is after any body replaced in it. Its offsets are in the file's text.
    pub fn ide_tree(&self, file: FileId) -> Option<&crate::ast::File> {
        Some(&self.ed.facts()?.trees.get(&file)?.file)
    }

    /// How to color the callee of the call whose `(` is at `open`: a macro if every candidate is
    /// one, a function otherwise. `None` when the call's target cannot be found.
    pub fn ide_callee_class(&mut self, file: FileId, open: u32) -> Option<IdeClass> {
        let procedures = self.ide_call_target_at(file, open)?.procedures;
        self.callee_class(&procedures)
    }

    /// [`Self::ide_callee_class`] for the calls whose `(` are at `opens`, in that order, parsing
    /// the file once for all of them.
    pub fn ide_callee_classes(&mut self, file: FileId, opens: &[u32]) -> Vec<(u32, IdeClass)> {
        if opens.is_empty() || self.ed.facts().is_none() {
            return Vec::new();
        }

        let mut callees = self.ide_callees(file, opens);
        let mut out = Vec::new();

        for &open in opens {
            let Some(callee) = callees.remove(&open) else {
                continue;
            };
            let target = self
                .ide_call_target_of(file, open, &callee)
                .and_then(|t| self.callee_class(&t.procedures));

            out.extend(target.map(|class| (open, class)));
        }

        out
    }

    fn callee_class(&self, procedures: &[ProcId]) -> Option<IdeClass> {
        if procedures.is_empty() {
            return None;
        }

        Some(if procedures.iter().all(|&p| self.proc(p).is_macro) {
            IdeClass::Macro
        } else {
            IdeClass::Function
        })
    }

    /// Resolve only the actual callee at this call's opening parenthesis. The original
    /// program and its failed-body guards stay intact; no argument values are invented.
    pub fn ide_call_target_at(&mut self, file: FileId, open: u32) -> Option<IdeCallTarget> {
        if self.ide_call_skipped(file, open)? {
            return None;
        }

        let callee = self.ide_callees(file, &[open]).remove(&open)?;

        self.ide_call_target_of(file, open, &callee)
    }

    /// The callee of each call whose `(` is at one of `opens` in `file`, as an editor's parse
    /// reads it: a call in a procedure body from that body alone (the innermost), so the cost
    /// is the body's, and the others from the whole file.
    fn ide_callees(
        &self,
        file: FileId,
        opens: &[u32],
    ) -> crate::fxhash::HashMap<u32, crate::ast::Expr> {
        let text = self.src.sources.get(file).text.clone();
        let bodies: Vec<Span> = (self.pr.iter())
            .filter_map(|(_, p)| p.lit.body_span())
            .filter(|span| span.file == file)
            .collect();
        let mut in_bodies: crate::fxhash::HashMap<(u32, u32), Vec<u32>> =
            crate::fxhash::HashMap::default();
        let mut rest = Vec::new();

        for &open in opens {
            let body = (bodies.iter())
                .filter(|span| span.start < open && open < span.end)
                .min_by_key(|span| span.end - span.start);

            match body {
                Some(span) => in_bodies
                    .entry((span.start, span.end))
                    .or_default()
                    .push(open),
                None => rest.push(open),
            }
        }

        let mut callees = if rest.is_empty() {
            crate::fxhash::HashMap::default()
        } else {
            crate::parser::parse_callees_ide(file, &text, &rest)
        };

        for ((start, end), opens) in in_bodies {
            callees.extend(crate::parser::parse_block_callees_ide(
                file,
                &text,
                start as usize..end as usize,
                &opens,
            ));
        }

        callees
    }

    /// Whether the call at `open` is in code this compile skipped (an `#if` arm the target does
    /// not take); `None` when nothing was recorded. That code has no scope here: its names are
    /// declared in the arm, so checking the callee would bind them to whatever else is called
    /// that, and record the wrong reference for a later hover.
    fn ide_call_skipped(&self, file: FileId, open: u32) -> Option<bool> {
        Some(
            self.ed
                .facts()?
                .skipped
                .iter()
                .any(|s| s.file == file && s.start <= open && open <= s.end),
        )
    }

    /// [`Self::ide_call_target_at`] for a callee already parsed from the call at `open`.
    fn ide_call_target_of(
        &mut self,
        file: FileId,
        open: u32,
        callee: &crate::ast::Expr,
    ) -> Option<IdeCallTarget> {
        if self.ide_call_skipped(file, open)? {
            return None;
        }

        let scope = self.ide_scope_at(file, callee.span.start)?;
        // What checking the callee records belongs to the body it is in, which takes it back
        // when the body is checked again (`ide_replace_body`).
        let owner = self
            .ide_body_containing(file, callee.span.start, callee.span.end)
            .map(|(id, _)| crate::ide::Owner::Body(id))
            .or_else(|| {
                self.ide_unchecked_body_containing(file, callee.span.start, callee.span.end)
            })
            .or_else(|| self.ide_header_containing(file, callee.span.start, callee.span.end))
            .unwrap_or(crate::ide::Owner::LooseCallees);
        let frame = self.ide_enter(owner);
        let operand = self.check_expr_no_emit(scope, callee);

        self.ide_leave(frame);
        let operand = operand.ok()?;
        let parameters = match &operand {
            Operand::Callable {
                parameters, ..
            } => Some((operand.ty(), parameters.clone())),
            _ => None,
        };
        let procedures = match operand.without_callable() {
            Operand::Procs(ids) => ids,
            Operand::Const {
                value: Value::Proc(id),
                ..
            } => vec![id],
            _ => Vec::new(),
        };

        Some(IdeCallTarget {
            procedures,
            parameters,
        })
    }

    /// A callee is checked when something asks for it (`ide_call_target_at`, which the editor's
    /// token colouring does for every call), and checking it records the facts a use of its name
    /// has. Ask for them when none were recorded at `offset` and the name there is followed by
    /// `(`: an answer must not depend on whether the colouring ran against this analysis first.
    pub(crate) fn ide_note_callee_at(&mut self, file: FileId, offset: u32) {
        if self
            .ed
            .facts()
            .is_none_or(|ide| !ide.refs_at(file, offset).is_empty())
        {
            return;
        }

        let Some(source) = self.src.sources.try_get(file) else {
            return;
        };
        let bytes = source.text.as_bytes();
        let word = |at: usize| {
            bytes
                .get(at)
                .is_some_and(|&b| b == b'_' || b.is_ascii_alphanumeric())
        };
        let at = offset as usize;

        if !word(at) && (at == 0 || !word(at - 1)) {
            return;
        }

        let mut end = at;

        while word(end) {
            end += 1;
        }

        let mut open = end;

        while bytes.get(open).is_some_and(u8::is_ascii_whitespace) {
            open += 1;
        }

        if bytes.get(open) == Some(&b'(') {
            let _ = self.ide_call_target_at(file, open as u32);
        }
    }

    /// Direct-procedure view retained for existing IDE consumers.
    pub fn ide_callee_at(&mut self, file: FileId, open: u32) -> Vec<ProcId> {
        self.ide_call_target_at(file, open)
            .map_or_else(Vec::new, |t| t.procedures)
    }
}

/// An enum or a struct, as the editor lists its members.
#[derive(Clone, Debug)]
pub struct IdeMembers {
    pub name: String,
    pub is_enum: bool,
    /// Member names, with an enum member's value or the value to write for a struct's field.
    pub members: Vec<(String, String)>,
}
