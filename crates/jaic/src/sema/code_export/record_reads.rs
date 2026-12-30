//! What checked compile-time code can read of code records.
//!
//! A TYPECHECKED message leaves out the pointers and lists nothing can read
//! (`Compiler::set_node_reads`), so every way to read one must be noted here. Naming a member
//! notes that member. Code that can look at a record without naming its members (through raw
//! memory, a type description, foreign code) or after the run that got it (the context, a run's
//! result, a variable that later code names: `kept`) counts as reading everything. Copying, comparing
//! or keeping typed pointers needs no note: whoever follows one names a member. Only programs that
//! wait for messages count (`SourceMap::note_messages_taken`).
use jaic_syntax::source::{ALL_RECORDS, code_record};

use super::Exporter;
use super::state::ExportState;
use crate::ast::walk::{Node, walk_node};
use crate::build::public_api::Operation;
use crate::fxhash::{HashMap, HashSet};
use crate::sema::{Compiler, FileId, Span, Sym, TypeId, ast};
use crate::types::{ArrayKind, LayoutState, StructId, TypeKind};

#[derive(Default)]
pub(super) struct ReadState {
    /// Whether a struct is a code record, by struct (its name when it is).
    records: HashMap<StructId, Option<Sym>>,
    /// Whether memory of a type holds or points to a record, once known.
    leads: HashMap<TypeId, bool>,
    /// Types whose description was asked for, already accounted for.
    reflected: HashSet<TypeId>,
    /// What could not be answered yet, by each struct on the way that is not laid out. Laying one
    /// out is part of lowering the first code that uses its members, so whatever is still here
    /// when a run starts is about memory that run cannot look into.
    waiting: HashMap<StructId, HashSet<Waiting>>,
    /// What waited for a struct that has been laid out since, to be asked again before the next
    /// run (`Compiler::settle_record_reads`).
    ready: HashSet<Waiting>,
    /// The global variables that can keep a record from one run to the next.
    kept: HashSet<Sym>,
    /// The runs that have started.
    started: HashSet<Span>,
    /// What there was of `kept` and of source files when `Compiler::settle_kept_nodes` last looked.
    looked_at: (usize, usize),
    /// Checked code asks for the program's type table, which describes the records too.
    type_table: bool,
    /// Checked code has a description of a record, so it can have an untyped pointer to one.
    described: bool,
    /// The types `Compiler::record_reach` has seen and still has to look at. Kept between calls,
    /// as it is asked about every type that is converted or reflected.
    seen: HashSet<TypeId>,
    next: Vec<TypeId>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Waiting {
    /// Any other way in than members was opened to memory of this type.
    Opened(TypeId),
    Converted {
        from: TypeId,
        to: TypeId,
        library: bool,
    },
    Reflected(TypeId),
    /// A global variable of this type may be left to a later run.
    Kept(Sym, TypeId),
}

/// What memory of a type reaches through its members, elements and pointers.
#[derive(Default)]
struct Reach {
    records: Vec<Sym>,
    message: bool,
    /// The structs on the way that are not laid out: there may be more behind them.
    unknown: Vec<StructId>,
    /// An `Any` on the way, which can hold a pointer to anything.
    any: bool,
    /// What the procedures on the way take and return.
    signatures: Vec<TypeId>,
}

impl Compiler {
    /// The code record `s` is, by name (`Code_Declaration`, `Typechecked`), or `None`.
    fn code_record_name(&mut self, s: StructId) -> Option<Sym> {
        if let Some(&known) = self.meta.export.record_reads.records.get(&s) {
            return known;
        }

        let record = code_record(self.ty.types.struct_info(s).name.as_str()).map(Sym::intern);

        self.meta.export.record_reads.records.insert(s, record);
        record
    }

    /// Whether `s` is the base of the compiler's messages, which a program casts to the kind it is.
    fn is_message_base(&self, s: StructId) -> bool {
        let info = self.ty.types.struct_info(s);

        info.name.as_str() == "Message"
            && info
                .fields
                .iter()
                .any(|f| f.name.is_some_and(|n| n.as_str() == "workspace"))
    }

    /// A body lowered now read a record: it is lowered again by the next build rather than taken
    /// from the cache, which would not note the read.
    fn note_record_read(&mut self, record: &str, field: &str) {
        self.src.sources.note_node_read(record, field);
        self.effects_taint();
    }

