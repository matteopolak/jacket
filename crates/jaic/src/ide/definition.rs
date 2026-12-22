//! Go to definition, path resolution and struct layout notes.
use super::facts::{IdeFieldSite, IdeReceiver, IdeRef, IdeWhat};
use crate::ast;
use crate::intern::Sym;
use crate::sema::scope::{self, EntityId, EntityKind, Found, Resolved, ScopeId};
use crate::sema::{Compiler, ModuleId};
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;
use crate::types::{StructId, TypeKind};

/// What [`Compiler::ide_module_name_at`] found.
pub(crate) enum IdeModuleName {
    /// A module alias, with the module it names.
    Alias(Span, ModuleId),
    /// A member of a module reached through an alias: the entities it names.
    Member(Span, Vec<EntityId>),
}

impl Compiler {
    /// Struct `s` was laid out: record where its named fields are, and move the fields of its
    /// anonymous `struct { ... }` / `union { ... }` members into it. The fields of a
    /// polymorphic struct's instance are recorded as having no one layout: their source is the
    /// polymorphic definition.
    pub(crate) fn ide_note_layout(&mut self, s: StructId) {
        let info = self.ty.types.struct_info(s);
        let instance = !info.poly_args.is_empty();
        let mut sites = Vec::new();
        let mut absorbed = Vec::new();

        let own = info.span.file;
        let mut elsewhere = Vec::new();

        for (field, f) in info.fields.iter().enumerate() {
            if f.span != Span::NONE && f.span.file != own {
                elsewhere.push(f.span.file);
            }

            if f.name.is_some() {
                let site = IdeFieldSite {
                    owner: s,
                    declaring: s,
                    field,
                    offset: f.offset,
                };

                sites.push((f.span, site));
            } else if f.using
                && let TypeKind::Struct(inner) = *self.ty.types.kind(f.ty)
                && self.ty.types.struct_info(inner).name.as_str() == "anonymous"
            {
                absorbed.push((inner, f.offset));
            }
        }

        let sites: Vec<_> = sites
            .into_iter()
            .filter(|(span, _)| span.end > span.start && self.ide_wants(span.file))
            .collect();
        let names: Vec<Span> = sites
            .iter()
            .filter_map(|(span, site)| {
                let name = self.ty.types.struct_info(site.declaring).fields[site.field].name?;
                Some(self.ide_name_span(*span, name))
            })
            .collect();
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        // A rebase of such a file moves the struct's fields, whichever file the struct is in.
        for file in elsewhere {
            ide.rebase_runs.note_struct_file(s.0, file);
        }

        for name in names {
            ide.member_uses.insert(ide.owner, (name, name));
        }

        for (span, site) in sites {
            let site = (!instance).then_some(site);

            ide.note_field(span, site);
        }

        for (inner, base) in absorbed {
            for entry in ide.fields.values_mut() {
                if let Some(site) = entry
                    && site.owner == inner
                {
                    site.owner = s;
                    site.offset += base;

                    if instance {
                        *entry = None;
                    }
                }
            }
        }
    }

    /// Whether every recorded reference at this position is language-provided, with no
    /// source declaration. This is independent of whether go-to-definition succeeded.
    pub fn ide_builtin_reference(&self, file: FileId, offset: u32) -> bool {
        let Some(ide) = self.ed.facts() else {
            return false;
        };
        let refs = ide.refs_at(file, offset);
        let builtin_type = |mut ty| {
            ty = self.ty.types.repr_struct(ty);

            while let TypeKind::Pointer(inner) = *self.ty.types.kind(ty) {
                ty = self.ty.types.repr_struct(inner);
            }

            !matches!(
                self.ty.types.kind(ty),
                TypeKind::Struct(_) | TypeKind::Enum(_)
            )
        };

        !refs.is_empty()
            && refs.iter().all(|r| match &r.what {
                IdeWhat::Type(ty) => {
                    !matches!(self.ty.types.kind(*ty), TypeKind::Distinct(_))
                        && ide
                            .type_name(r.span)
                            .is_none_or(|id| self.entity(id).span == Span::NONE)
                        && builtin_type(*ty)
                }
                IdeWhat::Member(_) => ide.receiver_type(r.span).is_some_and(builtin_type),
                IdeWhat::Entity(id) => self.entity(*id).span == Span::NONE,
                IdeWhat::Procs(ids) => {
                    !ids.is_empty() && ids.iter().all(|id| self.proc(*id).span == Span::NONE)
                }
                IdeWhat::Module(_) => false,
            })
    }

