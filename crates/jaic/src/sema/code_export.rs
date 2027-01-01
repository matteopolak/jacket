//! Export of the workspace's syntax trees, types and files as records for
//! metaprograms (`Message_Typechecked`, `Message_File`, `Message_Import`; see
//! `crate::records`).
//!
//! Each top-level declaration of a user module (anything outside the system
//! module directory and Preload) is resolved and exported once. Already resolved
//! library declarations and called concrete bodies also participate, sharing
//! canonical headers and body scheduling across modules. Lowered expression results
//! retain their checked procedure-instance types; untyped syntax remains untyped.
//! The record of every exported procedure body remembers its procedure, so
//! `compiler_modify_procedure` can map a modified statement list back.
mod arguments;
mod asm_syntax;
mod constants;
mod decls;
mod expr;
mod files;
mod flags;
mod instance;
mod kept;
mod members;
mod modify;
mod names;
mod procs;
mod record_reads;
mod state;
mod stmt;
mod syntax;
mod type_records;
mod typechecked;

pub use self::constants::message_kind;
use self::constants::node;
pub use self::procs::export_code;
pub use self::state::{ExportState, FileEvent, Modification};
pub use self::typechecked::Contents;
use super::typed::{Place, Unit};
use super::{Compiler, ProcId, ScopeId, Span, Sym, TypeId, ast};
use crate::builtin_keys::SyntaxKey;
use crate::lang_items;
use crate::records::{FieldRef, Name, Record, RecordTag, Records};

/// The names of the fields every node record has, interned once per thread. A node is made
/// for each piece of syntax exported, so they are not looked up by text each time.
#[derive(Clone, Copy)]
struct NodeNames {
    kind: Name,
    enclosing_load: Name,
    l0: Name,
    c0: Name,
    l1: Name,
    c1: Name,
    serial: Name,
}

thread_local! {
    static NODE_NAMES: NodeNames = NodeNames {
        kind: Name::intern("kind"),
        enclosing_load: Name::intern("enclosing_load"),
        l0: Name::intern("l0"),
        c0: Name::intern("c0"),
        l1: Name::intern("l1"),
        c1: Name::intern("c1"),
        serial: Name::intern("serial"),
    };
}

#[derive(Default)]
struct Typechecked {
    declarations: Vec<(i64, Vec<i64>)>,
    headers: Vec<(i64, Vec<i64>)>,
    bodies: Vec<(i64, Vec<i64>)>,
    structs: Vec<(i64, Vec<i64>)>,
}

/// Where the node of `span` ends: a statement's range leaves out the `;` that ends it, which
/// the spans of `if`, `while`, `return` and the other statements with a keyword take in.
fn node_end(text: &str, span: Span) -> u32 {
    let written = text.get(span.start as usize..span.end as usize);

    match written.and_then(|written| written.strip_suffix(';')) {
        Some(body) => span.start + body.trim_end().len() as u32,
        None => span.end,
    }
}

pub(super) struct Exporter<'a> {
    /// `None` for `#code` exported from the interpreter (no types or locations).
    c: Option<&'a mut Compiler>,
    /// The files the location directives in `#code` are read from when `c` is `None`.
    sources: Option<crate::source::SourceMap>,
    r: &'a mut Records,
    /// Scope type expressions are evaluated in.
    scope: ScopeId,
    /// Every node record made for the current top-level item.
    sub: Vec<i64>,
    /// The blocks made so far that no block surrounds yet (`Code_Block.parent`).
    open_blocks: Vec<i64>,
    /// Declaration records in scope inside the tree being exported (parameters and
    /// earlier local declarations, innermost last): what an identifier resolves to first.
    locals: Vec<(Sym, i64)>,
    /// Body whose checked results are being exported (templates have no snapshot).
    procedure: Option<ProcId>,
    /// Standalone quoted code has its own optional checking pass.
    code: Option<usize>,
    /// The frame of the typed tree the syntax being exported was checked in, when it is not the
    /// first one of the scope or code it belongs to (`Exporter::place`).
    at: Option<Place>,
    /// The records are for this compiler's own compile-time code (`compiler_get_nodes`):
    /// types refer to its real descriptors.
    own: bool,
    /// The name declarations of the compound declaration just exported, for the block's
    /// `members`.
    compound_members: Vec<i64>,
    /// The names a struct body brings in with `using`, for the body block that is next built.
    imported_members: Vec<(Sym, Span)>,
    /// How many polymorphic struct bodies enclose what is being exported. Their parameters are
    /// unbound here, so a type written in one is not evaluated (an anonymous struct would be
    /// made in this scope, without the parameters its members name).
    unbound_params: usize,
    /// Set during the export of a parameter with a default: the checks that fixed the
    /// default's type recorded none for its nodes, so each is typed by checking it here.
    in_default: bool,
    /// The number literal a parameter's default is, and the parameter's type: the literal
    /// ends up with that type.
    default_number: Option<(Span, TypeId)>,
    /// The code each parameter of the macro being expanded stands for, innermost last: what
    /// an `#insert` of that parameter expands to.
    code_args: Vec<(Sym, i64)>,
    out: &'a mut Typechecked,
}

