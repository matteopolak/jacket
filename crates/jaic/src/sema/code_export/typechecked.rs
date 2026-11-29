//! Exporting typechecked procedures and the performance report.
use super::constants::message_kind;
use super::procs::export_code_in;
use super::{Exporter, Typechecked};
use crate::records::{Item, Record, RecordTag, Records};
use crate::sema::scope::{EntityKind, EntityState, Resolved, ScopeId, ScopeKind};
use crate::sema::{Arc, Compiler, EntityId, ProcId, ast, procs};

/// What a TYPECHECKED message carries, by what the metaprogram can read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Contents {
    /// Empty lists: nothing names the message.
    Nothing,
    /// Everything but procedure bodies, which no source can reach: headers have no
    /// `body_or_null` and the lists hold no body. A body is exported (and reported) in the
    /// next message once some source could read it.
    WithoutBodies,
    /// The message lists hold procedure bodies as well.
    Everything,
}

/// A module-level declaration to export: entity, syntax, name index, home scope, file-private.
type Declaration = (EntityId, Arc<ast::Decl>, usize, ScopeId, bool);

impl Compiler {
    /// A TYPECHECKED message for eligible declarations and ready bodies, or `None`.
    pub fn export_typechecked(&mut self, r: &mut Records) -> Option<i64> {
        self.export_typechecked_with(r, Contents::Everything)
    }

    /// Like `export_typechecked`; with `Contents::Nothing` the message has empty lists. The same
    /// declarations are resolved and the same bodies are tracked, so a message is sent exactly
    /// when it would be with contents, but no node record is built (see `TYPECHECKED_NAMED` in `crate::source`:
    /// nothing in the metaprogram can read them).
    pub fn export_typechecked_with(&mut self, r: &mut Records, contents: Contents) -> Option<i64> {
        // Declarations skipped earlier that something has resolved since.
        let mut decls = self.take_resolved_deferred();

        while self.meta.export.next_entity < self.ns.entities.len() {
            let id = EntityId(self.meta.export.next_entity as u32);

            self.meta.export.next_entity += 1;
            let entity = self.entity(id);
            let EntityKind::Decl {
                decl,
                index,
            } = &entity.kind
            else {
                continue;
            };
            let scope = self.scope(entity.scope);

            if !matches!(scope.kind, ScopeKind::Module | ScopeKind::File)
                || *index >= decl.names.len()
            {
                continue;
            }

            let module = scope.module;

            // A declaration in a library is exported once something resolves it, as in a
            // build without a metaprogram, where only what is reached is checked (called
            // procedures, used constants). The program's own declarations are checked
            // whether or not they are used, so they are all exported.
            if !self.declaration_resolved(id)
                && (self.is_system_module(module) || !self.checks_unreferenced_in(module))
            {
                self.meta.export.deferred.push(id);
                continue;
            }

            decls.push(self.exportable_declaration(id));
        }

        // Creation order, as a scan of all declarations would give.
        decls.sort_unstable_by_key(|(id, ..)| *id);

        let mut out = Typechecked::default();
        // Bodies lowered since their header was reported.
        let mut exported = self.export_ready_bodies(r, &mut out, contents);

        if decls.is_empty() && exported == 0 {
            return None;
        }

        // Exporting a declaration can resolve deferred ones (a library constant it uses), which
        // go out in the same message.
        while !decls.is_empty() {
            for declaration in std::mem::take(&mut decls) {
                self.export_declaration(r, &mut out, contents, declaration);
            }

            decls = self.take_resolved_deferred();
        }

        // Newly reported calls can schedule ordinary callees or polymorph instances.
        // Drain ready bodies transitively even when the first pass exported none.
        loop {
            exported = self.export_ready_bodies(r, &mut out, contents);

            if exported == 0 {
                break;
            }
        }

        let mut message = Record::new(RecordTag::MessageTypechecked);
        let group = |r: &mut Records, items: &[(i64, Vec<i64>)]| -> Vec<Item> {
            items
                .iter()
                .map(|(expr, sub)| {
                    let mut t = Record::new(RecordTag::Typechecked);

                    t.ptr("expression", *expr)
                        .refs("subexpressions", sub.iter().copied());
                    Item::Ref(r.add(t))
                })
                .collect()
        };
        let all: Vec<(i64, Vec<i64>)> = out
            .declarations
            .iter()
            .chain(&out.headers)
            .chain(&out.bodies)
            .chain(&out.structs)
            .cloned()
            .collect();

        message
            .int("kind", message_kind::TYPECHECKED)
            .int("workspace", self.meta.workspace)
            .list("declarations", group(r, &out.declarations))
            .list("procedure_headers", group(r, &out.headers))
            .list("procedure_bodies", group(r, &out.bodies))
            .list("structs", group(r, &out.structs))
            .list("others", Vec::new())
            .list("all", group(r, &all));
        Some(r.add(message))
    }