    /// Declarations the identifier at `offset` names: an entity's declaration, each procedure
    /// of an overload set, a struct or enum. Spans are narrowed to the declared name when it
    /// starts the declaration (`name :: ...`).
    pub fn ide_definition(&mut self, file: FileId, offset: u32) -> Vec<Span> {
        let mut spans = self.ide_definition_in_sources(file, offset);

        for span in &mut spans {
            *span = self.ide_surface_span(*span);
        }

        spans.dedup();
        spans
    }

    /// Like [`Self::ide_definition`], but a name bound to procedures by a constant
    /// (`half :: half_fast;`) goes on to the procedures, for features that work on the
    /// procedure itself (call hierarchy).
    pub fn ide_procedure_definition(&mut self, file: FileId, offset: u32) -> Vec<Span> {
        self.ide_note_callee_at(file, offset);

        let through = self.ed.facts().and_then(|ide| {
            ide.refs_at(file, offset)
                .into_iter()
                .filter(|r| r.alias.is_some() && matches!(r.what, IdeWhat::Procs(_)))
                .min_by_key(|r| r.span.end - r.span.start)
                .cloned()
        });

        let Some(IdeRef {
            span,
            what: IdeWhat::Procs(ps),
            ..
        }) = through
        else {
            return self.ide_definition(file, offset);
        };
        let chosen = self.ide_resolved_overload(span, &ps);
        let named = chosen
            .as_ref()
            .map_or(&ps[..], std::slice::from_ref)
            .iter()
            .map(|&p| (self.proc(p).span, self.proc(p).name.to_string()))
            .collect();
        let mut spans = self.ide_narrow_decls(named);

        for span in &mut spans {
            *span = self.ide_surface_span(*span);
        }

        spans.dedup();
        spans
    }

    /// Where a declaration in generated text is shown: the `#insert` that wrote it, else the
    /// start of the file the text was added for. Spans in real files stay.
    pub(crate) fn ide_surface_span(&self, mut span: Span) -> Span {
        for _ in 0..256 {
            let Some(source) = self.src.sources.try_get(span.file) else {
                break;
            };

            if !source.path.is_virtual() {
                break;
            }

            if let Some(&site) = self.src.insert_sites.get(&span.file) {
                span = site;
            } else if let Some(&origin) = self.src.origins.get(&span.file) {
                span = Span {
                    file: origin,
                    start: 0,
                    end: 0,
                };
            } else {
                break;
            }
        }

        span
    }

