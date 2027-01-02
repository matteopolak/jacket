//! Writing switches, `push_context`, arrays, variadic procedures and procedures with several
//! return values.

use super::super::model::{Expect, Id, Part, Place};
use super::{Gen, Ty, Var};

impl Gen<'_> {
    /// A `Code_Block` of `parts` holding `statements`, of which `members` declare names.
    pub(super) fn block_node(
        &mut self,
        parts: Vec<Part>,
        statements: Vec<Id>,
        members: Vec<Id>,
    ) -> Id {
        let node = self.tree.add("Code_Block", parts);
        self.tree.field(node, "block_type", Expect::Int(1));
        self.tree
            .field(node, "statements", Expect::Nodes(statements));
        self.tree.field(node, "members", Expect::Nodes(members));
        node
    }

    /// An integer literal written as `value`.
    pub(super) fn number(&mut self, value: usize) -> Id {
        let node = self
            .tree
            .add("Code_Literal", vec![value.to_string().into()]);
        self.tree.field(node, "value_type", Expect::Int(1));
        self.tree.field(node, "_s64", Expect::Int(value as i64));
        self.tree.field(node, "value_flags", Expect::Int(1));
        self.tree.typed(node, "s64")
    }

    /// `if x == { case 0; ... case 1; #through; case; ... }` over an integer.
    pub(super) fn switch(&mut self, vars: &mut Vec<Var>, indent: usize) -> Option<Id> {
        let found: Vec<Var> = vars.iter().filter(|v| v.ty == Ty::Int).cloned().collect();

        if found.is_empty() {
            return None;
        }

        let var = found[self.bytes.below(found.len())].clone();
        let condition = self.ident(&var.name, Some(var.decl), Some("s64".into()));
        let pad = "    ".repeat(indent);
        let cases = 1 + self.bytes.below(3);
        let default = self.bytes.flag();
        let mut parts: Vec<Part> = vec!["{\n".into()];
        let mut listed = Vec::new();

        for i in 0..cases + usize::from(default) {
            let value = (i < cases).then(|| self.number(i));
            let mut inner: Vec<Part> = vec!["case".into()];

            if let Some(value) = value {
                inner.extend([" ".into(), value.into()]);
            }

            inner.push(";\n".into());

            let mark = vars.len();
            let mut body: Vec<Part> = Vec::new();
            let mut statements = Vec::new();
            let mut members = Vec::new();
            let count = self.bytes.below(3);
            self.statements(
                vars,
                indent + 1,
                count,
                &mut body,
                &mut statements,
                &mut members,
            );
            vars.truncate(mark);

            let through = i + 1 < cases + usize::from(default) && self.bytes.below(3) == 2;

            if through {
                body.extend([pad.clone().into(), "#through;\n".into()]);
            }

            let block = self.block_node(body, statements, members);
            self.tree.nodes[block].place = Place::Open;
            inner.push(block.into());

            let case = self.tree.add("Code_Case", inner);
            self.tree.nodes[case].place = Place::Open;
            self.tree.field(case, "then_block", Expect::Node(block));
            self.tree
                .field(case, "marked_as_fallthrough", Expect::Int(through.into()));

            if let Some(value) = value {
                self.tree.field(case, "condition", Expect::Node(value));
            }

            parts.extend([pad.clone().into(), case.into()]);
            listed.push(case);
        }

        parts.push(format!("{}}}", "    ".repeat(indent - 1)).into());

        let block = self.block_node(parts, listed, Vec::new());
        self.tree.nodes[block].place = Place::Open;
        let node = self.tree.add(
            "Code_If",
            vec!["if ".into(), condition.into(), " == ".into(), block.into()],
        );
        self.tree.field(node, "condition", Expect::Node(condition));
        self.tree.field(node, "then_block", Expect::Node(block));
        // `IS_SWITCH_STATEMENT`.
        self.tree.field(node, "if_flags", Expect::Int(0x1));
        Some(node)
    }

    /// `c := context;`, and after it `push_context c { ... }`.
    pub(super) fn push_context(
        &mut self,
        vars: &mut Vec<Var>,
        after: &mut Vec<(Id, &'static str)>,
        indent: usize,
    ) -> Id {
        let name = self.name("c");
        let context = self.tree.add("Code_Context", vec!["context".into()]);
        let decl = self.tree.add(
            "Code_Declaration",
            vec![format!("{name} := ").into(), context.into()],
        );
        self.tree.nodes[decl].name = name.clone();
        self.tree.field(decl, "name", Expect::Str(name.clone()));
        self.tree.field(decl, "expression", Expect::Node(context));

        let pushed = self.ident(&name, Some(decl), None);
        let block = self.block(vars, None, None, indent + 1);
        let node = self.tree.add(
            "Code_Push_Context",
            vec![
                "push_context ".into(),
                pushed.into(),
                " ".into(),
                block.into(),
            ],
        );
        self.tree.field(node, "to_push", Expect::Node(pushed));
        self.tree.field(node, "block", Expect::Node(block));
        after.push((node, "\n"));
        decl
    }

    /// `[3] int`.
    pub(super) fn array_type(&mut self, length: usize) -> Id {
        let dimension = self.number(length);
        let element = self.type_inst(&Ty::Int);
        let node = self.tree.add(
            "Code_Type_Instantiation",
            vec!["[".into(), dimension.into(), "] ".into(), element.into()],
        );
        self.tree
            .field(node, "array_dimension", Expect::Node(dimension));
        self.tree
            .field(node, "array_element_type", Expect::Node(element));
        self.tree.field(node, "result", Expect::Skip);
        node
    }

    /// `int.[a, b]`.
    fn array_literal(&mut self, length: usize) -> Id {
        let element = self.type_inst(&Ty::Int);
        let mut parts: Vec<Part> = vec![element.into(), ".[".into()];
        let mut members = Vec::new();

        for i in 0..length {
            if i > 0 {
                parts.push(", ".into());
            }

            let value = self.small(50);
            members.push(value);
            parts.push(value.into());
        }

        parts.push("]".into());

        let info = self.tree.add("Code_Array_Literal_Info", Vec::new());
        self.tree.field(info, "element_type", Expect::Node(element));
        self.tree
            .field(info, "array_members", Expect::Nodes(members));

        let node = self.tree.add("Code_Literal", parts);
        self.tree.field(node, "value_type", Expect::Int(6));
        self.tree
            .field(node, "array_literal_info", Expect::Node(info));
        self.tree.typed(node, Ty::Array(length).name())
    }

    /// `a: [3] int;` or `a := int.[1, 2, 3];`.
    pub(super) fn array_declaration(&mut self, vars: &mut Vec<Var>) -> Id {
        let length = 1 + self.bytes.below(3);
        let ty = Ty::Array(length);
        let name = self.name("a");
        let value = self.bytes.flag().then(|| self.array_literal(length));
        let node = self.declaration(&name, &ty, value.is_none(), value, false);
        vars.push(Var {
            name,
            ty,
            decl: node,
            assignable: true,
        });
        node
    }

    /// `a[i]` of an array in scope.
    pub(super) fn subscript(&mut self, vars: &[Var]) -> Option<Id> {
        let found: Vec<Var> = vars
            .iter()
            .filter(|v| matches!(v.ty, Ty::Array(_)))
            .cloned()
            .collect();

        if found.is_empty() {
            return None;
        }

        let var = found[self.bytes.below(found.len())].clone();
        let Ty::Array(length) = var.ty else {
            return None;
        };
        let array = self.ident(&var.name, Some(var.decl), Some(var.ty.name()));
        let index = self.small(length);
        let node = self.tree.add(
            "Code_Binary_Operator",
            vec![array.into(), "[".into(), index.into(), "]".into()],
        );
        self.tree.field(node, "operator_type", Expect::Int(500));
        self.tree.field(node, "left", Expect::Node(array));
        self.tree.field(node, "right", Expect::Node(index));
        Some(self.tree.typed(node, "s64"))
    }

    /// `a[i] = value`.
    pub(super) fn element_assignment(&mut self, vars: &[Var]) -> Option<Id> {
        let element = self.subscript(vars)?;
        let value = self.expr(&Ty::Int, vars).node;
        Some(self.binary_node(element, " = ", 61, value, None))
    }

    /// A procedure's header and declaration around a body already written.
    fn declare_procedure(
        &mut self,
        name: &str,
        head: Vec<Part>,
        arguments: Vec<Id>,
        returns: Vec<Id>,
        body: Id,
    ) -> Id {
        let mut parts: Vec<Part> = vec![format!("{name} :: (").into()];
        parts.extend(head);
        parts.push(body.into());

        let header = self.tree.add("Code_Procedure_Header", parts);
        self.tree.field(header, "name", Expect::Str(name.into()));
        self.tree
            .field(header, "arguments", Expect::Nodes(arguments));
        self.tree.field(header, "returns", Expect::Nodes(returns));
        self.tree.field(header, "body_or_null", Expect::Skip);

        let decl = self.tree.add("Code_Declaration", vec![header.into()]);
        self.tree.nodes[decl].name = name.into();
        self.tree.field(decl, "name", Expect::Str(name.into()));
        self.tree.field(decl, "expression", Expect::Node(header));
        self.tree.field(decl, "flags", Expect::Int(0x100001));
        self.bodies.push((self.bodies.len(), header, body));
        decl
    }

    fn return_value(&mut self, ty: &Ty) -> Id {
        let type_inst = self.type_inst(ty);
        let node = self.tree.add("Code_Declaration", vec![type_inst.into()]);
        self.tree.field(node, "name", Expect::Str(String::new()));
        self.tree.field(node, "type_inst", Expect::Node(type_inst));
        self.tree.typed(node, ty.name())
    }

    /// `return a, b;`.
    fn returning(&mut self, values: &[Id]) -> Id {
        let mut parts: Vec<Part> = vec!["return ".into()];
        let mut arguments = Vec::new();

        for (i, &value) in values.iter().enumerate() {
            if i > 0 {
                parts.push(", ".into());
            }

            parts.push(value.into());
            let argument = self.argument(value, None);
            self.tree.nodes[argument].fields[0].1 = Expect::Node(value);
            arguments.push(argument);
        }

        let node = self.tree.add("Code_Return", parts);
        self.tree
            .field(node, "arguments_unsorted", Expect::Nodes(arguments));
        // The values are written in the order of the results.
        self.tree
            .field(node, "arguments_sorted", Expect::Nodes(values.to_vec()));
        node
    }

    /// The trace a procedure prints first.
    fn entry_trace(&mut self, uid: usize, values: &[&str]) -> Id {
        let holes = " %".repeat(values.len());
        let mut listed = String::from("site");

        for value in values {
            listed.push_str(&format!(", type_of({value})"));
        }

        let node = self.tree.add(
            "Code_Procedure_Call",
            vec![format!("print(\"E {uid} %{holes}\\n\", {listed})").into()],
        );
        self.tree.nodes[node].opaque = true;
        node
    }

    /// `va :: (site: int, args: ..int) -> int { ... return args.count; }`.
    pub(super) fn variadic(&mut self) {
        let name = self.name("va");
        let uid = self.bodies.len();
        let site = self.declaration("site", &Ty::Int, true, None, false);

        let type_inst = self
            .tree
            .add("Code_Type_Instantiation", vec!["..int".into()]);
        // `VARARGS`. Which field holds the element type is not stated.
        self.tree.field(type_inst, "inst_flags", Expect::Int(0x1));

        for field in ["array_element_type", "type_valued_expression", "result"] {
            self.tree.field(type_inst, field, Expect::Skip);
        }

        let args = self
            .tree
            .add("Code_Declaration", vec!["args: ".into(), type_inst.into()]);
        self.tree.nodes[args].name = "args".into();
        self.tree.field(args, "name", Expect::Str("args".into()));
        self.tree.field(args, "type_inst", Expect::Node(type_inst));
        self.tree.typed(args, "[] s64");

        let result = self.return_value(&Ty::Int);
        let trace = self.entry_trace(uid, &["args"]);
        let of = self.ident("args", Some(args), Some("[] s64".into()));
        let count = self.ident("count", None, Some("s64".into()));
        // `IS_RHS_OF_DOT_DEREFERENCE`.
        self.tree.field(count, "flags", Expect::Int(0x2));
        let value = self.binary_node(of, ".", 46, count, Some(&Ty::Int));
        let back = self.returning(&[value]);
        let body = self.block_node(
            vec![
                "{\n    ".into(),
                trace.into(),
                ";\n    ".into(),
                back.into(),
                ";\n}".into(),
            ],
            vec![trace, back],
            Vec::new(),
        );
        let decl = self.declare_procedure(
            &name,
            vec![
                site.into(),
                ", ".into(),
                args.into(),
                ") -> ".into(),
                result.into(),
                " ".into(),
            ],
            vec![site, args],
            vec![result],
            body,
        );
        self.variadics.push((decl, name));
        self.top_level(decl);
    }

    /// `v := va(site, 1, x);` or `v := va(site, ..a);`.
    pub(super) fn variadic_call(&mut self, vars: &mut Vec<Var>) -> Option<Id> {
        if self.variadics.is_empty() {
            return None;
        }

        let (decl, name) = self.variadics[self.bytes.below(self.variadics.len())].clone();
        let arrays: Vec<Var> = vars
            .iter()
            .filter(|v| matches!(v.ty, Ty::Array(_)))
            .cloned()
            .collect();
        let spread = !arrays.is_empty() && self.bytes.flag();

        self.sites += 1;
        let site = self.number(self.sites);
        let callee = self.ident(&name, Some(decl), None);
        let mut parts: Vec<Part> = vec![callee.into(), "(".into(), site.into()];
        let mut unsorted = vec![self.argument(site, None)];

        let rest = if spread {
            let var = arrays[self.bytes.below(arrays.len())].clone();
            // The node keeps the array's own type; what is passed for the parameter is a slice.
            let array = self.ident(&var.name, Some(var.decl), Some(var.ty.name()));
            // `EXPRESSION_IS_SPREAD`.
            self.tree.nodes[array].flags |= 0x1;
            parts.extend([", ..".into(), array.into()]);
            unsorted.push(self.argument(array, None));
            array
        } else {
            let mut values = Vec::new();

            for _ in 0..1 + self.bytes.below(3) {
                let value = self.expr(&Ty::Int, vars);
                let written = self.operand(&value);
                parts.push(", ".into());
                parts.extend(written);
                unsorted.push(self.argument(value.node, None));
                values.push(value.node);
            }

            let made = self.tree.add("Code_Make_Varargs", Vec::new());
            self.tree.field(made, "expressions", Expect::Nodes(values));
            self.tree.field(made, "element_type", Expect::Skip);
            made
        };

        parts.push(")".into());

        let call = self.tree.add("Code_Procedure_Call", parts);
        self.tree
            .field(call, "procedure_expression", Expect::Node(callee));
        self.tree
            .field(call, "arguments_unsorted", Expect::Nodes(unsorted));
        self.tree
            .field(call, "arguments_sorted", Expect::Nodes(vec![site, rest]));
        if spread {
            self.tree
                .field(call, "arguments_sorted", Expect::TypeAt(1, "[] s64"));
        }

        self.tree.field(
            call,
            "resolved_procedure_expression",
            Expect::Tag("Code_Procedure_Header"),
        );
        self.tree.typed(call, "s64");

        let local = self.name("v");
        let node = self.declaration(&local, &Ty::Int, false, Some(call), false);
        vars.push(Var {
            name: local,
            ty: Ty::Int,
            decl: node,
            assignable: true,
        });
        Some(node)
    }

    /// `mr :: (site: int) -> int, bool { ... return site, true; }`.
    pub(super) fn several_returns(&mut self) {
        let name = self.name("mr");
        let uid = self.bodies.len();
        let site = self.declaration("site", &Ty::Int, true, None, false);
        let first = self.return_value(&Ty::Int);
        let second = self.return_value(&Ty::Bool);
        let trace = self.entry_trace(uid, &[]);
        let value = self.ident("site", Some(site), Some("s64".into()));
        let flag = self.literal(&Ty::Bool);
        let back = self.returning(&[value, flag]);
        let body = self.block_node(
            vec![
                "{\n    ".into(),
                trace.into(),
                ";\n    ".into(),
                back.into(),
                ";\n}".into(),
            ],
            vec![trace, back],
            Vec::new(),
        );
        let decl = self.declare_procedure(
            &name,
            vec![
                site.into(),
                ") -> ".into(),
                first.into(),
                ", ".into(),
                second.into(),
                " ".into(),
            ],
            vec![site],
            vec![first, second],
            body,
        );
        self.multiples.push((decl, name));
        self.top_level(decl);
    }

    /// `a, b := mr(site);`, each name's type traced.
    pub(super) fn compound_declaration(
        &mut self,
        vars: &mut Vec<Var>,
        after: &mut Vec<(Id, &'static str)>,
    ) -> Option<Id> {
        if self.multiples.is_empty() {
            return None;
        }

        let (decl, name) = self.multiples[self.bytes.below(self.multiples.len())].clone();
        self.sites += 1;
        let site = self.number(self.sites);
        let callee = self.ident(&name, Some(decl), None);
        let argument = self.argument(site, None);
        let call = self.tree.add(
            "Code_Procedure_Call",
            vec![callee.into(), "(".into(), site.into(), ")".into()],
        );
        self.tree
            .field(call, "procedure_expression", Expect::Node(callee));
        self.tree
            .field(call, "arguments_unsorted", Expect::Nodes(vec![argument]));
        self.tree
            .field(call, "arguments_sorted", Expect::Nodes(vec![site]));
        self.tree.field(
            call,
            "resolved_procedure_expression",
            Expect::Tag("Code_Procedure_Header"),
        );

        let mut declared = Vec::new();
        let mut items = Vec::new();

        for ty in [Ty::Int, Ty::Bool] {
            let local = self.name("r");
            let node = self
                .tree
                .add("Code_Declaration", vec![local.clone().into()]);
            self.tree.nodes[node].name = local.clone();
            self.tree.field(node, "name", Expect::Str(local.clone()));
            self.tree.typed(node, ty.name());

            let item = self.tree.add("Code_Comma_Separated_Argument", Vec::new());
            self.tree.field(item, "node", Expect::Node(node));
            // `DECLARE`.
            self.tree.field(item, "modifier", Expect::Int(1));
            items.push(item);
            declared.push(node);

            let trace = self.trace(&local, node);
            after.push((trace, ";\n"));
            vars.push(Var {
                name: local,
                ty,
                decl: node,
                assignable: true,
            });
        }

        let list = self.tree.add(
            "Code_Comma_Separated_Arguments",
            vec![declared[0].into(), ", ".into(), declared[1].into()],
        );
        self.tree.nodes[list].place = Place::Open;
        self.tree.field(list, "arguments", Expect::Nodes(items));

        let properties = self.tree.add("Code_Declaration", Vec::new());
        self.tree
            .field(properties, "name", Expect::Str(String::new()));
        self.tree
            .field(properties, "expression", Expect::Node(call));

        let node = self.tree.add(
            "Code_Compound_Declaration",
            vec![list.into(), " := ".into(), call.into()],
        );
        self.tree
            .field(node, "comma_separated_assignment", Expect::Node(list));
        self.tree
            .field(node, "declaration_properties", Expect::Node(properties));
        self.declared.extend(declared);
        Some(node)
    }
}