    /// The record of a `Message_Performance_Report` for the workspace: timings, instruction
    /// counts and, when asked for, the `#run` and polymorph sections (`perf.rs` has the counts).
    pub fn export_performance_report(
        &mut self,
        r: &mut Records,
        runs: bool,
        polymorphs: bool,
    ) -> i64 {
        let seconds = |d: std::time::Duration| d.as_secs_f64().to_bits() as i64;
        let mut time = Record::new(RecordTag::TimeReport);

        time.int("run_directives", seconds(self.meta.perf.run_time))
            // jaic has no bytecode pass that inlines calls: the native backend inlines later.
            .int("bytecode_inlining", 0.0f64.to_bits() as i64)
            .int("bytecode_generating", seconds(self.meta.perf.lowering));
        let time = r.add(time);

        let mut run_report = Record::new(RecordTag::RunDirectiveReport);

        if runs {
            let stats = self.meta.perf.runs.clone();
            let mut records = Vec::new();

            for run in &stats {
                let callee = run
                    .callee
                    .and_then(|f| self.procs_of_func(f).next())
                    .map_or(0, |p| self.header_record(r, p));
                let mut record = Record::new(RecordTag::Record);

                record
                    .ptr("callee", callee)
                    .int("num_stalls", run.stalls as i64)
                    .int("elapsed_time", seconds(run.elapsed));
                records.push(r.add(record));
            }

            run_report.int("reported", 1).refs("records", records);
        }

        let run_report = r.add(run_report);

        let mut poly_report = Record::new(RecordTag::PolymorphReport);

        poly_report
            .int("num_solves_invoked", self.meta.perf.solves_invoked() as i64)
            .int("num_solves_used", self.meta.perf.solves_used as i64);

        if polymorphs {
            let order = self.meta.perf.poly_order.clone();
            let mut records = Vec::new();

            for source in order {
                let stat = self.meta.perf.polys[&source].clone();
                let mut distinct = Vec::new();

                for (instance, span) in &stat.instances {
                    let polymorphed = self.header_record(r, *instance);
                    let mut location = Record::new(RecordTag::SourceCodeLocation);

                    if let Some(file) = self.src.sources.try_get(span.file) {
                        let (line, column) = file.line_col(span.start);

                        location
                            .str("fully_pathed_filename", file.path.to_string().as_bytes())
                            .int("line_number", line as i64)
                            .int("character_number", column as i64);
                    }

                    let location = r.add(location);
                    let mut one = Record::new(RecordTag::DistinctPolymorph);

                    one.ptr("polymorphed", polymorphed)
                        .ptr("location", location);
                    distinct.push(r.add(one));
                }

                let header = self.header_record(r, source);
                let mut record = Record::new(RecordTag::Record);

                record
                    .ptr("source", header)
                    .int("num_call_sites", stat.call_sites as i64)
                    .int("num_deduplications_by_constants", stat.by_constants as i64)
                    // Instances are shared by their constants only; no bytecode is compared.
                    .int("num_deduplications_by_bytecode", 0)
                    .refs("distinct_polymorphs", distinct);
                records.push(r.add(record));
            }

            poly_report.int("reported", 1).refs("records", records);
        }

        let poly_report = r.add(poly_report);

        let (calls, instructions) = self.out.instruction_counts();
        let mut bytecode = Record::new(RecordTag::BytecodeReport);

        bytecode
            .int("num_calls_inlined", 0)
            .int("num_calls_total", calls as i64)
            .int("num_instructions_inlined", 0)
            .int("num_instructions_total", instructions as i64);
        let bytecode = r.add(bytecode);

        let mut message = Record::new(RecordTag::MessagePerformanceReport);

        message
            .int("kind", message_kind::PERFORMANCE_REPORT)
            .int("workspace", self.meta.workspace)
            .ptr("time_report", time)
            .ptr("run_directive_report", run_report)
            .ptr("polymorph_report", poly_report)
            .ptr("bytecode_report", bytecode);
        r.add(message)
    }