    /// Where what is named at `offset` is declared, in generated text when it was declared
    /// there (not moved to the `#insert` that wrote it).
    pub(super) fn ide_definition_in_sources(&mut self, file: FileId, offset: u32) -> Vec<Span> {
        self.ide_note_callee_at(file, offset);

        if let Some((_, ids)) = self.ide_filter_targets(file, offset) {
            return self.ide_narrow_decls(
                ids.iter()
                    .map(|&id| (self.entity(id).span, self.entity(id).name.to_string()))
                    .collect(),
            );
        }

        if let Some(selection) = self.ed.facts().and_then(|ide| {
            (0..3).find_map(|delta| {
                let start = offset.checked_sub(delta)?;
                let end = start.checked_add(3)?;

                ide.for_expansion(Span {
                    file,
                    start,
                    end,
                })
            })
        }) {
            let spans = selection
                .as_ref()
                .into_iter()
                .flatten()
                .map(|&p| (self.proc(p).span, self.proc(p).name.to_string()))
                .collect();
            let mut definitions = self.ide_narrow_decls(spans);

            definitions.sort_unstable_by_key(|s| (s.file.0, s.start, s.end));
            definitions.dedup();

            return definitions;
        }

        // A struct field or enum member: the declaration its use was matched to.
        if let Some(ide) = self.ed.facts()
            && let Some((_, decl)) = ide.member_use_at(file, offset)
            && decl.end > decl.start
        {
            return vec![decl];
        }

        let Some(r) = self.ed.facts().and_then(|ide| {
            let mut here = ide.refs_at(file, offset);

            self.ide_prefer_own_parameters(&mut here);
            here.into_iter().min_by_key(|r| r.innermost_key()).cloned()
        }) else {
            // No fact was recorded here (a body that failed before reaching this name): a
            // module alias still names its module wherever it is used.
            return match self.ide_module_name_at(file, offset) {
                Some(IdeModuleName::Alias(_, module)) => self.ns.modules[module.0 as usize]
                    .files
                    .first()
                    .map(|&entry| Span {
                        file: entry,
                        start: 0,
                        end: 0,
                    })
                    .into_iter()
                    .collect(),
                Some(IdeModuleName::Member(_, ids)) => {
                    // As a recorded use does: a procedure (or an alias of procedures) goes to
                    // the procedures themselves.
                    let mut spans = Vec::new();

                    for id in ids {
                        let procs = match self.resolve_entity(id) {
                            Ok(Resolved::Proc(p)) => vec![p],
                            Ok(Resolved::ProcSet(ps)) => ps,
                            _ => {
                                spans
                                    .push((self.entity(id).span, self.entity(id).name.to_string()));
                                continue;
                            }
                        };

                        spans.extend(
                            procs
                                .into_iter()
                                .map(|p| (self.proc(p).span, self.proc(p).name.to_string())),
                        );
                    }

                    self.ide_narrow_decls(spans)
                }
                None => Vec::new(),
            };
        };

        // A module's name (`B` of `B.print`): the start of its entry file.
        if let IdeWhat::Module(m) = r.what {
            return self.ns.modules[m.0 as usize]
                .files
                .first()
                .map(|&file| Span {
                    file,
                    start: 0,
                    end: 0,
                })
                .into_iter()
                .collect();
        }

        let name = self.src.sources.snippet(r.span).to_string();
        // The instances of a polymorph can each mean another declaration by one name (`$T`):
        // every one is listed, and in the order they are written, as the records come in the
        // order the check made them, which an edit (or an earlier request) changes.
        let mut lists: Vec<Vec<(Span, String)>> = Vec::new();

        for o in self.ide_records_of(file, offset, &r) {
            let list = self.ide_record_declarations(file, offset, &o, &name);

            if !lists.contains(&list) {
                lists.push(list);
            }
        }

        let spans = if lists.len() == 1 {
            lists.swap_remove(0)
        } else {
            let mut spans: Vec<(Span, String)> = lists.into_iter().flatten().collect();

            spans.sort_by_key(|(s, _)| (s.file.0, s.start, s.end));
            spans.dedup();
            spans
        };

        self.ide_narrow_decls(spans)
    }

    /// Where one record of the name `name` says it is declared.
    fn ide_record_declarations(
        &self,
        file: FileId,
        offset: u32,
        r: &IdeRef,
        name: &str,
    ) -> Vec<(Span, String)> {
        let name = name.to_string();

        match &r.what {
            // A name bound to another declaration (`half :: half_fast;`) is declared where it
            // is bound; the line's own use of the target goes on to the target.
            _ if let Some(alias) = r.alias => {
                vec![(self.entity(alias).span, self.entity(alias).name.to_string())]
            }
            // A name checked once per expansion of a macro can mean a different declaration in
            // each (`scope.name`): every one is listed.
            // The facts come in the order the check recorded them, which an edit changes, so the
            // declarations are listed in the order they are written.
            IdeWhat::Entity(_) => {
                let mut spans: Vec<Span> = self
                    .ide_name_entities(file, offset, r)
                    .into_iter()
                    .map(|e| self.entity(e).span)
                    .collect();

                spans.sort_unstable_by_key(|s| (s.file.0, s.start, s.end));
                spans.into_iter().map(|s| (s, name.clone())).collect()
            }
            // Each under its own name: an overload set can include aliases.
            // A call that resolved to one overload goes to that one.
            IdeWhat::Procs(ps) => match self.ide_resolved_overload(r.span, ps) {
                Some(p) => vec![(self.proc(p).span, self.proc(p).name.to_string())],
                None => ps
                    .iter()
                    .map(|&p| (self.proc(p).span, self.proc(p).name.to_string()))
                    .collect(),
            },
            // A sketch's stand-in for `$T` is declared at the parameter of whichever polymorph
            // was sketched; a name that refers to its own parameter goes there.
            IdeWhat::Type(t)
                if self.is_stand_in(*t)
                    && let Some(e) = self.ed.facts().and_then(|i| i.type_name(r.span)) =>
            {
                vec![(self.entity(e).span, name)]
            }
            // A constant that names a type declared elsewhere (`Tree :: Box(Leaf, Branch)`, a
            // polymorphic struct's instance) is where that name is declared.
            IdeWhat::Type(t)
                if let Some(e) = self.ed.facts().and_then(|i| i.type_name(r.span))
                    && matches!(self.entity(e).kind, EntityKind::Decl { .. })
                    && !self.ide_declares_type(e, *t) =>
            {
                vec![(self.entity(e).span, name)]
            }
            IdeWhat::Type(t) => match self.ty.types.kind(*t) {
                TypeKind::Struct(s) => vec![(self.ty.types.struct_info(*s).span, name)],
                TypeKind::Enum(e) => vec![(self.ty.types.enum_info(*e).span, name)],
                _ => match self.ed.facts().and_then(|i| i.type_name(r.span)) {
                    Some(e) => vec![(self.entity(e).span, name)],
                    None => Vec::new(),
                },
            },
            IdeWhat::Member(_) | IdeWhat::Module(_) => Vec::new(),
        }
    }

