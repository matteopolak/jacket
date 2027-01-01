//! Writing declarations: constants, types, operators, namespaces, macros and procedures.

use super::super::model::{Expect, Id, Part, Place};
use super::{Gen, Param, Proc, Struct, Ty, Var};

impl Gen<'_> {
    pub(super) fn constant(&mut self) {
        let name = self.name("K");
        let ty = self.scalar();
        let value = self.literal(&ty);
        let node = self.declaration(&name, &ty, false, Some(value), true);
        self.tree.field(node, "flags", Expect::Int(0x100001));

        // A float constant stays untyped: it is `float64` until a use gives it a type.
        if ty == Ty::Float {
            self.tree.typed(node, "float64");
            self.tree.typed(value, "float64");
        }
        self.constants.push(Var {
            name,
            ty,
            decl: node,
            assignable: false,
        });
        self.top.push(node);
        self.write(node);
        self.write(";\n");
    }

    pub(super) fn structure(&mut self) {
        let index = self.structs.len();
        let base = (!self.structs.is_empty() && self.bytes.below(3) == 2)
            .then(|| self.bytes.below(self.structs.len()));
        let name = format!("S{index}");
        let mut members = Vec::new();
        let mut decls = Vec::new();
        // What `type_info` should say: the members, their notes, then the struct's.
        let mut info = format!("I {name}");
        let mut member_notes = String::new();
        let mut inner: Vec<Part> = vec!["struct {\n".into()];

        if let Some(base) = base {
            let ty = Ty::Struct(base);
            let node = self.declaration("base", &ty, true, None, false);
            self.tree.field(node, "flags", Expect::Int(0));
            decls.push(node);
            info.push_str(" base:STRUCT");
            inner.extend(["    using ".into(), node.into(), ";\n".into()]);
        }

        for i in 0..1 + self.bytes.below(3) {
            let member = format!("m{index}_{i}");
            let ty = self.scalar();
            let value = self.bytes.flag().then(|| self.literal(&ty));
            let node = self.declaration(&member, &ty, true, value, false);
            self.tree.field(node, "flags", Expect::Int(0));
            let note = self.notes(node);
            let kind = match ty {
                Ty::Int => "INTEGER",
                Ty::Float => "FLOAT",
                Ty::Bool => "BOOL",
                _ => "STRING",
            };
            info.push_str(&format!(" {member}:{kind}"));

            if let Some(note) = note {
                member_notes.push_str(&format!(" {member}{}", self.tree.text(note)));
            }

            members.push((member, ty, node));
            decls.push(node);
            inner.extend(["    ".into(), node.into(), ";".into()]);

            if let Some(note) = note {
                inner.extend([" ".into(), note.into()]);
            }

            inner.push("\n".into());
        }

        inner.push("}".into());

        let block = self.tree.add("Code_Block", inner);
        self.tree.field(block, "block_type", Expect::Int(2));
        let listed = match base {
            // The block also lists what `using` brings in.
            Some(_) => Expect::Skip,
            None => Expect::Nodes(decls.clone()),
        };
        self.tree.field(block, "members", listed);
        self.tree.field(block, "statements", Expect::Nodes(decls));
        self.tree.field(block, "belongs_to_struct", Expect::Skip);

        // The struct and its block are one stretch of source.
        self.tree.nodes[block].place = Place::Body;
        let node = self.tree.add("Code_Struct", vec![block.into()]);
        self.tree.nodes[node].place = Place::Body;
        self.tree.field(node, "block", Expect::Node(block));
        self.tree.field(node, "defined_type", Expect::Skip);

        let note = self.notes(node);
        let decl = self.named(&name, node);

        if note.is_some() {
            self.tree.field(decl, "notes", Expect::Skip);
        }

        info.push_str(&member_notes);

        if let Some(note) = note {
            info.push_str(&format!(" {}", self.tree.text(note)));
        }

        self.infos.push(info);

        if let Some(base) = base {
            members.extend(self.structs[base].members.clone());
        }

        self.structs.push(Struct {
            decl,
            members,
        });
        self.top.push(decl);
        self.write(decl);

        if let Some(note) = note {
            self.write(" ");
            self.write(note);
        }

        self.write("\n");
    }

    /// `name :: value`, at the top level.
    pub(super) fn named(&mut self, name: &str, value: Id) -> Id {
        let decl = self.tree.add(
            "Code_Declaration",
            vec![format!("{name} :: ").into(), value.into()],
        );
        self.tree.nodes[decl].name = name.into();
        self.tree.field(decl, "name", Expect::Str(name.into()));
        self.tree.field(decl, "expression", Expect::Node(value));
        self.tree.field(decl, "flags", Expect::Int(0x100001));
        decl
    }

    pub(super) fn enumeration(&mut self) {
        let name = self.name("E");
        let backing = self.ident("u8", None, None);
        let type_inst = self
            .tree
            .add("Code_Type_Instantiation", vec![backing.into()]);
        self.tree
            .field(type_inst, "type_valued_expression", Expect::Node(backing));
        self.tree.field(type_inst, "result", Expect::Skip);

        let mut inner: Vec<Part> = vec!["{\n".into()];
        let mut decls = Vec::new();
        let mut members = Vec::new();

        for i in 0..1 + self.bytes.below(3) {
            let member = format!("{name}_{i}");
            let value = (self.bytes.below(3) == 2).then(|| {
                let v = 10 * (i as i64 + 1);
                let node = self.tree.add("Code_Literal", vec![v.to_string().into()]);
                self.tree.field(node, "value_type", Expect::Int(1));
                self.tree.field(node, "_s64", Expect::Int(v));
                self.tree.field(node, "value_flags", Expect::Int(1));
                node
            });
            let mut parts: Vec<Part> = vec![member.clone().into()];

            if let Some(value) = value {
                parts.extend([" :: ".into(), value.into()]);
            }

            let node = self.tree.add("Code_Declaration", parts);
            self.tree.nodes[node].name = member.clone();
            self.tree.field(node, "name", Expect::Str(member.clone()));
            self.tree.field(node, "flags", Expect::Int(1));

            if let Some(value) = value {
                self.tree.field(node, "expression", Expect::Node(value));
            }

            inner.extend(["    ".into(), node.into(), ";\n".into()]);
            decls.push(node);
            members.push((member, node));
        }

        inner.push("}".into());

        let block = self.tree.add("Code_Block", inner);
        self.tree.field(block, "block_type", Expect::Int(2));
        self.tree
            .field(block, "members", Expect::Nodes(decls.clone()));
        self.tree.field(block, "statements", Expect::Nodes(decls));

        let node = self.tree.add(
            "Code_Enum",
            vec!["enum ".into(), type_inst.into(), " ".into(), block.into()],
        );
        self.tree.nodes[block].place = Place::Body;
        self.tree.nodes[node].place = Place::Body;
        self.tree.field(node, "block", Expect::Node(block));
        self.tree
            .field(node, "internal_type_inst", Expect::Node(type_inst));
        self.tree.field(node, "external_type", Expect::Skip);

        let note = self.notes(node);
        let decl = self.named(&name, node);

        if note.is_some() {
            self.tree.field(decl, "notes", Expect::Skip);
        }

        self.enums.push((decl, name, members));
        self.top.push(decl);
        self.write(decl);

        if let Some(note) = note {
            self.write(" ");
            self.write(note);
        }

        self.write("\n");
    }

    /// `operator + :: (a: S, b: S) -> S`, for a struct of the current file that has none.
    pub(super) fn operator_overload(&mut self) {
        let Some(index) = (0..self.structs.len()).find(|i| !self.operators.contains(i)) else {
            return;
        };
        let ty = Ty::Struct(index);
        let a = self.declaration("a", &ty, true, None, false);
        let b = self.declaration("b", &ty, true, None, false);
        let ret_inst = self.type_inst(&ty);
        let ret = self.tree.add("Code_Declaration", vec![ret_inst.into()]);
        self.tree.field(ret, "name", Expect::Str(String::new()));
        self.tree.field(ret, "type_inst", Expect::Node(ret_inst));
        self.tree.typed(ret, ty.name());

        let value = self.ident("a", Some(a), Some(ty.name()));
        let statement = self
            .tree
            .add("Code_Return", vec!["return ".into(), value.into()]);
        let argument = self.argument(value, None);
        self.tree.nodes[argument].fields[0].1 = Expect::Node(value);
        self.tree.field(
            statement,
            "arguments_unsorted",
            Expect::Nodes(vec![argument]),
        );
        let body = self.tree.add(
            "Code_Block",
            vec!["{ ".into(), statement.into(), "; }".into()],
        );
        self.tree.field(body, "block_type", Expect::Int(1));
        self.tree
            .field(body, "statements", Expect::Nodes(vec![statement]));

        let header = self.tree.add(
            "Code_Procedure_Header",
            vec![
                "operator + :: (".into(),
                a.into(),
                ", ".into(),
                b.into(),
                ") -> ".into(),
                ret.into(),
                " ".into(),
                body.into(),
            ],
        );
        self.tree.field(header, "name", Expect::Skip);
        self.tree
            .field(header, "arguments", Expect::Nodes(vec![a, b]));
        self.tree.field(header, "returns", Expect::Nodes(vec![ret]));
        self.tree.field(header, "body_or_null", Expect::Skip);

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = "operator+".into();
        self.tree
            .field(decl, "name", Expect::Str("operator+".into()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));

        self.bodies.push((self.bodies.len(), header, body));
        self.operators.push(index);
        self.top_level(decl);
    }

    /// `N :: struct { K :: value; }`, read elsewhere as `N.K`.
    pub(super) fn namespace(&mut self) {
        let name = self.name("N");
        let constant = self.name("C");
        let value = self.literal(&Ty::Int);
        let member = self.declaration(&constant, &Ty::Int, false, Some(value), true);
        self.tree.field(member, "flags", Expect::Int(1));
        let block = self.tree.add(
            "Code_Block",
            vec!["struct { ".into(), member.into(), "; }".into()],
        );
        self.tree.field(block, "block_type", Expect::Int(2));
        self.tree
            .field(block, "members", Expect::Nodes(vec![member]));
        self.tree
            .field(block, "statements", Expect::Nodes(vec![member]));
        self.tree.field(block, "belongs_to_struct", Expect::Skip);

        self.tree.nodes[block].place = Place::Body;
        let node = self.tree.add("Code_Struct", vec![block.into()]);
        self.tree.nodes[node].place = Place::Body;
        self.tree.field(node, "block", Expect::Node(block));
        self.tree.field(node, "defined_type", Expect::Skip);
        let decl = self.named(&name, node);
        self.spaced.push((decl, name, value, constant, member));
        self.top_level(decl);
    }

    /// `m :: (c: Code) #expand { #insert c; }`, or one that hands `c` to an earlier macro.
    pub(super) fn macro_with_code(&mut self) {
        let name = self.name("mac");
        let code = self.ident("Code", None, None);
        let type_inst = self.tree.add("Code_Type_Instantiation", vec![code.into()]);
        self.tree
            .field(type_inst, "type_valued_expression", Expect::Node(code));
        self.tree.field(type_inst, "result", Expect::Skip);
        let param = self
            .tree
            .add("Code_Declaration", vec!["c: ".into(), type_inst.into()]);
        self.tree.nodes[param].name = "c".into();
        self.tree.field(param, "name", Expect::Str("c".into()));
        self.tree.field(param, "type_inst", Expect::Node(type_inst));

        // A macro that is never expanded is not checked, so its names need not say what they
        // refer to.
        let used = self.ident("c", None, None);
        let statement = if !self.macros.is_empty() && self.bytes.flag() {
            let (_, inner) = self.macros[self.bytes.below(self.macros.len())].clone();
            let callee = self.ident(&inner, None, None);
            let argument = self.argument(used, None);
            self.tree.nodes[argument].fields[0].1 = Expect::Node(used);
            let call = self.tree.add(
                "Code_Procedure_Call",
                vec![callee.into(), "(".into(), used.into(), ")".into()],
            );
            self.tree
                .field(call, "procedure_expression", Expect::Node(callee));
            self.tree
                .field(call, "arguments_unsorted", Expect::Nodes(vec![argument]));

            for field in [
                "arguments_sorted",
                "resolved_procedure_expression",
                "macro_expansion_block",
            ] {
                self.tree.field(call, field, Expect::Skip);
            }

            call
        } else {
            let insert = self.tree.add(
                "Code_Directive_Insert",
                vec!["#insert ".into(), used.into()],
            );
            self.tree.field(insert, "expression", Expect::Node(used));
            self.tree.field(insert, "expansion", Expect::Skip);
            insert
        };
        let body = self.block_node(
            vec!["{ ".into(), statement.into(), "; }".into()],
            vec![statement],
            Vec::new(),
        );

        let header = self.tree.add(
            "Code_Procedure_Header",
            vec![
                format!("{name} :: (").into(),
                param.into(),
                ") #expand ".into(),
                body.into(),
            ],
        );
        self.tree.field(header, "name", Expect::Str(name.clone()));
        self.tree
            .field(header, "arguments", Expect::Nodes(vec![param]));
        self.tree.field(header, "body_or_null", Expect::Skip);
        // A macro.
        self.tree
            .field(header, "procedure_flags", Expect::Int(0x4000));

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = name.clone();
        self.tree.field(decl, "name", Expect::Str(name.clone()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));

        self.bodies.push((self.bodies.len(), header, body));
        self.macros.push((decl, name));
        self.top_level(decl);
    }

    /// `name :: (site: int, ...) -> ret { ... }`.
    pub(super) fn procedure(&mut self, poly: bool, overloaded: bool) {
        let uid = self.bodies.len();
        // A pair of overloads shares a name and differs in the first parameter's type.
        let (name, first) = match self.procs.iter().rev().find(|p| p.overloaded) {
            Some(other)
                if overloaded
                    && other.params.len() == 1
                    && self.procs.iter().filter(|p| p.name == other.name).count() == 1 =>
            {
                let first = if other.params[0].ty == Ty::Int {
                    Ty::Str
                } else {
                    Ty::Int
                };
                (other.name.clone(), Some(first))
            }
            _ => (
                self.name(if poly {
                    "g"
                } else {
                    "f"
                }),
                None,
            ),
        };

        let ret = if poly {
            Ty::Poly
        } else if overloaded {
            Ty::Int
        } else {
            self.scalar()
        };

        let site_decl = self.declaration("site", &Ty::Int, true, None, false);
        let mut params = Vec::new();

        if poly {
            let generic = self.ident("T", None, None);
            self.tree.nodes[generic].parts = vec!["$T".into()];
            self.tree.field(generic, "flags", Expect::Int(1));
            let type_inst = self
                .tree
                .add("Code_Type_Instantiation", vec![generic.into()]);
            self.tree
                .field(type_inst, "type_valued_expression", Expect::Node(generic));
            self.tree.field(type_inst, "result", Expect::Skip);
            let decl = self
                .tree
                .add("Code_Declaration", vec!["x: ".into(), type_inst.into()]);
            self.tree.nodes[decl].name = "x".into();
            self.tree.field(decl, "name", Expect::Str("x".into()));
            self.tree.field(decl, "type_inst", Expect::Node(type_inst));
            self.tree.typed(decl, "$T");
            params.push(Param {
                name: "x".into(),
                ty: Ty::Poly,
                decl,
                default: None,
                bake: 0,
            });
        } else {
            let count = if overloaded {
                1
            } else {
                self.bytes.below(3)
            };

            for i in 0..count {
                let param = format!("p{i}");
                let ty = match &first {
                    Some(ty) => ty.clone(),
                    None if overloaded => Ty::Int,
                    None if !self.structs.is_empty() && self.bytes.below(5) == 4 => {
                        Ty::Struct(self.bytes.below(self.structs.len()))
                    }
                    None => self.scalar(),
                };
                let bake = if !overloaded && matches!(ty, Ty::Int | Ty::Bool) {
                    self.bytes.below(6).saturating_sub(3)
                } else {
                    0
                };
                let default =
                    (bake == 0 && !overloaded && !matches!(ty, Ty::Struct(_)) && self.bytes.flag())
                        .then(|| self.literal(&ty));
                // `p := value` takes its type from the value.
                let written = default.is_none() || self.bytes.flag();
                let decl = self.declaration(&param, &ty, written, default, false);

                if bake > 0 {
                    let dollars = "$$".get(..bake).unwrap_or_default();
                    self.tree.nodes[decl].parts[0] = format!("{dollars}{param}").into();
                    // `IS_CONSTANT` for `$`, `AUTO_VALUE_BAKE` for `$$`.
                    let flags = if bake == 1 {
                        Expect::Int(0x1)
                    } else {
                        Expect::Bits(0x4000, 0x4000)
                    };
                    self.tree.field(decl, "flags", flags);
                }

                params.push(Param {
                    name: param,
                    ty,
                    decl,
                    default,
                    bake,
                });
            }
        }

        let mut parts: Vec<Part> = vec![format!("{name} :: (").into(), site_decl.into()];
        let mut arguments = vec![site_decl];

        for param in &params {
            parts.extend([", ".into(), param.decl.into()]);
            arguments.push(param.decl);
        }

        let ret_inst = self.type_inst(&ret);
        let ret_decl = self.tree.add("Code_Declaration", vec![ret_inst.into()]);
        self.tree
            .field(ret_decl, "name", Expect::Str(String::new()));
        self.tree
            .field(ret_decl, "type_inst", Expect::Node(ret_inst));
        self.tree.typed(ret_decl, ret.name());
        parts.extend([") -> ".into(), ret_decl.into(), " ".into()]);

        let mut vars: Vec<Var> = params
            .iter()
            .map(|p| Var {
                name: p.name.clone(),
                ty: p.ty.clone(),
                decl: p.decl,
                assignable: false,
            })
            .collect();
        vars.push(Var {
            name: "site".into(),
            ty: Ty::Int,
            decl: site_decl,
            assignable: false,
        });

        // The trace: which procedure this is, who called it and with what.
        let mut format = format!("print(\"E {uid} %");
        let mut values = String::from("site");

        for param in &params {
            format.push_str(" %");
            values.push_str(&format!(", type_of({})", param.name));
        }

        let trace = self.tree.add(
            "Code_Procedure_Call",
            vec![format!("{format}\\n\", {values})").into()],
        );
        self.tree.nodes[trace].opaque = true;

        self.in_poly = poly;
        let body = self.block(&mut vars, Some(trace), Some(&ret), 1);
        self.in_poly = false;
        parts.push(body.into());

        let header = self.tree.add("Code_Procedure_Header", parts);
        self.tree.field(header, "name", Expect::Str(name.clone()));
        self.tree
            .field(header, "arguments", Expect::Nodes(arguments));
        self.tree
            .field(header, "returns", Expect::Nodes(vec![ret_decl]));
        self.tree.field(header, "body_or_null", Expect::Skip);
        self.tree
            .field(header, "polymorph_source_header", Expect::Skip);

        if !poly && params.iter().any(|p| p.bake == 2) && params.iter().all(|p| p.bake != 1) {
            // Nothing says whether `$$` alone makes a procedure polymorphic.
            self.tree.field(header, "procedure_flags", Expect::Skip);
        } else if poly || params.iter().any(|p| p.bake == 1) {
            // Polymorphic.
            self.tree.field(header, "procedure_flags", Expect::Int(0x4));
        }

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = name.clone();
        self.tree.field(decl, "name", Expect::Str(name.clone()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));

        self.bodies.push((uid, header, body));
        self.procs.push(Proc {
            name,
            decl,
            params,
            ret,
            overloaded,
        });
        self.top_level(decl);
    }

    pub(super) fn main(&mut self) {
        let mut vars = Vec::new();
        let shown = self
            .tree
            .add("Code_Procedure_Call", vec!["show_all()".into()]);
        self.tree.nodes[shown].opaque = true;
        let body = self.block(&mut vars, Some(shown), None, 1);
        let header = self.tree.add(
            "Code_Procedure_Header",
            vec!["main :: () ".into(), body.into()],
        );
        self.tree.field(header, "name", Expect::Str("main".into()));
        self.tree.field(header, "body_or_null", Expect::Skip);

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = "main".into();
        self.tree.field(decl, "name", Expect::Str("main".into()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));
        self.bodies.push((self.bodies.len(), header, body));
        self.top_level(decl);
    }
}
