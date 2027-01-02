//! Rewrites the spans of a tree in place.
//!
//! A worker cannot know the file id sema will give its file: that depends on the order the
//! compile loads files in. It parses with a placeholder, and `relocate` rewrites it on the main
//! thread. (Symbols and `AstId`s need no rewrite: both are numbered for the whole process.)
//! An editor compile moves the spans of a file whose text changed the same way, through its own
//! [`SpanMap`] (`Compiler::ide_rebase_file`).
//!
//! Every field holding a `Span` or an `Ident` must be visited here. A field left out
//! keeps its worker value, which `parse_ahead`'s tests catch by comparing against a serial parse.
use super::{
    Arc, Arg, ArraySize, AsmBlock, AsmDecl, AsmItem, AsmOperand, AsmPin, AsmSize, Block, Case,
    CodeBody, Decl, EnumItem, EnumLit, Expr, ExprKind, File, ForOver, Ident, Import, Note, Notes,
    Param, ParsedLeniency, ProcHeader, ProcLit, RunBody, ScopeValue, Span, Stmt, StmtKind,
    StructLit, SwitchStmt, UsingFilter,
};
use crate::fxhash::HashSet;
use crate::source::FileId;

/// The file id a worker parses with. No real file has it, and `Span::NONE`'s differs.
pub const PLACEHOLDER_FILE: FileId = FileId(u32::MAX - 1);

/// What a [`Relocator`] does to the tree it walks.
pub trait SpanMap {
    /// Rewrite one span.
    fn span(&mut self, span: &mut Span);

    /// A procedure literal, before it is walked: the map may put another in its place, which is
    /// then walked instead.
    fn proc_lit(&mut self, _lit: &mut Arc<ProcLit>) {
    }

    /// Every procedure header the walk reaches (of a literal, a type or a lambda), once.
    fn proc_header(&mut self, _header: &ProcHeader) {
    }

    /// The file whose spans all move to another, when the map only renames files: a body not
    /// parsed yet whose spans will name `file` is then told the new one instead of being parsed
    /// now to be walked. `None` (the default) when spans move within a file.
    fn moves_file(&self, _file: FileId) -> Option<FileId> {
        None
    }
}

/// Names the real file instead of `PLACEHOLDER_FILE`.
struct Placeholder(FileId);

impl SpanMap for Placeholder {
    fn span(&mut self, span: &mut Span) {
        if span.file == PLACEHOLDER_FILE {
            span.file = self.0;
        }
    }

    fn moves_file(&self, file: FileId) -> Option<FileId> {
        Some(if file == PLACEHOLDER_FILE {
            self.0
        } else {
            file
        })
    }
}

/// Rewrites every span of the trees it is given through a [`SpanMap`]; a node shared by several
/// of them is rewritten once.
///
/// The map is a type parameter so that the common case, [`relocate`], rewrites each span without a
/// virtual call; the editor passes `dyn SpanMap`.
pub struct Relocator<'m, M: SpanMap + ?Sized = dyn SpanMap + 'm> {
    map: &'m mut M,
    shared: HashSet<*const ()>,
}

/// Rewrites `file`, parsed under `PLACEHOLDER_FILE`, so its spans name `real`.
pub fn relocate(file: &mut File, real: FileId) {
    let mut map = Placeholder(real);
    let mut r = Relocator {
        map: &mut map,
        shared: HashSet::default(),
    };

    file.file = real;
    r.file(file);
}

/// Rewrites a tree built under `PLACEHOLDER_FILE` so its spans name `real`.
pub fn relocate_code(body: &mut CodeBody, real: FileId) {
    let mut map = Placeholder(real);
    let mut r = Relocator {
        map: &mut map,
        shared: HashSet::default(),
    };

    r.code_body(body);
}

/// Rewrites statements built under `PLACEHOLDER_FILE` so their spans name `real`.
pub fn relocate_stmts(stmts: &mut [Stmt], real: FileId) {
    let mut map = Placeholder(real);
    let mut r = Relocator {
        map: &mut map,
        shared: HashSet::default(),
    };

    r.stmts(stmts);
}

/// Calls `found` with every procedure header of `file`.
pub fn for_each_header(file: &mut File, found: impl FnMut(&ProcHeader)) {
    struct Headers<F>(F);

    impl<F: FnMut(&ProcHeader)> SpanMap for Headers<F> {
        fn span(&mut self, _span: &mut Span) {
        }

        fn proc_header(&mut self, header: &ProcHeader) {
            (self.0)(header);
        }
    }

    let mut map = Headers(found);
    let mut r = Relocator {
        map: &mut map,
        shared: HashSet::default(),
    };

    r.file(file);
}