    /// The module the identifier at `offset` names through an alias in scope (`W :: #import
    /// "Windows"`) or, after one (`W.name`), the member of that module it names: for a use no
    /// checked expression recorded (a body that failed before reaching it).
    pub(crate) fn ide_module_name_at(
        &mut self,
        file: FileId,
        offset: u32,
    ) -> Option<IdeModuleName> {
        let text = self.src.sources.try_get(file)?.text.clone();
        let bytes = text.as_bytes();
        let word = |b: u8| b == b'_' || b.is_ascii_alphanumeric();
        let word_at = |at: usize| -> Option<(usize, usize)> {
            if !bytes.get(at).is_some_and(|&b| word(b)) {
                return None;
            }

            let start = (0..=at).rev().take_while(|&i| word(bytes[i])).last()?;
            let end = (at..bytes.len()).take_while(|&i| word(bytes[i])).last()? + 1;

            Some((start, end))
        };
        let (start, end) = word_at(offset as usize)?;
        let span = Span {
            file,
            start: start as u32,
            end: end as u32,
        };
        let scope = self.ide_scope_at(file, offset)?;
        let alias = |this: &mut Self, name: &str| -> Option<ModuleId> {
            let ids = this.lookup(scope, Sym::intern(name)).ok()?;
            let [id] = ids.as_slice() else {
                return None;
            };

            match this.resolve_entity(*id).ok()? {
                scope::Resolved::Module(module) => Some(module),
                _ => None,
            }
        };
        let before = bytes[..start]
            .iter()
            .rposition(|b| !b.is_ascii_whitespace());
        let Some(dot) = before.filter(|&i| bytes[i] == b'.') else {
            let module = alias(self, &text[start..end])?;
            return Some(IdeModuleName::Alias(span, module));
        };
        let (qualifier_start, qualifier_end) = word_at(dot.checked_sub(1)?)?;
        // `a.W` and `x.y.name` are fields, not module members.
        let previous = bytes[..qualifier_start]
            .iter()
            .rposition(|b| !b.is_ascii_whitespace());

        if previous.is_some_and(|i| bytes[i] == b'.') {
            return None;
        }

        let module = alias(self, &text[qualifier_start..qualifier_end])?;

        match self.module_member_lookup(module, Sym::intern(&text[start..end])) {
            Ok(Found::Entities(ids)) if !ids.is_empty() => {
                Some(IdeModuleName::Member(span, ids.into_vec()))
            }
            _ => None,
        }
    }