    /// The header record of procedure `p` (the one calls resolve to).
    fn header_record(&mut self, r: &mut Records, p: ProcId) -> i64 {
        let scope = self.proc(p).scope;
        let mut out = Typechecked::default();
        let mut exporter = Exporter {
            c: Some(self),
            r,
            scope,
            sub: Vec::new(),
            locals: Vec::new(),
            procedure: None,
            code: None,
            compound_members: Vec::new(),
            own: false,
            out: &mut out,
        };

        exporter.resolved_header(p)
    }

    /// Declarations skipped by an earlier message that something has resolved since.
    fn take_resolved_deferred(&mut self) -> Vec<Declaration> {
        let mut resolved = Vec::new();

        for id in std::mem::take(&mut self.meta.export.deferred) {
            if self.declaration_resolved(id) {
                resolved.push(self.exportable_declaration(id));
            } else {
                self.meta.export.deferred.push(id);
            }
        }

        resolved
    }

    /// Resolve declaration `decl` and add its record to `out`, unless it does not typecheck.
    fn export_declaration(
        &mut self,
        r: &mut Records,
        out: &mut Typechecked,
        contents: Contents,
        (id, decl, index, home, file_private): Declaration,
    ) {
        let full = contents != Contents::Nothing;
        let Ok(resolved) = self.resolve_entity(id) else {
            return;
        };

        // Jai only reports what typechecked: a procedure whose signature fails is an
        // error there, not a message.
        if let Resolved::Proc(p) = resolved
            && !self.proc(p).is_poly
            && self.signature(p, decl.span).is_err()
        {
            return;
        }

        if !full {
            if let Resolved::Proc(p) = resolved {
                self.track_body(p, home);
            }

            return;
        }

        self.meta.export.omit_bodies = contents == Contents::WithoutBodies;
        let (rec, sub) = {
            let mut ex = Exporter {
                c: Some(self),
                r,
                scope: home,
                sub: Vec::new(),
                locals: Vec::new(),
                procedure: None,
                code: None,
                compound_members: Vec::new(),
                own: false,
                out,
            };
            let rec = ex.global_decl(&decl, index, &resolved, file_private);

            (rec, ex.sub)
        };

        self.meta.export.omit_bodies = false;
        out.declarations.push((rec, sub));
    }

    fn declaration_resolved(&self, id: EntityId) -> bool {
        matches!(self.entity(id).state, EntityState::Done(_))
    }

    /// What `export_typechecked_with` needs of declaration entity `id`.
    fn exportable_declaration(&self, id: EntityId) -> Declaration {
        let entity = self.entity(id);
        let EntityKind::Decl {
            decl,
            index,
        } = &entity.kind
        else {
            unreachable!("only declarations are exported");
        };

        (id, decl.clone(), *index, entity.home, entity.file_private)
    }