    /// Code is about to see records by other means than their members: nothing is left out.
    pub(in crate::sema) fn note_all_records_read(&mut self) {
        self.note_record_read(ALL_RECORDS, "*");
    }

    /// Checked code reads member `index` of struct `s`.
    pub(in crate::sema) fn note_member_read(&mut self, s: StructId, index: usize) {
        if let Some(record) = self.code_record_name(s) {
            if let Some(field) = self.ty.types.struct_info(s).fields[index].name {
                self.note_record_read(record.as_str(), field.as_str());
            }

            return;
        }

        let info = self.ty.types.struct_info(s);
        let field = &info.fields[index];
        let ty = field.ty;

        // The context outlives the run that stored a record in it.
        if self
            .ty
            .context_type
            .and_then(|t| self.ty.types.as_struct(t))
            == Some(s)
        {
            self.note_opened(ty);
        } else if (info.is_union || field.overlay) && !self.is_library_struct(s) {
            // A member that shares storage with a record pointer reads its bytes. In the
            // compiler's own records a tag says which member is there (`Code_Literal.value_type`),
            // and none is left out.
            for other in info.fields.clone().iter().filter(|other| other.ty != ty) {
                self.note_converted(other.ty, ty, false);
            }
        }
    }

    /// A value of struct type `ty` converted to one of its `#as` members, which reads
    /// the member without naming it (a `Typechecked` passed for its node).
    pub(in crate::sema) fn note_converting_members(&mut self, ty: TypeId) {
        let Some(s) = self.ty.types.as_struct(self.ty.types.repr_struct(ty)) else {
            return;
        };

        if self.code_record_name(s).is_none() {
            return;
        }

        for index in 0..self.ty.types.struct_info(s).fields.len() {
            let types = &self.ty.types;

            if types.converts(&types.struct_info(s).fields[index]) {
                self.note_member_read(s, index);
            }
        }
    }

    /// Checked code asks for the description of `ty` (`type_info`, boxing into `Any`, a `Type`
    /// at run time): it can read every member of the records it reaches from there.
    pub(in crate::sema) fn note_type_reflected(&mut self, ty: TypeId) {
        if self.meta.export.record_reads.reflected.contains(&ty) {
            // Noted once; the body asking now has to be lowered again all the same.
            if self.leads_to_record(ty) == Some(true) {
                self.effects_taint();
            }

            return;
        }

        let reach = self.record_reach(ty);

        for record in &reach.records {
            self.note_record_read(record.as_str(), "*");
        }

        if !reach.records.is_empty() {
            self.meta.export.record_reads.described = true;
            self.note_descriptions();
        }

        if reach.unknown.is_empty() {
            self.meta.export.record_reads.reflected.insert(ty);
        } else {
            self.wait_for_layout(Waiting::Reflected(ty));
        }
    }

    /// Checked code calls a procedure of the `Compiler` module that the compiler provides.
    pub(in crate::sema) fn note_operation_used(&mut self, operation: Operation) {
        if operation.sees_whole_records() {
            self.note_all_records_read();
        }

        match operation {
            Operation::WaitForMessage => {
                self.src.sources.note_messages_taken();
                self.effects_taint();
            }
            Operation::TypeTable | Operation::RuntimeInfo => {
                self.meta.export.record_reads.type_table = true;
                self.effects_taint();
                self.note_descriptions();
            }
            _ => {}
        }
    }

    /// With the type table and an untyped pointer to one record, code can read any kind of record
    /// as what it is. Either alone shows nothing.
    fn note_descriptions(&mut self) {
        let reads = &self.meta.export.record_reads;

        if reads.type_table && reads.described {
            self.note_all_records_read();
        }
    }

    /// The program declares the global variable `name` of type `ty`.
    pub(in crate::sema) fn note_global(&mut self, name: Sym, ty: TypeId, decl: &ast::Decl) {
        let stays = decl.foreign().is_some()
            || decl.is_exported()
            || decl.flags().iter().any(|f| f.name.as_str() == "no_reset")
            || self.is_library_file(decl.span.file);

        if stays {
            // Seen by foreign code, by the compiled program, or by code that is not the program's.
            self.note_opened(ty);
        } else if self.src.sources.names_code_records() {
            self.note_kept(name, ty);
        }
    }

