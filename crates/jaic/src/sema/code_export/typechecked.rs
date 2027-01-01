//! Exporting typechecked procedures and the performance report.
use super::constants::message_kind;
use super::procs::export_code_in;
use super::{Exporter, Typechecked};
use crate::records::{Item, Record, RecordTag, Records};
use crate::sema::scope::{EntityKind, Resolved, ScopeId, ScopeKind};
use crate::sema::{Compiler, EntityId, ProcId, procs};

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
        self.meta.export.export_into(r);
        self.meta.export.gate(true);
        let message = self.export_typechecked_inner(r, contents);

        self.meta.export.gate(false);
        message
    }

    /// Tell the next TYPECHECKED messages what checked code of the other workspaces reads of
    /// code records (`SourceMap::node_reads_outside`). A member nothing reads is left out, and
    /// the nodes only it holds are never built.
    pub fn set_node_reads(&mut self, reads: jaic_syntax::source::NodeReads) {
        self.meta.export.node_reads = Some(reads);
    }

    /// Whether a metaprogram that built this compile read procedure bodies from its `TYPECHECKED`
    /// messages: an edit inside a body can then change what the metaprogram did.
    pub fn ide_bodies_read_by_metaprogram(&self) -> bool {
        self.meta
            .export
            .node_reads
            .as_ref()
            .is_some_and(jaic_syntax::source::NodeReads::reads_bodies)
    }

    /// Whether a metaprogram that built this compile can read what a declaration of the given
    /// kind holds (`procedures`: a procedure's header and body; else a constant, variable,
    /// struct or enum), so an edit to one can change what the metaprogram did. `false` for a
    /// compile no metaprogram built.
    pub fn ide_declarations_read_by_metaprogram(&self, procedures: bool) -> bool {
        let read = |reads: &jaic_syntax::source::NodeReads| {
            if procedures {
                reads.reads_procedures()
            } else {
                reads.reads_declarations()
            }
        };

        // What a build drove is kept; a compile the editor made has what the build's other
        // sources read through the registry its sources report to.
        match &self.meta.export.node_reads {
            Some(reads) => read(reads),
            None => read(&self.src.sources.node_reads_outside()),
        }
    }

    fn export_typechecked_inner(&mut self, r: &mut Records, contents: Contents) -> Option<i64> {
        let full = contents != Contents::Nothing;
        let mut decls = Vec::new();
        // One that still fails stays for the next message, and does not make this one.
        let mut candidates = std::mem::take(&mut self.meta.export.unresolved);

        candidates.retain(|&id| {
            let resolves = self.resolve_entity(id).is_ok();

            if !resolves {
                self.meta.export.unresolved.push(id);
            }

            resolves
        });
        candidates.extend(
            (self.meta.export.next_entity..self.ns.entities.len()).map(|i| EntityId(i as u32)),
        );
        self.meta.export.next_entity = self.ns.entities.len();

        for id in candidates {
            let entity = self.entity(id);
            let EntityKind::Decl {
                decl,
                index,
            } = &entity.kind
            else {
                continue;
            };
            let (decl, index, home, file_private) =
                (decl.clone(), *index, entity.home, entity.file_private);
            let scope = self.scope(entity.scope);

            if !matches!(scope.kind, ScopeKind::Module | ScopeKind::File)
                || index >= decl.names.len()
            {
                continue;
            }

            let module = scope.module;
            // Do not force the entire library to resolve for an interception.
            // Already resolved library declarations, including called procedures,
            // have the same canonical records as declarations in user modules.
            let resolved = matches!(entity.state, crate::sema::scope::EntityState::Done(_));

            if self.is_system_module(module) && !resolved {
                continue;
            }

            decls.push((id, decl, index, home, file_private));
        }

        let mut out = Typechecked::default();
        // Bodies lowered since their header was reported.
        let mut exported = self.export_ready_bodies(r, &mut out, contents);

        if decls.is_empty() && exported == 0 {
            return None;
        }

        for (id, decl, index, home, file_private) in decls {
            let Ok(resolved) = self.resolve_entity(id) else {
                self.meta.export.unresolved.push(id);
                continue;
            };

            // Jai only reports what typechecked: a procedure whose signature fails is an
            // error there, not a message.
            if let Resolved::Proc(p) = resolved
                && !self.proc(p).is_poly
                && self.signature(p, decl.span).is_err()
            {
                continue;
            }

            if !full {
                if let Resolved::Proc(p) = resolved {
                    self.track_body(p, home);
                }

                continue;
            }

            self.meta.export.omit_bodies = contents == Contents::WithoutBodies;
            let (rec, sub) = {
                let mut ex = Exporter {
                    c: Some(self),
                    r,
                    scope: home,
                    sub: Vec::new(),
                    open_blocks: Vec::new(),
                    locals: Vec::new(),
                    procedure: None,
                    code: None,
                    at: None,
                    compound_members: Vec::new(),
                    imported_members: Vec::new(),
                    unbound_params: 0,
                    in_default: false,
                    default_number: None,
                    code_args: Vec::new(),
                    own: false,
                    sources: None,
                    out: &mut out,
                };
                let rec = ex.global_decl(&decl, index, &resolved, file_private);

                (rec, ex.sub)
            };

            self.meta.export.omit_bodies = false;
            out.declarations.push((rec, sub));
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
        let export = &self.meta.export;
        let wants = |list: &str| export.reads("Message_Typechecked", list);
        let nodes = export.reads("Typechecked", "subexpressions")
            || export.reads("Typechecked", "expressions");
        let (declarations, headers, bodies, structs, everything) = (
            wants("declarations"),
            wants("procedure_headers"),
            wants("procedure_bodies"),
            wants("structs"),
            wants("all"),
        );
        // A list nothing reads is left empty, and so are the items it would hold.
        let group = |r: &mut Records, read: bool, items: &[(i64, Vec<i64>)]| -> Vec<Item> {
            if !read {
                return Vec::new();
            }

            items
                .iter()
                .map(|(expr, sub)| {
                    let mut t = Record::new(RecordTag::Typechecked);

                    t.ptr("expression", *expr);

                    if nodes {
                        t.refs("subexpressions", sub.iter().copied())
                            .refs("expressions", sub.iter().copied());
                    }

                    Item::Ref(r.add(t))
                })
                .collect()
        };
        let all: Vec<(i64, Vec<i64>)> = if everything {
            out.declarations
                .iter()
                .chain(&out.headers)
                .chain(&out.bodies)
                .chain(&out.structs)
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        message
            .int("kind", message_kind::TYPECHECKED)
            .int("workspace", self.meta.workspace)
            .list("declarations", group(r, declarations, &out.declarations))
            .list("procedure_headers", group(r, headers, &out.headers))
            .list("procedure_bodies", group(r, bodies, &out.bodies))
            .list("structs", group(r, structs, &out.structs))
            .list("others", Vec::new())
            .list("all", group(r, everything, &all));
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
            open_blocks: Vec::new(),
            locals: Vec::new(),
            procedure: None,
            code: None,
            at: None,
            compound_members: Vec::new(),
            imported_members: Vec::new(),
            unbound_params: 0,
            in_default: false,
            default_number: None,
            code_args: Vec::new(),
            own: false,
            sources: None,
            out: &mut out,
        };

        exporter.resolved_header(p)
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
                    && p.lit.has_body()
                    && !p.is_poly
                    && !p.is_macro
                    && !self.meta.export.scheduled_bodies.contains(&id)
            })
            .collect();

        // Procedure order, as a scan of every procedure would give.
        completed.sort_unstable();
        completed.dedup();

        let omit = contents == Contents::WithoutBodies;

        self.meta.export.omit_bodies = omit;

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
                    open_blocks: Vec::new(),
                    locals: Vec::new(),
                    procedure: None,
                    code: None,
                    at: None,
                    compound_members: Vec::new(),
                    imported_members: Vec::new(),
                    unbound_params: 0,
                    in_default: false,
                    default_number: None,
                    code_args: Vec::new(),
                    own: false,
                    sources: None,
                    out,
                };
                exporter.resolved_header(p)
            };

            self.meta.export.schedule_body(p, header, scope);
        }

        self.meta.export.omit_bodies = false;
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

        for (p, _header_id, scope) in ready {
            let lit = self.proc(p).lit.clone();

            // The header went out before, and there is no body to add to it.
            if omit
                && self.meta.export.reported_headers.contains(&p)
                && !lit.body().is_some_and(|body| self.reports_structs_of(body))
            {
                self.meta.export.bodiless.push((p, scope));
                continue;
            }

            let span = self.proc(p).span;
            let sig = self.signature(p, span).ok();
            let notes = self.proc(p).decl_notes.clone();

            self.meta.export.omit_bodies = omit;
            let mut ex = Exporter {
                c: Some(self),
                r,
                scope,
                sub: Vec::new(),
                open_blocks: Vec::new(),
                locals: Vec::new(),
                procedure: None,
                code: None,
                at: None,
                compound_members: Vec::new(),
                imported_members: Vec::new(),
                unbound_params: 0,
                in_default: false,
                default_number: None,
                code_args: Vec::new(),
                own: false,
                sources: None,
                out,
            };

            ex.c.as_deref_mut().unwrap().meta.export.exporting_body = Some(p);
            ex.proc(&lit, &notes, Some((p, sig)), span);
            self.meta.export.exporting_body = None;
            self.meta.export.omit_bodies = false;
        }

        count
    }

    /// Remember that the body of `p`, declared in `home`, is yet to be reported (without a
    /// header record: nothing is exported). Procedures a lowered body cannot be are left.
    fn track_body(&mut self, p: ProcId, home: ScopeId) {
        let proc = self.proc(p);

        if proc.is_poly || proc.is_macro || !proc.lit.has_body() {
            return;
        }

        let scope = proc.bindings.unwrap_or(home);

        self.meta.export.schedule_body(p, 0, scope);
    }

    /// Export `Code` value `code` with resolved names and types for `compiler_get_nodes`
    /// (asked for by the interpreter, see `call_thunk`). The registry's records are taken
    /// out meanwhile, as resolving declarations may run compile-time code.
    pub(in crate::sema) fn export_code_typed(&mut self, code: usize) -> Option<(i64, Vec<i64>)> {
        self.adopt_made_codes();

        // `code_of(f)`: f's locals have types once its body is lowered.
        if let Some(p) = self.code_procedure(code)
            && !self.proc(p).is_poly
            && !self.proc(p).is_macro
            && self.proc_func(p, self.proc(p).span).is_ok()
            && self.proc(p).needs_body()
        {
            let _ = self.lower_with_callees(p);
        }

        let shared = self.ct.interp.workspaces()?;
        let (Some(body), Some(scope)) =
            (self.pr.codes.get(code).cloned(), self.get_code_scope(code))
        else {
            return None;
        };
        let mut records = Records::lend(&mut shared.borrow_mut().records);

        self.meta.export.export_into(&records);
        let exported = export_code_in(Some(self), scope, &mut records, (&body, None), Some(code));

        Records::give_back(&mut shared.borrow_mut().records, records);
        Some(exported)
    }
}