    /// The name inside each declaration span (see `ide_definition`); spans in no file drop out.
    pub fn ide_narrow_decls(&self, spans: Vec<(Span, String)>) -> Vec<Span> {
        spans
            .into_iter()
            // Builtins such as `OS` are declared nowhere: `Span::NONE` has no file. The slicing
            // below needs a range of whole characters in it.
            .filter(|(s, _)| {
                self.src
                    .sources
                    .try_get(s.file)
                    .is_some_and(|f| f.text.get(s.start as usize..s.end as usize).is_some())
            })
            .map(|(s, name)| {
                let text = self.src.sources.snippet(s);

                if let Some(at) = text.find(name.as_str())
                    && text[..at].trim().is_empty()
                {
                    return Span {
                        file: s.file,
                        start: s.start + at as u32,
                        end: s.start + (at + name.len()) as u32,
                    };
                }

                // A loop's span covers `for name: ...`: its `name :` inside.
                let word = |c: char| c == '_' || c.is_alphanumeric();

                if text.starts_with("for")
                    && let Some((at, _)) = text.match_indices(name.as_str()).find(|&(at, _)| {
                        text[at + name.len()..].trim_start().starts_with(':')
                            && !text[..at].ends_with(word)
                            && !text[at + name.len()..].starts_with(word)
                    })
                {
                    return Span {
                        file: s.file,
                        start: s.start + at as u32,
                        end: s.start + (at + name.len()) as u32,
                    };
                }

                // A procedure's span starts at its literal: find `name :` earlier on the line.
                let source = self.src.sources.get(s.file);
                let file = &source.text;
                let line = source.lines().line_start(s.start as usize);
                let found = file[line..s.start as usize]
                    .rmatch_indices(name.as_str())
                    .find(|&(at, _)| {
                        let rest = &file[line + at + name.len()..];

                        rest.trim_start().starts_with(':')
                            && !file[..line + at]
                                .ends_with(|c: char| c == '_' || c.is_alphanumeric())
                    });

                match found {
                    Some((at, _)) => Span {
                        file: s.file,
                        start: (line + at) as u32,
                        end: (line + at + name.len()) as u32,
                    },
                    None => Span {
                        end: s.start,
                        ..s
                    },
                }
            })
            .collect()
    }

    /// The entry file of the module `file` belongs to (`module.jai`, or the program's first file),
    /// or `None` for a file that was loaded without one. Doc comment links that name a
    /// declaration of another target's `#if` branch read the module from it again.
    pub fn ide_module_entry_of_file(&self, file: FileId) -> Option<std::path::PathBuf> {
        let info = self.src.files.iter().find(|f| f.id == file)?;

        self.ide_module_entry(info.module)
    }

    /// The entry file of `module`: the file it was imported from, or for the program (which is
    /// made without a path) the first file it read. `None` for a module with neither.
    pub fn ide_module_entry(&self, module: ModuleId) -> Option<std::path::PathBuf> {
        let module = self.ns.modules.get(module.0 as usize)?;

        if let Some(path) = &module.path {
            return Some(path.clone());
        }

        let first = *module.files.first()?;

        match &self.src.files.iter().find(|f| f.id == first)?.path {
            crate::source::SourcePath::File(path) => Some(path.clone()),
            crate::source::SourcePath::Virtual(_) => None,
        }
    }

    /// The declarations `names` (`print`, `Basic.print`, `Type.field`, `Enum.MEMBER`) name
    /// from `scope`, as the name spans `ide_definition` gives. Doc comment links use it.
    pub fn ide_resolve_path(&mut self, scope: ScopeId, names: &[Sym]) -> Vec<Span> {
        let Some((last, first)) = names.split_last() else {
            return Vec::new();
        };
        let found = if first.is_empty() {
            self.lookup_full(scope, *last).ok()
        } else {
            match self.ide_receiver(scope, first) {
                Some(IdeReceiver::Module(m)) => self.module_member_lookup(m, *last).ok(),
                Some(IdeReceiver::Scope(s, _)) => self.lookup_full(s, *last).ok(),
                Some(IdeReceiver::Type(t) | IdeReceiver::Value(t)) => {
                    let member = self.ide_member_decl(t, *last);

                    if member.is_some() {
                        return member.into_iter().collect();
                    }

                    return self.ide_struct_scope_decls(t, *last);
                }
                None => return self.ide_poly_struct_member(scope, first, *last),
            }
        };
        let Some(Found::Entities(ids)) = found else {
            return Vec::new();
        };
        let spans = ids
            .into_iter()
            .map(|id| (self.entity(id).span, last.to_string()))
            .collect();

        self.ide_narrow_decls(spans)
    }