fn bin_op(op: ast::BinOp) -> i64 {
    use ast::BinOp as B;

    match op {
        B::Add => b'+' as i64,
        B::Sub => b'-' as i64,
        B::Mul => b'*' as i64,
        B::Div => b'/' as i64,
        B::Rem => b'%' as i64,
        B::BitAnd => b'&' as i64,
        B::BitOr => b'|' as i64,
        B::BitXor => b'^' as i64,
        B::Lt => b'<' as i64,
        B::Gt => b'>' as i64,
        B::Eq => 131,
        B::Ne => 132,
        B::And => 133,
        B::Or => 134,
        B::Le => 135,
        B::Ge => 136,
        B::Shl => 137,
        B::Shr | B::ShrLogical => 138,
        B::Rotl => 139,
        B::Rotr => 140,
    }
}

/// `Code_Binary_Operator.Flags.SHIFT_MARKED_AS_LOGICAL`.
const SHIFT_MARKED_AS_LOGICAL: i64 = 0x1;

fn assign_op(op: ast::AssignOp) -> i64 {
    use ast::BinOp as B;

    match op {
        ast::AssignOp::Assign => b'=' as i64,
        ast::AssignOp::Op(op) => match op {
            B::Add => 145,
            B::Sub => 146,
            B::Mul => 147,
            B::Div => 148,
            B::Rem => 149,
            B::Shl => 150,
            B::Shr | B::ShrLogical => 151,
            B::Rotl => 152,
            B::Rotr => 153,
            B::BitAnd => 154,
            B::BitOr => 155,
            B::BitXor => 156,
            B::And => 157,
            B::Or => 158,
            other => bin_op(other),
        },
    }
}