    /// Export the bodies of reported headers that are lowered by now, into `out`. Returns how
    /// many it exported.
    fn export_ready_bodies(
        &mut self,
        r: &mut Records,
        out: &mut Typechecked,
        contents: Contents,
    ) -> usize {
        let full = contents != Contents::Nothing;
        // A concrete procedure may be reached through a member or procedure value,
        // without the syntax exporter's call lookup finding it. Lowering is the
        // authority for these events, not whether its source has a global name.
        let seen = std::mem::replace(&mut self.meta.export.done_seen, self.pr.done_log.len());
        let mut completed: Vec<_> = self.pr.done_log[seen..]
            .iter()
            .copied()
            .filter(|&id| {
                let p = self.proc(id);

                p.body_state == procs::BodyState::Done
                    && p.lit.body.is_some()
                    && !p.is_poly
                    && !p.is_macro
                    && !self.meta.export.scheduled_bodies.contains(&id)
            })
            .collect();

        // Procedure order, as a scan of every procedure would give.
        completed.sort_unstable();
        completed.dedup();

        for p in completed {
            let scope = self.proc(p).bindings.unwrap_or(self.proc(p).scope);

            if !full {
                self.meta.export.schedule_body(p, 0, scope);
                continue;
            }

            let header = {
                let mut exporter = Exporter {
                    c: Some(self),
                    r,
                    scope,
                    sub: Vec::new(),
                    locals: Vec::new(),
                    procedure: None,
                    code: None,
                    compound_members: Vec::new(),
                    own: false,
                    out,
                };
                exporter.resolved_header(p)
            };

            self.meta.export.schedule_body(p, header, scope);
        }

        let pending = std::mem::take(&mut self.meta.export.pending_bodies);
        let (ready, waiting): (Vec<_>, Vec<_>) = pending
            .into_iter()
            .partition(|(p, ..)| self.proc(*p).body_state == procs::BodyState::Done);

        self.meta.export.pending_bodies = waiting;
        let mut ready = ready;

        if contents == Contents::Everything {
            // Bodies left out of an earlier message that something can read now.
            let owed = std::mem::take(&mut self.meta.export.bodiless);

            ready.extend(owed.into_iter().map(|(p, scope)| (p, 0, scope)));
        }

        let count = ready.len();

        if !full {
            return count;
        }

        let omit = contents == Contents::WithoutBodies;

        for (p, _header_id, scope) in ready {
            let lit = self.proc(p).lit.clone();
            let span = self.proc(p).span;
            let sig = self.signature(p, span).ok();
            let notes = self.pr.proc_decl_notes.get(&p).cloned().unwrap_or_default();

            self.meta.export.omit_bodies = omit;
            let mut ex = Exporter {
                c: Some(self),
                r,
                scope,
                sub: Vec::new(),
                locals: Vec::new(),
                procedure: None,
                code: None,
                compound_members: Vec::new(),
                own: false,
                out,
            };

            ex.proc(&lit, &notes, Some((p, sig)), span);
            self.meta.export.omit_bodies = false;
        }

        count
    }

    /// Remember that the body of `p`, declared in `home`, is yet to be reported (without a
    /// header record: nothing is exported). Procedures a lowered body cannot be are left.
    fn track_body(&mut self, p: ProcId, home: ScopeId) {
        let proc = self.proc(p);

        if proc.is_poly || proc.is_macro || proc.lit.body.is_none() {
            return;
        }

        let scope = proc.bindings.unwrap_or(home);

        self.meta.export.schedule_body(p, 0, scope);
    }

    /// Export `Code` value `code` with resolved names and types for `compiler_get_nodes`
    /// (asked for by the interpreter, see `call_thunk`). The registry's records are taken
    /// out meanwhile, as resolving declarations may run compile-time code.
    pub fn export_code_typed(&mut self, code: usize) {
        self.adopt_made_codes();

        // `code_of(f)`: f's locals have types once its body is lowered.
        if let Some(&p) = self.pr.code_procs.get(&code)
            && !self.proc(p).is_poly
            && !self.proc(p).is_macro
            && self.proc_func(p, self.proc(p).span).is_ok()
            && self.proc(p).needs_body()
        {
            let _ = self.lower_with_callees(p);
        }

        let Some(shared) = self.ct.interp.workspaces.clone() else {
            return;
        };
        let (Some(body), Some(&scope)) = (
            self.pr.codes.get(code).cloned(),
            self.pr.code_scopes.get(code),
        ) else {
            return;
        };
        // No further requests while exporting: nested compile-time code gets plain nodes.
        let outer = self.ct.interp.run_effects.take();
        let mut records = Records::lend(&mut shared.borrow_mut().records);
        let exported = export_code_in(Some(self), scope, &mut records, &body, Some(code));

        Records::give_back(&mut shared.borrow_mut().records, records);
        self.ct.interp.run_effects = outer;
        self.ct
            .interp
            .code_exports
            .entry(code)
            .or_default()
            .push(exported);
    }
}