/// Moves spans to start at `base` and names the file of an item's tree (`parser::ITEM_FILE`).
struct ItemFrame(u32);

impl SpanMap for ItemFrame {
    fn span(&mut self, span: &mut Span) {
        if *span != Span::NONE {
            span.file = crate::parser::ITEM_FILE;
            span.start = span.start.wrapping_sub(self.0);
            span.end = span.end.wrapping_sub(self.0);
        }
    }

    fn moves_file(&self, _: FileId) -> Option<FileId> {
        None
    }
}

/// Rewrites the statements and lenient constructs read from a text so their spans are relative
/// to `base`, where the first of them starts (`parser::Item`). Nothing else may hold the nodes of
/// the statements: a node shared with another tree is rewritten there too.
pub fn to_item_frame(stmts: &mut [Stmt], lenient: &mut [ParsedLeniency], base: u32) {
    let mut map = ItemFrame(base);
    let mut r = Relocator {
        map: &mut map,
        shared: HashSet::default(),
    };

    r.stmts(stmts);

    for found in lenient {
        r.span(&mut found.span);
    }
}

/// Rewrites a block built under `PLACEHOLDER_FILE` so its spans name `real`. The tree the block
/// was taken from may share nodes with it: they are rewritten there too, so that tree must not
/// be used again.
pub fn relocate_block(block: &mut Block, real: FileId) {
    let mut map = Placeholder(real);
    let mut r = Relocator {
        map: &mut map,
        shared: HashSet::default(),
    };

    r.block(block);
}

/// Mutable access to an `Arc`'s contents. The tree being relocated is owned by one thread and
/// nothing else holds its nodes, so no reference to the contents exists while it is edited.
#[allow(unsafe_code, clippy::mut_from_ref)]
fn rc_mut<T>(rc: &Arc<T>) -> &mut T {
    // SAFETY: see above. A node reachable twice (`strong_count > 1`) is visited once, through
    // `Relocator::once`, so the edits never alias.
    unsafe { &mut *Arc::as_ptr(rc).cast_mut() }
}

impl<'m> Relocator<'m> {
    /// A relocator that rewrites the shared nodes it meets in place.
    ///
    /// # Safety
    ///
    /// Every `Arc` node of the trees given to it must be held only by the caller's own data,
    /// on this thread, with no reference into any of them alive while it runs: nodes are
    /// edited through their shared pointers.
    #[allow(unsafe_code)]
    pub unsafe fn new(map: &'m mut dyn SpanMap) -> Self {
        Self {
            map,
            shared: HashSet::default(),
        }
    }
}