    fn note_kept(&mut self, name: Sym, ty: TypeId) {
        let mut seen = HashSet::default();
        let mut next = vec![ty];
        let mut unknown = Vec::new();

        while let Some(ty) = next.pop() {
            if !seen.insert(ty) {
                continue;
            }

            let reach = self.record_reach(ty);

            if reach.any || reach.message || !reach.records.is_empty() {
                self.meta.export.record_reads.kept.insert(name);
                return;
            }

            // A procedure can hand out what the run that stored it had.
            next.extend(reach.signatures);
            unknown.extend(reach.unknown);
        }

        if !unknown.is_empty() {
            self.wait_for_structs(unknown, Waiting::Kept(name, ty));
        }
    }

    pub(in crate::sema) fn note_run_started(&mut self, span: Span) {
        if self.src.sources.names_code_records() {
            self.meta.export.record_reads.started.insert(span);
        }
    }

    /// The run about to take a message has everything it reaches checked. Whether the message can
    /// leave something out although a variable may keep its nodes for another run.
    pub(in crate::sema) fn settle_kept_nodes(&mut self) {
        let reads = &self.meta.export.record_reads;
        let now = (reads.kept.len(), self.src.sources.len());

        if reads.kept.is_empty() || reads.looked_at == now || !self.src.sources.takes_messages() {
            return;
        }

        let read = self.kept_nodes_are_read_later(&reads.kept, &reads.started);

        self.meta.export.record_reads.looked_at = now;

        if read {
            self.note_all_records_read();
        }
    }

    /// Whether `s` is declared by the standard library.
    fn is_library_struct(&self, s: StructId) -> bool {
        self.ty
            .struct_asts
            .get(&s)
            .is_some_and(|source| self.is_library_file(source.lit.span.file))
    }

    /// Memory of type `ty` is handed to something that is not checked code reading members now:
    /// foreign code, `#asm`, a variable or a result a later run reads.
    pub(in crate::sema) fn note_opened(&mut self, ty: TypeId) {
        if !self.src.sources.names_code_records() {
            return;
        }

        match self.leads_to_record(ty) {
            Some(true) => self.note_all_records_read(),
            Some(false) => {}
            None => self.wait_for_layout(Waiting::Opened(ty)),
        }
    }

    /// Code in `file` converts a value of type `from` to `to`.
    pub(in crate::sema) fn note_conversion(&mut self, from: TypeId, to: TypeId, file: FileId) {
        if to == TypeId::ANY
            || self.ty.types.repr(to) == TypeId::BOOL
            || !self.src.sources.names_code_records()
            || self.leads_to_record(from) == Some(false)
        {
            return;
        }

        let library = self.is_library_file(file);

        self.note_converted(from, to, library);
    }

    fn note_converted(&mut self, from: TypeId, to: TypeId, library: bool) {
        match self.hides_record(from, to, library) {
            Some(true) => self.note_all_records_read(),
            Some(false) => {}
            None => self.wait_for_layout(Waiting::Converted {
                from,
                to,
                library,
            }),
        }
    }

    /// Whether memory of type `from` seen as `to` shows a record's bytes under other types than
    /// its own; `None` until the structs in it are laid out.
    fn hides_record(&mut self, from: TypeId, to: TypeId, library: bool) -> Option<bool> {
        if !self.leads_to_record(from)? {
            return Some(false);
        }

        // The standard library's containers move and compare the pointers they hold. They see a
        // record's own bytes only when they hold the record itself.
        if library {
            let held = self
                .ty
                .types
                .pointee(self.ty.types.repr(from))
                .unwrap_or(from);

            if !self.holds_record(held)? {
                return Some(false);
            }
        }

        Some(!self.same_records(from, to))
    }

    /// Whether `from` and `to` are the same pointers and arrays around records, or around structs
    /// one of which is a base of the other.
    fn same_records(&mut self, from: TypeId, to: TypeId) -> bool {
        let (mut from, mut to) = (self.ty.types.repr(from), self.ty.types.repr(to));

        loop {
            // The elements of a fixed array lie where the array does.
            while let TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(_),
            } = *self.ty.types.kind(from)
            {
                from = self.ty.types.repr(elem);
            }

            while let TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(_),
            } = *self.ty.types.kind(to)
            {
                to = self.ty.types.repr(elem);
            }

            if from == to {
                return true;
            }

