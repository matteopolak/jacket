//! Writing blocks and the statements in them.

use super::super::model::{Expect, Id, Part};
use super::{Gen, Ty, Var};

impl Gen<'_> {
    /// Whether `node` reads a variable or calls something.
    pub(super) fn runs(&self, node: Id) -> bool {
        let found = &self.tree.nodes[node];
        found.tag == "Code_Procedure_Call"
            || found.tag == "Code_Ident" && !self.tree.text(node).starts_with('K')
            || found
                .parts
                .iter()
                .any(|part| matches!(part, Part::Node(child) if self.runs(*child)))
    }

    pub(super) fn block_if(&mut self, dead: bool, vars: &mut Vec<Var>, indent: usize) -> Id {
        self.tree.dead += usize::from(dead);
        let block = self.block(vars, None, None, indent);
        self.tree.dead -= usize::from(dead);
        block
    }

    /// An assignment as a branch of `#if`: its block is the statement alone.
    fn bare_branch(&mut self, dead: bool, vars: &[Var]) -> Option<Id> {
        self.tree.dead += usize::from(dead);
        let statement = self.assignment(vars);
        self.tree.dead -= usize::from(dead);
        let statement = statement?;
        Some(self.block_node(vec![statement.into()], vec![statement], Vec::new()))
    }

    /// A braced block. `first` is written before the generated statements, and `ret` asks for a
    /// final `return`.
    pub(super) fn block(
        &mut self,
        vars: &mut Vec<Var>,
        first: Option<Id>,
        ret: Option<&Ty>,
        indent: usize,
    ) -> Id {
        let mark = vars.len();
        let pad = "    ".repeat(indent);
        let mut parts: Vec<Part> = vec!["{\n".into()];
        let mut statements = Vec::new();
        let mut members = Vec::new();

        if let Some(first) = first {
            parts.extend([pad.clone().into(), first.into(), ";\n".into()]);
            statements.push(first);
        }

        let count = self.bytes.below(5);
        self.statements(
            vars,
            indent,
            count,
            &mut parts,
            &mut statements,
            &mut members,
        );

        if let Some(ty) = ret {
            let value = self.expr(ty, vars);
            let written = self.operand(&value);
            let mut inner: Vec<Part> = vec!["return ".into()];
            inner.extend(written);
            let node = self.tree.add("Code_Return", inner);
            // Nothing else lists a return's value, so its argument is where it is compared.
            let argument = self.argument(value.node, None);
            self.tree.nodes[argument].fields[0].1 = Expect::Node(value.node);
            self.tree
                .field(node, "arguments_unsorted", Expect::Nodes(vec![argument]));
            self.tree
                .field(node, "arguments_sorted", Expect::Nodes(vec![value.node]));
            parts.extend([pad.into(), node.into(), ";\n".into()]);
            statements.push(node);
        }

        parts.push(format!("{}}}", "    ".repeat(indent - 1)).into());
        vars.truncate(mark);

        self.block_node(parts, statements, members)
    }

    /// `count` statements, each on its own line.
    pub(super) fn statements(
        &mut self,
        vars: &mut Vec<Var>,
        indent: usize,
        count: usize,
        parts: &mut Vec<Part>,
        statements: &mut Vec<Id>,
        members: &mut Vec<Id>,
    ) {
        let pad = "    ".repeat(indent);

        for _ in 0..count {
            let mut after = Vec::new();
            let (node, end) = self.statement(vars, &mut after, indent);

            if self.tree.nodes[node].tag == "Code_Declaration" {
                members.push(node);
            }

            members.append(&mut self.declared);

            for (node, end) in std::iter::once((node, end)).chain(after) {
                parts.extend([pad.clone().into(), node.into(), end.into()]);
                statements.push(node);
            }
        }
    }

    /// `x = value` or `x += value` on a local.
    pub(super) fn assignment(&mut self, vars: &[Var]) -> Option<Id> {
        let targets: Vec<Var> = vars
            .iter()
            .filter(|v| v.assignable && !matches!(v.ty, Ty::Struct(_) | Ty::Array(_)))
            .cloned()
            .collect();

        if targets.is_empty() {
            return None;
        }

        let var = targets[self.bytes.below(targets.len())].clone();
        let (op, code) = if var.ty == Ty::Int && self.bytes.flag() {
            [(" += ", 145), (" -= ", 146)][self.bytes.below(2)]
        } else {
            (" = ", 61)
        };
        let left = self.ident(&var.name, Some(var.decl), Some(var.ty.name()));
        // Strings are written into a string literal, so an inserted one has no quotes.
        let value = if var.ty == Ty::Str {
            let found: Vec<Var> = vars.iter().filter(|v| v.ty == Ty::Str).cloned().collect();
            let from = found[self.bytes.below(found.len())].clone();
            self.ident(&from.name, Some(from.decl), Some("string".into()))
        } else {
            self.expr(&var.ty, vars).node
        };
        let node = self.tree.add(
            "Code_Binary_Operator",
            vec![left.into(), op.into(), value.into()],
        );
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "left", Expect::Node(left));
        self.tree.field(node, "right", Expect::Node(value));
        Some(node)
    }

    /// Leave `node` out of the tree: its text is used, and it is no node of the program.
    pub(super) fn forget(&mut self, node: Id) {
        self.tree.nodes[node].forgotten = true;

        for i in 0..self.tree.nodes[node].parts.len() {
            if let Part::Node(child) = self.tree.nodes[node].parts[i] {
                self.forget(child);
            }
        }
    }

    /// One statement, and what ends it. Lines before it (a trace) go into `before`.
    pub(super) fn statement(
        &mut self,
        vars: &mut Vec<Var>,
        after: &mut Vec<(Id, &'static str)>,
        indent: usize,
    ) -> (Id, &'static str) {
        let choice = if indent > 3 {
            self.bytes.below(3)
        } else {
            self.bytes.below(21)
        };

        match choice {
            8 => {
                if let Some(first) = self.assignment(vars) {
                    let mut inserted = vec![first];

                    for _ in 0..self.bytes.below(3) {
                        inserted.extend(self.assignment(vars));
                    }

                    let written: String = inserted.iter().map(|&n| self.tree.text(n)).collect();
                    // A call written in a string has no node, so it would run unreported.
                    let as_code = self.bytes.flag() || written.contains(['"', '(']);
                    let expression = if as_code {
                        let quoted = match inserted.as_slice() {
                            &[only] => only,
                            _ => {
                                let mut parts: Vec<Part> = vec!["{ ".into()];

                                for &node in &inserted {
                                    parts.extend([node.into(), "; ".into()]);
                                }

                                parts.push("}".into());
                                self.block_node(parts, inserted.clone(), Vec::new())
                            }
                        };
                        let code = self
                            .tree
                            .add("Code_Directive_Code", vec!["#code ".into(), quoted.into()]);
                        self.tree.field(code, "expression", Expect::Node(quoted));
                        code
                    } else {
                        // Text inserted as a string has its own positions: only the string is here.
                        let written = inserted
                            .iter()
                            .map(|&n| format!("{};", self.tree.text(n)))
                            .collect::<Vec<_>>()
                            .join(" ");

                        for &node in &inserted {
                            self.forget(node);
                        }

                        let string = self
                            .tree
                            .add("Code_Literal", vec![format!("\"{written}\"").into()]);
                        self.tree.field(string, "value_type", Expect::Int(2));
                        self.tree.field(string, "_string", Expect::Str(written));
                        self.tree.typed(string, "string")
                    };
                    let insert = self.tree.add(
                        "Code_Directive_Insert",
                        vec!["#insert ".into(), expression.into()],
                    );
                    self.tree
                        .field(insert, "expression", Expect::Node(expression));
                    self.tree.field(insert, "expansion", Expect::Skip);
                    return (insert, ";\n");
                }
            }
            9 if !self.macros.is_empty() => {
                if let Some(node) = self.assignment(vars) {
                    let (decl, name) = self.macros[self.bytes.below(self.macros.len())].clone();
                    let callee = self.ident(&name, Some(decl), None);
                    let code = self
                        .tree
                        .add("Code_Directive_Code", vec!["#code ".into(), node.into()]);
                    self.tree.field(code, "expression", Expect::Node(node));
                    let argument = self.argument(code, None);
                    self.tree.nodes[argument].fields[0].1 = Expect::Node(code);
                    let call = self.tree.add(
                        "Code_Procedure_Call",
                        vec![callee.into(), "(".into(), code.into(), ")".into()],
                    );
                    self.tree
                        .field(call, "procedure_expression", Expect::Node(callee));
                    self.tree
                        .field(call, "arguments_unsorted", Expect::Nodes(vec![argument]));
                    self.tree
                        .field(call, "arguments_sorted", Expect::Nodes(vec![code]));
                    self.tree.field(
                        call,
                        "resolved_procedure_expression",
                        Expect::Tag("Code_Procedure_Header"),
                    );
                    self.tree.field(call, "macro_expansion_block", Expect::Skip);
                    return (call, ";\n");
                }
            }
            10 => {
                let value = self.bytes.flag();
                let condition = self
                    .tree
                    .add("Code_Literal", vec![value.to_string().into()]);
                self.tree.field(condition, "value_type", Expect::Int(3));
                self.tree
                    .field(condition, "_s64", Expect::Int(value.into()));
                self.tree.typed(condition, "bool");
                // The branch may be one statement without braces.
                let braceless = (self.bytes.below(3) == 2)
                    .then(|| self.bare_branch(!value, vars))
                    .flatten();
                let end = if braceless.is_some() {
                    "; "
                } else {
                    " "
                };
                let then_block = match braceless {
                    Some(block) => block,
                    None => self.block_if(!value, vars, indent + 1),
                };
                let else_block = self.block_if(value, vars, indent + 1);
                let node = self.tree.add(
                    "Code_If",
                    vec![
                        "#if ".into(),
                        condition.into(),
                        " ".into(),
                        then_block.into(),
                        format!("{end}else ").into(),
                        else_block.into(),
                    ],
                );
                self.tree.field(node, "condition", Expect::Node(condition));
                self.tree
                    .field(node, "then_block", Expect::Node(then_block));
                self.tree
                    .field(node, "else_block", Expect::Node(else_block));
                // `IS_STATIC`, and `EVALUATED_AS_TRUE`.
                self.tree.field(node, "if_flags", Expect::Int(0x4));
                self.tree
                    .field(node, "static_if_flags", Expect::Int(value.into()));
                return (node, "\n");
            }
            11 => {
                let name = self.name("l");
                let parameter = self.declaration("q", &Ty::Int, true, None, false);
                let header = self.tree.add(
                    "Code_Procedure_Header",
                    vec!["(".into(), parameter.into(), ") => q".into()],
                );
                self.tree.nodes[header].opaque = true;
                let node = self.tree.add(
                    "Code_Declaration",
                    vec![format!("{name} := ").into(), header.into()],
                );
                self.tree.nodes[node].name = name.clone();
                self.tree.field(node, "name", Expect::Str(name));
                self.tree.field(node, "expression", Expect::Node(header));
                self.forget(parameter);
                return (node, ";\n");
            }
            12 => {
                // A member of an enum or of a namespace.
                let enums = self.enums.len();
                let total = enums + self.spaced.len();

                if total > 0 {
                    let picked = self.bytes.below(total);
                    let (owner, owner_name, member, member_name, ty) = if picked < enums {
                        let (decl, name, members) = self.enums[picked].clone();
                        let (member, id) = members[self.bytes.below(members.len())].clone();
                        (decl, name.clone(), id, member, name)
                    } else {
                        let (decl, name, _, member, id) = self.spaced[picked - enums].clone();
                        (decl, name, id, member, "s64".to_string())
                    };
                    let left = self.ident(&owner_name, Some(owner), None);
                    let right = self.ident(&member_name, Some(member), Some(ty.clone()));
                    // `IS_RHS_OF_DOT_DEREFERENCE`.
                    self.tree.field(right, "flags", Expect::Int(0x2));
                    let value = self.binary_node(left, ".", 46, right, None);
                    self.tree.typed(value, ty.clone());
                    let name = self.name("e");
                    let node = self.tree.add(
                        "Code_Declaration",
                        vec![format!("{name} := ").into(), value.into()],
                    );
                    self.tree.nodes[node].name = name.clone();
                    self.tree.field(node, "name", Expect::Str(name));
                    self.tree.field(node, "expression", Expect::Node(value));
                    self.tree.typed(node, ty);
                    return (node, ";\n");
                }
            }
            13 => {
                let found: Vec<Var> = vars
                    .iter()
                    .filter(|v| matches!(v.ty, Ty::Struct(i) if self.operators.contains(&i)))
                    .cloned()
                    .collect();

                if !found.is_empty() {
                    let var = found[self.bytes.below(found.len())].clone();
                    let ty = var.ty.clone();
                    let left = self.ident(&var.name, Some(var.decl), Some(ty.name()));
                    let right = self.ident(&var.name, Some(var.decl), Some(ty.name()));
                    let value = self.binary_node(left, " + ", 43, right, Some(&ty));
                    let name = self.name("o");
                    let node = self.declaration(&name, &ty, false, Some(value), false);
                    self.tree.field(node, "flags", Expect::Int(0));
                    vars.push(Var {
                        name,
                        ty,
                        decl: node,
                        assignable: true,
                    });
                    return (node, ";\n");
                }
            }
            14 => {
                if let Some(node) = self.assignment(vars) {
                    return (node, ";\n");
                }
            }
            15 => {
                if let Some(node) = self.switch(vars, indent + 1) {
                    return (node, "\n");
                }
            }
            16 => return (self.push_context(vars, after, indent), ";\n"),
            17 => return (self.array_declaration(vars), ";\n"),
            18 => {
                if let Some(node) = self.element_assignment(vars) {
                    return (node, ";\n");
                }
            }
            19 => {
                if let Some(node) = self.compound_declaration(vars, after) {
                    return (node, ";\n");
                }
            }
            20 => {
                if let Some(node) = self.variadic_call(vars) {
                    return (node, ";\n");
                }
            }
            1 => {
                if let Some(node) = self.assignment(vars) {
                    return (node, ";\n");
                }
            }
            2 => {
                let ty = self.scalar();

                if let Some(call) = self.call(&ty, vars) {
                    return (call, ";\n");
                }
            }
            3 => {
                let condition = self.expr(&Ty::Bool, vars);
                // A condition without a name or a call is the compiler's to fold.
                let constant = !self.runs(condition.node);
                let then_block = self.block_if(constant, vars, indent + 1);
                let mut parts: Vec<Part> = vec![
                    "if ".into(),
                    condition.node.into(),
                    " ".into(),
                    then_block.into(),
                ];
                let else_block = self
                    .bytes
                    .flag()
                    .then(|| self.block_if(constant, vars, indent + 1));

                if let Some(e) = else_block {
                    parts.extend([" else ".into(), e.into()]);
                }

                let node = self.tree.add("Code_If", parts);
                self.tree
                    .field(node, "condition", Expect::Node(condition.node));
                self.tree
                    .field(node, "then_block", Expect::Node(then_block));

                if let Some(e) = else_block {
                    self.tree.field(node, "else_block", Expect::Node(e));
                }

                return (node, "\n");
            }
            4 => {
                let condition = self.tree.add("Code_Literal", vec!["false".into()]);
                self.tree.field(condition, "value_type", Expect::Int(3));
                self.tree.typed(condition, "bool");
                let body = self.block_if(true, vars, indent + 1);
                let node = self.tree.add(
                    "Code_While",
                    vec!["while ".into(), condition.into(), " ".into(), body.into()],
                );
                self.tree.field(node, "condition", Expect::Node(condition));
                self.tree.field(node, "block", Expect::Node(body));
                return (node, "\n");
            }
            5 => {
                // Few turns, so that calls inside nested loops stay quick to run.
                let low = self.small(2);
                let high = self.small(3);
                let reverse = self.bytes.below(4) == 3;
                let head = if reverse {
                    "for < "
                } else {
                    "for "
                };
                let name = self.name("i");
                let iterator = self.tree.add("Code_Declaration", vec![name.clone().into()]);
                self.tree.nodes[iterator].name = name.clone();
                self.tree.field(iterator, "name", Expect::Str(name.clone()));
                self.tree.field(iterator, "flags", Expect::Int(0x8));
                self.tree.typed(iterator, "s64");

                let mark = vars.len();
                vars.push(Var {
                    name,
                    ty: Ty::Int,
                    decl: iterator,
                    assignable: false,
                });
                let body = self.block(vars, None, None, indent + 1);
                vars.truncate(mark);

                let node = self.tree.add(
                    "Code_For",
                    vec![
                        head.into(),
                        iterator.into(),
                        ": ".into(),
                        low.into(),
                        "..".into(),
                        high.into(),
                        " ".into(),
                        body.into(),
                    ],
                );
                self.tree
                    .field(node, "iteration_expression", Expect::Node(low));
                self.tree
                    .field(node, "iteration_expression_right", Expect::Node(high));
                self.tree.field(node, "block", Expect::Node(body));
                self.tree.field(node, "ident_decl", Expect::Node(iterator));
                self.tree.field(node, "index_decl", Expect::Skip);
                self.tree.field(node, "ident_it", Expect::Skip);
                self.tree.field(node, "ident_it_index", Expect::Skip);
                self.tree.field(
                    node,
                    "for_flags",
                    Expect::Int(if reverse {
                        2
                    } else {
                        0
                    }),
                );
                return (node, "\n");
            }
            6 => {
                let body = self.block(vars, None, None, indent + 1);

                if self.bytes.flag() {
                    let node = self
                        .tree
                        .add("Code_Defer", vec!["defer ".into(), body.into()]);
                    self.tree.field(node, "block", Expect::Node(body));
                    return (node, "\n");
                }

                return (body, "\n");
            }
            7 if !self.structs.is_empty() => {
                let ty = Ty::Struct(self.bytes.below(self.structs.len()));
                let name = self.name("s");
                let value = self.bytes.flag().then(|| self.literal(&ty));
                let node = self.declaration(&name, &ty, value.is_none(), value, false);
                self.tree.field(node, "flags", Expect::Int(0));
                vars.push(Var {
                    name,
                    ty,
                    decl: node,
                    assignable: true,
                });
                return (node, ";\n");
            }
            _ => {}
        }

        // A declaration, with its type traced.
        let ty = if self.in_poly && self.bytes.flag() {
            Ty::Poly
        } else {
            self.scalar()
        };
        let value = self.expr(&ty, vars);
        let name = self.name("v");
        let written = ty != Ty::Poly && self.bytes.below(4) == 3;
        let node = self.declaration(&name, &ty, written, Some(value.node), false);
        self.tree.field(node, "flags", Expect::Int(0));

        let trace = self.trace(&name, node);
        after.push((trace, ";\n"));

        vars.push(Var {
            name,
            ty,
            decl: node,
            assignable: true,
        });
        (node, ";\n")
    }
}