impl<M: SpanMap + ?Sized> Relocator<'_, M> {
    /// Every statement and lenient construct of `file`.
    pub fn file(&mut self, file: &mut File) {
        for stmt in &mut file.stmts {
            self.stmt(stmt);
        }

        for found in &mut file.lenient {
            self.span(&mut found.span);
        }
    }

    /// A `#code` body or a quoted expression.
    pub fn code_body(&mut self, body: &mut CodeBody) {
        match body {
            CodeBody::Expr(expr) | CodeBody::Null(expr) => self.expr(expr),
            CodeBody::Stmt(stmt) => self.stmt(stmt),
            CodeBody::Block(block) => self.block(block),
        }
    }

    /// A shared `#code` body.
    pub fn code(&mut self, body: &Arc<CodeBody>) {
        if self.once(body) {
            self.code_body(rc_mut(body));
        }
    }

    /// A procedure literal, its header and body.
    pub fn proc_lit(&mut self, lit: &Arc<ProcLit>) {
        if self.once(lit) {
            let lit = rc_mut(lit);

            self.header(&lit.header);

            if let Some(pending) = lit.pending_body()
                && let Some(file) = self.map.moves_file(pending.file())
            {
                pending.move_to(file);
                return;
            }

            if let Some(body) = lit.body_mut() {
                self.block(body);
            }
        }
    }

    /// An `#import` statement.
    pub fn import(&mut self, import: &Arc<Import>) {
        if self.once(import) {
            let import = rc_mut(import);

            self.args(&mut import.params);
            self.opt_ident(&mut import.name);

            if let Some(filter) = &mut import.using {
                self.filter(filter);
            }

            self.span(&mut import.span);
        }
    }

    /// An enum literal.
    pub fn enum_lit(&mut self, lit: &Arc<EnumLit>) {
        if self.once(lit) {
            let lit = rc_mut(lit);

            self.opt_expr(&mut lit.base);
            self.enum_items(&mut lit.items);
            self.notes(&mut lit.notes);
            self.span(&mut lit.span);
        }
    }

    /// True the first time a shared node is met.
    fn once<T>(&mut self, rc: &Arc<T>) -> bool {
        Arc::strong_count(rc) == 1 || self.shared.insert(Arc::as_ptr(rc).cast::<()>())
    }

    /// One span.
    pub fn span(&mut self, span: &mut Span) {
        self.map.span(span);
    }

    /// One name.
    pub fn ident(&mut self, ident: &mut Ident) {
        self.span(&mut ident.span);
    }

    fn idents(&mut self, idents: &mut [Ident]) {
        for ident in idents {
            self.ident(ident);
        }
    }

    fn opt_ident(&mut self, ident: &mut Option<Ident>) {
        if let Some(ident) = ident {
            self.ident(ident);
        }
    }

    /// Notes (`@name`).
    pub fn notes(&mut self, notes: &mut [Note]) {
        for note in notes {
            self.span(&mut note.span);
        }
    }

    fn stmt_notes(&mut self, notes: &mut Notes) {
        if let Some(notes) = &mut notes.0 {
            self.notes(notes);
        }
    }

    fn exprs(&mut self, exprs: &mut [Expr]) {
        for expr in exprs {
            self.expr(expr);
        }
    }

    fn opt_expr(&mut self, expr: &mut Option<Expr>) {
        if let Some(expr) = expr {
            self.expr(expr);
        }
    }

    fn opt_boxed(&mut self, expr: &mut Option<Box<Expr>>) {
        if let Some(expr) = expr {
            self.expr(expr);
        }
    }

    fn args(&mut self, args: &mut [Arg]) {
        for arg in args {
            self.arg(arg);
        }
    }

    fn arg(&mut self, arg: &mut Arg) {
        self.opt_ident(&mut arg.name);
        self.opt_boxed(&mut arg.target);
        self.expr(&mut arg.value);
    }

    /// An expression.
    pub fn expr(&mut self, expr: &mut Expr) {
        self.span(&mut expr.span);

        match &mut expr.kind {
            ExprKind::Ident(..)
            | ExprKind::PolyVar {
                ..
            } => {}
            ExprKind::PolyRestricted {
                restriction, ..
            } => self.expr(restriction),
            ExprKind::Int(..)
            | ExprKind::Float(..)
            | ExprKind::Str(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Uninit
            | ExprKind::Context
            | ExprKind::Char(_)
            | ExprKind::CallerLocation
            | ExprKind::CallerCode
            | ExprKind::ScopeValue(ScopeValue::Caller | ScopeValue::Current)
            | ExprKind::File
            | ExprKind::Line
            | ExprKind::Filepath
            | ExprKind::This
            | ExprKind::CompileTime => {}
            ExprKind::Binary(_, a, b)
            | ExprKind::Index(a, b)
            | ExprKind::Assign {
                target: a,
                value: b,
                ..
            } => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Exists(a, other) => {
                self.expr(a);

                if let Some(other) = other {
                    self.expr(other);
                }
            }
            ExprKind::Unary(_, a)
            | ExprKind::ProcedureOfCall(a)
            | ExprKind::Bytes(a)
            | ExprKind::Backtick(a) => self.expr(a),
            ExprKind::Call {
                callee,
                args,
                ..
            }
            | ExprKind::Bake {
                callee,
                args,
                ..
            } => {
                self.expr(callee);
                self.args(args);
            }
            ExprKind::Member(base, member) => {
                self.expr(base);
                self.ident(member);
            }
            ExprKind::InferredMember(member) => self.ident(member),
            ExprKind::Cast {
                ty,
                value,
                ..
            } => {
                self.opt_boxed(ty);
                self.expr(value);
            }
            ExprKind::Ifx {
                cond,
                then_value,
                else_value,
                ..
            } => {
                self.expr(cond);
                self.opt_boxed(then_value);
                self.opt_boxed(else_value);
            }
            ExprKind::StructLit {
                ty,
                fields,
            } => {
                self.opt_boxed(ty);
                self.args(fields);
            }
            ExprKind::ArrayLit {
                ty,
                elems,
            } => {
                self.opt_boxed(ty);
                self.exprs(elems);
            }
            ExprKind::ArrayType {
                size,
                elem,
            } => {
                if let ArraySize::Fixed(size) = size {
                    self.expr(size);
                }

                self.expr(elem);
            }
            ExprKind::ProcType(header) => self.header(header),
            ExprKind::Proc(lit) => {
                self.map.proc_lit(lit);
                self.proc_lit(lit);
            }
            ExprKind::Lambda {
                header,
                body,
            } => {
                self.header(header);
                self.expr(body);
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::Struct(lit) => self.struct_lit(lit),
            ExprKind::Enum(lit) => self.enum_lit(lit),
            ExprKind::TypeDirective {
                ty,
                from,
                ..
            } => {
                self.expr(ty);

                for t in from {
                    self.expr(t);
                }
            }
            ExprKind::Run {
                body,
                flags,
            } => {
                if self.once(body) {
                    match rc_mut(body) {
                        RunBody::Expr(expr) => self.expr(expr),
                        RunBody::Block(block) => self.block(block),
                    }
                }

                self.idents(flags);
            }
            ExprKind::Code(body, _) => self.code(body),
            ExprKind::Insert(insert) => {
                self.expr(&mut insert.value);
                self.idents(&mut insert.flags);
                self.opt_expr(&mut insert.scope);
                self.args(&mut insert.replacements);
            }
            ExprKind::Location(inner) | ExprKind::ProcedureName(inner) => self.opt_boxed(inner),
            ExprKind::ScopeValue(ScopeValue::Ident(name)) => self.ident(name),
            ExprKind::ScopeValue(ScopeValue::Parent(inner) | ScopeValue::Make(inner)) => {
                self.expr(inner);
            }
            ExprKind::UnknownDirective(directive) => {
                self.ident(&mut directive.name);
                self.idents(&mut directive.flags);
                self.opt_expr(&mut directive.operand);
            }
            ExprKind::Asm(block) => {
                if self.once(block) {
                    self.asm(rc_mut(block));
                }
            }
        }
    }

    fn asm(&mut self, block: &mut AsmBlock) {
        self.idents(&mut block.features);

        for item in &mut block.items {
            match item {
                AsmItem::Inst(inst) => {
                    self.ident(&mut inst.mnemonic);

                    match &mut inst.size {
                        Some(AsmSize::Suffix(ident)) => self.ident(ident),
                        Some(AsmSize::Dynamic(expr)) => self.expr(expr),
                        None => {}
                    }

                    for operand in &mut inst.operands {
                        self.asm_operand(operand);
                    }

                    if let Some((mask, _)) = &mut inst.evex.mask {
                        self.asm_operand(mask);
                    }

                    self.span(&mut inst.span);
                }
                AsmItem::Decl(decl) => self.asm_decl(decl),
            }
        }
    }

    fn asm_operand(&mut self, operand: &mut AsmOperand) {
        match operand {
            AsmOperand::Value(expr) => self.expr(expr),
            AsmOperand::Mem(mem) => {
                for term in &mut mem.terms {
                    self.expr(&mut term.value);
                    self.opt_expr(&mut term.scale);
                }

                self.span(&mut mem.span);
            }
            AsmOperand::Decl(decl) => self.asm_decl(decl),
            AsmOperand::Shift(kind, by) => {
                self.ident(kind);
                self.expr(by);
            }
        }
    }

    fn asm_decl(&mut self, decl: &mut AsmDecl) {
        self.ident(&mut decl.name);
        self.opt_ident(&mut decl.class);

        if let Some(AsmPin::Name(name)) = &mut decl.pin {
            self.ident(name);
        }
    }

    fn params(&mut self, params: &mut [Param]) {
        for param in params {
            self.opt_ident(&mut param.name);

            if let Some(filter) = &mut param.using_filter {
                self.filter(filter);
            }

            self.opt_expr(&mut param.ty);
            self.opt_expr(&mut param.default);
            self.notes(&mut param.notes);
            self.span(&mut param.span);
        }
    }

    /// A procedure header.
    pub fn header(&mut self, header: &Arc<ProcHeader>) {
        if !self.once(header) {
            return;
        }

        let header = rc_mut(header);

        self.map.proc_header(header);
        self.params(&mut header.params);

        for ret in &mut header.returns {
            self.opt_ident(&mut ret.name);
            self.opt_expr(&mut ret.ty);
            self.opt_expr(&mut ret.default);
            self.span(&mut ret.span);
        }

        if let Some(Some(library)) = &mut header.flags.elsewhere {
            self.ident(library);
        }

        self.idents(&mut header.flags.other);

        if let Some(foreign) = &mut header.foreign {
            self.opt_ident(&mut foreign.library);
        }

        for modify in &mut header.modify {
            self.block(modify);
        }

        self.notes(&mut header.notes);
        self.span(&mut header.span);
    }

    /// A struct literal.
    pub fn struct_lit(&mut self, lit: &Arc<StructLit>) {
        if !self.once(lit) {
            return;
        }

        let lit = rc_mut(lit);

        if let Some(tag) = &mut lit.tag {
            self.ident(&mut tag.name);
            self.opt_boxed(&mut tag.ty);
            self.opt_boxed(&mut tag.value);
        }

        self.params(&mut lit.params);
        self.stmts(&mut lit.body);
        self.opt_expr(&mut lit.flags.align);

        for modify in &mut lit.modify {
            self.block(modify);
        }

        self.notes(&mut lit.notes);
        self.span(&mut lit.span);
    }

    fn enum_items(&mut self, items: &mut [EnumItem]) {
        for item in items {
            match item {
                EnumItem::Member(member) => {
                    self.ident(&mut member.name);
                    self.opt_expr(&mut member.value);
                    self.notes(&mut member.notes);
                }
                EnumItem::Insert(expr) => self.expr(expr),
                EnumItem::Using(using) => {
                    self.expr(&mut using.value);
                    self.filter(&mut using.filter);
                }
                EnumItem::If {
                    cond,
                    then_items,
                    else_items,
                } => {
                    self.expr(cond);
                    self.enum_items(then_items);
                    self.enum_items(else_items);
                }
            }
        }
    }

    /// A block.
    pub fn block(&mut self, block: &mut Block) {
        self.stmts(&mut block.stmts);
        self.span(&mut block.span);
    }

    /// Statements.
    pub fn stmts(&mut self, stmts: &mut [Stmt]) {
        for stmt in stmts {
            self.stmt(stmt);
        }
    }

    /// A declaration.
    pub fn decl(&mut self, decl: &Arc<Decl>) {
        if !self.once(decl) {
            return;
        }

        let decl = rc_mut(decl);

        self.idents(&mut decl.names);
        self.opt_expr(&mut decl.ty);

        if let Some(pending) = decl.value.pending()
            && let Some(file) = self.map.moves_file(pending.file())
        {
            pending.move_to(file);
        } else if let Some(value) = decl.value.get_mut() {
            self.expr(value);
        }

        self.stmt_notes(&mut decl.notes);
        self.span(&mut decl.span);

        if let Some(rare) = &mut decl.rare {
            self.exprs(&mut rare.extra_values);

            for target in rare.targets.iter_mut().flatten() {
                self.expr(target);
            }

            if let Some(filter) = &mut rare.using_filter {
                self.filter(filter);
            }

            self.opt_expr(&mut rare.align);
            self.idents(&mut rare.flags);

            if let Some(foreign) = &mut rare.foreign {
                self.opt_ident(&mut foreign.library);
            }

            self.opt_expr(&mut rare.union_tag);
        }
    }

    /// A `using` filter.
    pub fn filter(&mut self, filter: &mut UsingFilter) {
        match filter {
            UsingFilter::None | UsingFilter::NoParameters => {}
            UsingFilter::Only(names) | UsingFilter::Except(names) => self.idents(names),
            UsingFilter::Map(pairs) => {
                for (from, to) in pairs {
                    self.ident(from);
                    self.ident(to);
                }
            }
            UsingFilter::Computed {
                expr, ..
            } => self.expr(expr),
        }
    }

    fn case(&mut self, case: &mut Case) {
        self.exprs(&mut case.values);
        self.stmts(&mut case.body);
        self.span(&mut case.span);
    }

    fn switch(&mut self, switch: &mut SwitchStmt) {
        self.expr(&mut switch.value);

        for case in &mut switch.cases {
            self.case(case);
        }

        self.span(&mut switch.header);
    }

    /// One statement.
    pub fn stmt(&mut self, stmt: &mut Stmt) {
        self.span(&mut stmt.span);
        self.stmt_notes(&mut stmt.notes);

        match &mut stmt.kind {
            StmtKind::Decl(decl) | StmtKind::AddContext(decl) => self.decl(decl),
            StmtKind::Expr(expr) => self.expr(expr),
            StmtKind::Assign {
                lhs,
                rhs,
                ..
            } => {
                self.exprs(lhs);
                self.exprs(rhs);
            }
            StmtKind::Block(block) => self.block(block),
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                self.expr(cond);
                self.stmt(then_branch);

                if let Some(branch) = else_branch {
                    self.stmt(branch);
                }
            }
            StmtKind::Switch(switch) | StmtKind::StaticSwitch(switch) => self.switch(switch),
            StmtKind::While(w) => {
                self.opt_ident(&mut w.label);
                self.expr(&mut w.cond);
                self.stmt(&mut w.body);
            }
            StmtKind::For(f) => {
                self.opt_ident(&mut f.it);
                self.opt_ident(&mut f.index);
                self.opt_expr(&mut f.pointer_if);
                self.opt_expr(&mut f.reverse_if);
                self.opt_expr(&mut f.iterator);

                match &mut f.over {
                    ForOver::Range(a, b) => {
                        self.expr(a);
                        self.expr(b);
                    }
                    ForOver::Collection(expr) => self.expr(expr),
                }

                self.stmt(&mut f.body);
                self.idents(&mut f.flags);
            }
            StmtKind::Break(label) | StmtKind::Continue(label) | StmtKind::Remove(label) => {
                self.opt_ident(label);
            }
            StmtKind::Return {
                values, ..
            } => self.args(values),
            StmtKind::Defer {
                body,
                scope,
                ..
            } => {
                self.opt_boxed(scope);
                self.stmt(body);
            }
            StmtKind::Using(using) => {
                self.expr(&mut using.value);
                self.filter(&mut using.filter);
            }
            StmtKind::PushContext(push) => {
                self.expr(&mut push.context);
                self.stmt(&mut push.body);
            }
            StmtKind::StaticIf(s) => {
                self.expr(&mut s.cond);
                self.stmts(&mut s.then_branch);
                self.stmts(&mut s.else_branch);

                for braces in [&mut s.then_braces, &mut s.else_braces]
                    .into_iter()
                    .flatten()
                {
                    self.span(braces);
                }

                self.span(&mut s.then_arm);

                if let Some(arm) = &mut s.else_arm {
                    self.span(arm);
                }
            }
            StmtKind::Insert(insert) => {
                self.expr(&mut insert.value);
                self.idents(&mut insert.flags);
                self.opt_expr(&mut insert.scope);
                self.args(&mut insert.replacements);
            }
            StmtKind::Assert(assert) => {
                if self.once(assert) {
                    let assert = rc_mut(assert);

                    if let Some(pending) = assert.cond.pending()
                        && let Some(file) = self.map.moves_file(pending.file())
                    {
                        pending.move_to(file);
                    } else {
                        self.expr(assert.cond.get_mut());
                    }

                    self.opt_expr(&mut assert.message);
                    self.exprs(&mut assert.args);
                }
            }
            StmtKind::Run(expr) | StmtKind::Place(expr) | StmtKind::Overlay(expr) => {
                self.expr(expr);
            }
            StmtKind::Import(import) => self.import(import),
            StmtKind::Load {
                span, ..
            } => self.span(span),
            StmtKind::Scope(_) | StmtKind::Through | StmtKind::Empty => {}
            StmtKind::ModuleParameters(module) => {
                self.params(&mut module.params);
                self.params(&mut module.runtime_params);

                if let Some(body) = &mut module.body {
                    self.block(body);
                }
            }
            StmtKind::Placeholder(names) => self.idents(names),
            StmtKind::Directive(directive) => {
                self.ident(&mut directive.name);
                self.idents(&mut directive.flags);
                self.exprs(&mut directive.args);
            }
            StmtKind::PushContextDefer(push) => {
                self.opt_expr(&mut push.scope);
                self.expr(&mut push.context);
            }
            StmtKind::ScopeBind(bind) => {
                self.expr(&mut bind.scope);
                self.idents(&mut bind.names);
            }
            StmtKind::Case(case) => {
                if self.once(case) {
                    self.case(rc_mut(case));
                }
            }
        }
    }
}