            match (self.ty.types.kind(from), self.ty.types.kind(to)) {
                (&TypeKind::Pointer(a), &TypeKind::Pointer(b))
                | (
                    &TypeKind::Array {
                        elem: a, ..
                    },
                    &TypeKind::Array {
                        elem: b, ..
                    },
                ) => (from, to) = (self.ty.types.repr(a), self.ty.types.repr(b)),
                _ => break,
            }
        }

        let (Some(a), Some(b)) = (self.ty.types.as_struct(from), self.ty.types.as_struct(to))
        else {
            return false;
        };

        (self.code_record_name(a).is_some() && self.code_record_name(b).is_some())
            || matches!(self.subtype_offset(from, to, Span::NONE), Ok(Some(_)))
            || matches!(self.subtype_offset(to, from, Span::NONE), Ok(Some(_)))
    }

    /// Whether a value of type `ty` has a record in place, not behind a pointer.
    fn holds_record(&mut self, ty: TypeId) -> Option<bool> {
        let ty = self.ty.types.repr(ty);

        if let TypeKind::Array {
            elem,
            kind: ArrayKind::Fixed(_),
        } = *self.ty.types.kind(ty)
        {
            return self.holds_record(elem);
        }

        let Some(s) = self.ty.types.as_struct(ty) else {
            return Some(false);
        };

        if self.code_record_name(s).is_some() || self.is_message_base(s) {
            return Some(true);
        }

        let info = self.ty.types.struct_info(s);

        if info.layout != LayoutState::Done {
            return None;
        }

        for field in info.fields.clone().iter() {
            if self.holds_record(field.ty)? {
                return Some(true);
            }
        }

        Some(false)
    }

    /// Whether memory of type `ty` holds or points to a record.
    fn leads_to_record(&mut self, ty: TypeId) -> Option<bool> {
        if let Some(&known) = self.meta.export.record_reads.leads.get(&ty) {
            return Some(known);
        }

        let reach = self.record_reach(ty);
        let leads = !reach.records.is_empty() || reach.message;

        if !leads && !reach.unknown.is_empty() {
            return None;
        }

        self.meta.export.record_reads.leads.insert(ty, leads);
        Some(leads)
    }

    fn record_reach(&mut self, ty: TypeId) -> Reach {
        let mut reach = Reach::default();
        let reads = &mut self.meta.export.record_reads;
        let mut seen = std::mem::take(&mut reads.seen);
        let mut next = std::mem::take(&mut reads.next);

        seen.clear();
        next.push(ty);

        while let Some(ty) = next.pop() {
            if !seen.insert(ty) {
                continue;
            }

            match *self.ty.types.kind(ty) {
                TypeKind::Pointer(to) => next.push(to),
                TypeKind::Array {
                    elem, ..
                } => next.push(elem),
                TypeKind::Any => reach.any = true,
                TypeKind::Proc(ref signature) => {
                    reach.signatures.extend(&signature.params);
                    reach.signatures.extend(&signature.returns);
                }
                TypeKind::Distinct(_) => next.push(self.ty.types.repr(ty)),
                TypeKind::Struct(s) => {
                    reach.records.extend(self.code_record_name(s));
                    reach.message |= self.is_message_base(s);

                    let info = self.ty.types.struct_info(s);

                    if info.layout != LayoutState::Done {
                        reach.unknown.push(s);
                    }

                    next.extend(info.fields.iter().map(|f| f.ty));
                }
                _ => {}
            }
        }

        let reads = &mut self.meta.export.record_reads;

        reads.seen = seen;
        reads.next = next;
        reach
    }

    fn wait_for_layout(&mut self, question: Waiting) {
        if !self.src.sources.names_code_records() {
            return;
        }

        let (Waiting::Opened(ty)
        | Waiting::Converted {
            from: ty, ..
        }
        | Waiting::Reflected(ty)
        | Waiting::Kept(_, ty)) = question;
        let missing = self.record_reach(ty).unknown;

        self.wait_for_structs(missing, question);
    }

    fn wait_for_structs(&mut self, missing: Vec<StructId>, question: Waiting) {
        for s in missing {
            self.meta
                .export
                .record_reads
                .waiting
                .entry(s)
                .or_default()
                .insert(question);
        }

        // What the answer notes belongs to this body, and comes after it.
        self.effects_taint();
    }

    /// Struct `s` has its members now.
    pub(in crate::sema) fn note_struct_laid_out(&mut self, s: StructId) {
        let reads = &mut self.meta.export.record_reads;

        if let Some(questions) = reads.waiting.remove(&s) {
            reads.ready.extend(questions);
        }
    }

    /// Answer what waited for a struct's layout, before code that may read a message runs.
    pub(in crate::sema) fn settle_record_reads(&mut self) {
        for question in std::mem::take(&mut self.meta.export.record_reads.ready) {
            match question {
                Waiting::Opened(ty) => self.note_opened(ty),
                Waiting::Converted {
                    from,
                    to,
                    library,
                } => self.note_converted(from, to, library),
                Waiting::Reflected(ty) => self.note_type_reflected(ty),
                Waiting::Kept(name, ty) => self.note_kept(name, ty),
            }
        }
    }
}