    /// The procedures the plain name `name` has in `scope` by ordinary lookup (a constant bound
    /// to a procedure, `half :: half_fast;`, is declared where it is bound), as the name spans
    /// `ide_definition` gives; empty when the name is anything else or nothing. A check on go-to-definition for calls that does not
    /// use the references the compile recorded.
    pub fn ide_scope_procs(&mut self, scope: ScopeId, name: Sym) -> Vec<Span> {
        let Ok(Found::Entities(ids)) = self.lookup_full(scope, name) else {
            return Vec::new();
        };
        let mut spans = Vec::new();

        for id in ids {
            let procs = match self.resolve_entity(id) {
                Ok(Resolved::Proc(p)) => vec![p],
                Ok(Resolved::ProcSet(ps)) => ps,
                _ => return Vec::new(),
            };

            if self.ide_is_alias(id) {
                spans.push((self.entity(id).span, self.entity(id).name.to_string()));
                continue;
            }

            spans.extend(
                procs
                    .into_iter()
                    .map(|p| (self.proc(p).span, self.proc(p).name.to_string())),
            );
        }

        self.ide_narrow_decls(spans)
    }

    /// `[Ring.items]` where `Ring` is a polymorphic struct: a parameter or a declaration of its
    /// body, found in its source, so it resolves whether or not the program instantiates it.
    fn ide_poly_struct_member(&mut self, scope: ScopeId, path: &[Sym], name: Sym) -> Vec<Span> {
        let [only] = path else {
            return Vec::new();
        };
        let Ok(Found::Entities(ids)) = self.lookup_full(scope, *only) else {
            return Vec::new();
        };
        let Some(&id) = ids.first() else {
            return Vec::new();
        };
        let Ok(Resolved::PolyStruct(p)) = self.resolve_entity(id) else {
            return Vec::new();
        };
        let lit = self.ty.poly_structs[p.0 as usize].lit.clone();
        let params = lit.params.iter().filter_map(|p| p.name.as_ref());
        let fields = lit.body.iter().flat_map(|stmt| match &stmt.kind {
            ast::StmtKind::Decl(decl) => decl.names.as_slice(),
            _ => &[],
        });

        params
            .chain(fields)
            .filter(|ident| ident.name == name)
            .map(|ident| ident.span)
            .take(1)
            .collect()
    }

    /// What `name` is inside the struct `t`: constants, procedures and types declared in its
    /// body (`Type :: struct { CONST :: 3; }` is `Type.CONST`).
    fn ide_struct_scope_decls(&self, t: TypeId, name: Sym) -> Vec<Span> {
        let t = self.ide_deref(t);
        let spans = self
            .struct_scope_entities(t, name)
            .into_iter()
            .map(|id| (self.entity(id).span, name.to_string()))
            .collect();

        self.ide_narrow_decls(spans)
    }

    /// The constants of `t`'s struct scopes named `name`: those declared in its body and the
    /// parameters of a polymorphic struct (bound to the values of the instance).
    pub(super) fn struct_constant_entities(&self, t: TypeId, name: Sym) -> Vec<EntityId> {
        let mut out = self.struct_scope_entities(t, name);

        for s in self.struct_scopes_of(t) {
            if let Some(ids) = self.scope_names(s, name) {
                for &id in ids {
                    if matches!(&self.entity(id).kind, EntityKind::Const { .. })
                        && !out.contains(&id)
                    {
                        out.push(id);
                    }
                }
            }
        }

        out
    }

    /// The entities named `name` in the scopes of the struct `t` (a polymorphic struct has one
    /// per instance; they all declare the same names).
    pub(super) fn struct_scope_entities(&self, t: TypeId, name: Sym) -> Vec<EntityId> {
        let mut out: Vec<EntityId> = Vec::new();

        for s in self.struct_scopes_of(t) {
            if let Some(ids) = self.scope_names(s, name) {
                out.extend(ids.iter().copied().filter(|&id| {
                    matches!(
                        &self.entity(id).kind,
                        EntityKind::Decl { decl, .. } if decl.kind == ast::DeclKind::Const
                    )
                }));
            }
        }

        out
    }
}