impl Exporter<'_> {
    /// Where the typed tree has what checking decided about the syntax being exported.
    pub(super) fn place(&self) -> Option<Place> {
        let c = self.c.as_deref()?;

        self.at.or_else(|| match self.code {
            Some(code) if self.procedure.is_none() => Some(Place::root(Unit::Code(code))),
            _ => c.unit_of_scope(self.scope).map(Place::root),
        })
    }

    /// Whether checked compile-time code can read the member `field` of the code record `record`
    /// (always, outside a TYPECHECKED message).
    pub(super) fn reads(&self, record: &str, field: &str) -> bool {
        self.c
            .as_deref()
            .is_none_or(|c| c.meta.export.reads(record, field))
    }

    fn eval_type(&mut self, expr: &ast::Expr) -> Option<TypeId> {
        if self.unbound_params > 0 {
            return None;
        }

        let scope = self.scope;
        let c = self.c.as_deref_mut()?;
        let ast::ExprKind::Ident(name) = &expr.kind else {
            return c.eval_type(scope, expr).ok();
        };

        c.meta.export.refresh_name_caches(c.ns.entities.len());

        if let Some(&cached) = c.meta.export.type_names.get(&(scope, *name)) {
            return cached;
        }

        let found = c.eval_type(scope, expr).ok();

        // Evaluating may have added entities, which drops the caches; the result is still good.
        c.meta.export.refresh_name_caches(c.ns.entities.len());
        c.meta.export.type_names.insert((scope, *name), found);
        found
    }

    /// A node record with the `Code_Node` fields filled in.
    fn node(&mut self, tag: RecordTag, kind: i64, span: Span) -> Record {
        let names = NODE_NAMES.with(|names| *names);
        // The common fields (kind, location, serial, type) and a node's own few: growing
        // from empty reallocated most records two or three times.
        let mut rec = Record::with_capacity(tag, 12);

        rec.int(names.kind, kind).int(SyntaxKey::OriginalKind, kind);
        let Some(c) = self.c.as_deref_mut() else {
            return rec;
        };

        if (span.file.0 as usize) < c.src.sources.len() {
            // Nodes come in runs from one file: remember the last file's module.
            let module = match c.meta.export.last_file_module {
                Some((file, module)) if file == span.file => module,
                _ => match c.src.file_info(span.file) {
                    Some(f) => {
                        c.meta.export.last_file_module = Some((span.file, f.module));
                        f.module
                    }
                    None => c.scope(self.scope).module,
                },
            };
            let file = c.file_record_in(self.r, span.file, module);
            let source = c.src.sources.get(span.file);
            let (l0, c0) = source.line_col(span.start);
            let (l1, c1) = source.line_col(node_end(&source.text, span));

            rec.ptr(names.enclosing_load, file)
                .int(names.l0, l0 as i64)
                .int(names.c0, c0 as i64)
                .int(names.l1, l1 as i64)
                .int(names.c1, c1 as i64);
        }

        rec
    }

    /// Makes `block` the parent of the blocks made since `open_blocks` held `mark` of them.
    fn adopt_blocks(&mut self, mark: usize, block: i64) {
        for inner in self.open_blocks.split_off(mark) {
            if let Some(inner) = self.r.get_mut(inner) {
                inner.ptr("parent", block);
            }
        }

        self.open_blocks.push(block);
    }

    fn add(&mut self, rec: Record) -> i64 {
        let serial = NODE_NAMES.with(|names| names.serial);
        // The blocks that are this node's body (`Code_Block.owning_statement`). Their records
        // were made first, so they learn their owner now. A struct's block says
        // `belongs_to_struct` instead.
        let holds = rec.tag != RecordTag::CodeStruct;
        let bodies = ["block", "then_block", "else_block"].map(|name| match rec.field(name) {
            Some(FieldRef::Ref(body)) if holds => body,
            _ => 0,
        });
        let id = self.r.add_numbered(rec, serial);

        for body in bodies {
            if let Some(block) = self.r.get_mut(body)
                && block.tag == RecordTag::CodeBlock
            {
                block.ptr("owning_statement", id);
            }
        }

        self.sub.push(id);
        id
    }

    fn ty(&mut self, ty: TypeId) -> i64 {
        let Some(c) = self.c.as_deref_mut() else {
            return 0;
        };

        if self.own {
            // Read by this compiler's own compile-time code: its real type descriptor, so
            // `get_type` gives back a `Type` the compiler knows.
            if let Some(&id) = c.meta.export.own_types.get(&ty) {
                return id;
            }

            let addr = c
                .describe_type(ty, Span::NONE)
                .ok()
                .and_then(|g| c.ct.interp.global_addr(&c.out.program, g).ok());

            if let Some(addr) = addr {
                let mut rec = Record::new(RecordTag::TypeInfo);

                rec.int(lang_items::record_fields::ADDRESS, addr as i64);
                let id = self.r.add(rec);

                c.meta.export.own_types.insert(ty, id);

                return id;
            }
        }

        c.type_record(self.r, ty)
    }

    fn notes(&mut self, notes: &[&ast::Note]) -> Vec<i64> {
        notes
            .iter()
            .map(|n| {
                let mut rec = self.node(RecordTag::CodeNote, node::NOTE, n.span);

                rec.str("text", n.text.as_bytes());
                self.add(rec)
            })
            .collect()
    }

    /// Whether checking typed `node` in the frame being exported, not only in expansions or
    /// other frames of it.
    fn checked_here(&self, node: ast::AstId) -> bool {
        self.c
            .as_deref()
            .zip(self.place())
            .is_some_and(|(c, place)| c.meta.typed.checked_here(place, node))
    }

    /// The `Code_Ident` of a name of the scope. `node` is the identity of the name in the source,
    /// `None` for one the export makes up.
    fn ident(&mut self, name: Sym, node: Option<ast::AstId>, span: Span) -> i64 {
        let target = node.and_then(|node| self.typed_target(node));
        let ty = node.and_then(|node| self.typed_type(node)).flatten();
        let mut rec = self.node(RecordTag::CodeIdent, node::IDENT, span);

        rec.str("name", name.as_str().as_bytes());

        // What checking found; a name nothing checked is looked up where it stands.
        let decl = if let Some(target) = target {
            self.target_declaration(name, target)
        } else {
            let found = self.resolve_name(name);

            debug_assert!(
                found.is_none() || !node.is_some_and(|node| self.checked_here(node)),
                "checking typed `{name}` and recorded nothing it refers to"
            );
            found
        };

        self.resolve_to(&mut rec, decl, ty);
        self.add(rec)
    }

    /// A `Code_Ident` that is not a name of the scope: a member (`a.b`, `.B`), a struct
    /// literal's field, a named argument or a loop label. Looking it up in the scope would
    /// miss after the slowest search, or find an unrelated global of the same name.
    fn name_ident(&mut self, name: Sym, span: Span) -> i64 {
        let mut rec = self.node(RecordTag::CodeIdent, node::IDENT, span);

        rec.str("name", name.as_str().as_bytes());
        self.add(rec)
    }
}