/// What a TYPECHECKED message is asked for as a whole, besides single members.
#[derive(Clone, Copy)]
pub(super) struct Wanted {
    /// `Code_Node.type`.
    types: bool,
    /// The nodes inside each item (`Typechecked.subexpressions`), however they hang together.
    nodes: bool,
    /// The structs of the program, wherever one is written.
    structs: bool,
}

impl Default for Wanted {
    fn default() -> Self {
        Self {
            types: true,
            nodes: true,
            structs: true,
        }
    }
}

impl Exporter<'_> {
    fn wanted(&self) -> Wanted {
        self.c.as_deref().map_or_default(|c| c.meta.export.wanted)
    }

    /// The record for the `type` member of a node: 0 when nothing reads that member.
    pub(super) fn node_type(&mut self, ty: Option<TypeId>) -> i64 {
        ty.filter(|_| self.wants_types())
            .map_or(0, |ty| self.ty(ty))
    }

    pub(super) fn wants_types(&self) -> bool {
        self.wanted().types
    }

    /// Whether the nodes that hang from the member `field` of `record` can be reached, through
    /// that member or in the list of every node of the item.
    pub(super) fn follows(&self, record: &str, field: &str) -> bool {
        self.wanted().nodes || self.reads(record, field)
    }

    /// [`Self::follows`], or `written` has a struct in it that the message's lists of structs hold.
    pub(super) fn follows_or_lists<'n>(
        &self,
        (record, field): (&str, &str),
        written: impl IntoIterator<Item = Node<'n>>,
    ) -> bool {
        self.follows(record, field) || self.lists_struct_in(written)
    }

    /// Whether the message's lists of structs are read and `written` has one in it.
    pub(super) fn lists_struct_in<'n>(&self, written: impl IntoIterator<Item = Node<'n>>) -> bool {
        self.wanted().structs && written.into_iter().any(holds_struct)
    }
}

impl Compiler {
    /// Whether `body` declares a struct for a list of structs that is read.
    pub(super) fn reports_structs_of(&self, body: &ast::Block) -> bool {
        self.meta.export.wanted.structs && body.stmts.iter().any(|s| holds_struct(s.into()))
    }
}

fn holds_struct(node: Node<'_>) -> bool {
    let mut found = false;

    walk_node(node, &mut Vec::new(), &mut |node, _| {
        let nested: Option<&[ast::Stmt]> = match node.expr().map(|e| &e.kind) {
            Some(ast::ExprKind::Struct(_)) => {
                found = true;
                None
            }
            Some(ast::ExprKind::Proc(lit)) => lit.body().map(|body| &*body.stmts),
            _ => None,
        };

        found = found || nested.is_some_and(|stmts| stmts.iter().any(|s| holds_struct(s.into())));
        !found
    });

    found
}

impl ExportState {
    /// Leave out of what is exported next what nothing reads (`true`), or nothing.
    pub(super) fn gate(&mut self, gating: bool) {
        self.gating = gating;
        self.wanted = Wanted {
            types: self.reads("Code_Node", "type"),
            nodes: self.reads("Typechecked", "subexpressions")
                || self.reads("Typechecked", "expressions"),
            structs: self.reads("Message_Typechecked", "structs")
                || self.reads("Message_Typechecked", "all"),
        };
    }

    /// Whether the member `field` of the record `record` is read, or does not need to be
    /// (outside a TYPECHECKED message everything is exported).
    pub(super) fn reads(&self, record: &str, field: &str) -> bool {
        !self.gating
            || self
                .node_reads
                .as_ref()
                .is_none_or(|reads| reads.wants(record, field))
    }
}
