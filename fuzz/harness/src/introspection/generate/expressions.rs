//! Writing expressions of a given type, and calls.

use super::super::model::{Expect, Id, Part, Place};
use super::{Expr, Gen, Proc, Ty, Var};

impl Gen<'_> {
    pub(super) fn struct_literal(&mut self, index: usize) -> Id {
        let ty = Ty::Struct(index);
        let type_inst = self.type_inst(&ty);
        let mut parts: Vec<Part> = vec![type_inst.into(), ".{".into()];
        let mut arguments = Vec::new();
        let members = self.structs[index].members.clone();

        for (name, member_ty, _) in &members {
            if !self.bytes.flag() {
                continue;
            }

            if !arguments.is_empty() {
                parts.push(", ".into());
            }

            let left = self.ident(name, None, None);
            let right = self.literal(member_ty);
            let node = self.binary_node(left, " = ", 61, right, None);
            arguments.push(node);
            parts.push(node.into());
        }

        parts.push("}".into());

        let info = self.tree.add("Code_Struct_Literal_Info", Vec::new());
        self.tree
            .field(info, "type_expression", Expect::Node(type_inst));
        self.tree.field(info, "arguments", Expect::Nodes(arguments));

        let node = self.tree.add("Code_Literal", parts);
        self.tree.field(node, "value_type", Expect::Int(7));
        self.tree
            .field(node, "struct_literal_info", Expect::Node(info));
        self.tree.typed(node, ty.name())
    }

    pub(super) fn binary_node(
        &mut self,
        left: Id,
        op: &str,
        code: i64,
        right: Id,
        ty: Option<&Ty>,
    ) -> Id {
        let node = self.tree.add(
            "Code_Binary_Operator",
            vec![left.into(), op.into(), right.into()],
        );
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "left", Expect::Node(left));
        self.tree.field(node, "right", Expect::Node(right));
        self.tree.nodes[node].ty = ty.map(Ty::name);
        node
    }

    /// An expression of type `ty` that can be written as an operand.
    pub(super) fn expr(&mut self, ty: &Ty, vars: &[Var]) -> Expr {
        self.depth += 1;
        let out = self.expr_inner(ty, vars);
        self.depth -= 1;
        out
    }

    pub(super) fn expr_inner(&mut self, ty: &Ty, vars: &[Var]) -> Expr {
        let choice = if self.depth > 3 {
            self.bytes.below(2)
        } else {
            self.bytes.below(10)
        };

        match choice {
            1 => {
                if let Some(var) = self.pick(ty, vars) {
                    return Expr::atom(self.ident(&var.name, Some(var.decl), Some(ty.name())));
                }
            }
            2 => {
                if let Some(call) = self.call(ty, vars) {
                    return Expr::atom(call);
                }
            }
            3 => {
                if let Some(node) = self.member(ty, vars) {
                    return Expr::atom(node);
                }
            }
            4 => {
                if let Some(node) = self.operator(ty, vars) {
                    return node;
                }
            }
            5 => return self.parenthesized(ty, vars),
            6 => {
                if let Some(node) = self.unary(ty, vars) {
                    return Expr {
                        node,
                        compound: true,
                    };
                }
            }
            7 => {
                if let Some(node) = self.conversion(ty, vars) {
                    return node;
                }
            }
            8 if *ty == Ty::Int => {
                if let Some(node) = self.subscript(vars) {
                    return Expr::atom(node);
                }
            }
            9 => {
                if let Some(node) = self.ifx(ty, vars) {
                    return Expr {
                        node,
                        compound: true,
                    };
                }
            }
            _ => {}
        }

        match ty {
            // `T` has no literal: a parameter of that type is always in scope.
            Ty::Poly => {
                let var = self.pick(ty, vars).expect("a `T` in a polymorph's scope");
                Expr::atom(self.ident(&var.name, Some(var.decl), Some(ty.name())))
            }
            _ => Expr::atom(self.literal(ty)),
        }
    }

    pub(super) fn pick(&mut self, ty: &Ty, vars: &[Var]) -> Option<Var> {
        let fitting: Vec<&Var> = self
            .constants
            .iter()
            .chain(vars)
            .filter(|v| v.ty == *ty)
            .collect();

        (!fitting.is_empty()).then(|| fitting[self.bytes.below(fitting.len())].clone())
    }

    /// Write `expr` where an operand is needed, in parentheses when it is an operation.
    pub(super) fn operand(&mut self, expr: &Expr) -> Vec<Part> {
        if !expr.compound {
            return vec![expr.node.into()];
        }

        self.tree.nodes[expr.node].flags |= 0x10;
        vec!["(".into(), expr.node.into(), ")".into()]
    }

    pub(super) fn parenthesized(&mut self, ty: &Ty, vars: &[Var]) -> Expr {
        let mut inner = self.expr(ty, vars);

        if inner.compound {
            // Its user adds the parentheses.
            return inner;
        }

        // A name or a literal in parentheses of its own is one node, not two.
        if self.tree.nodes[inner.node].flags & 0x10 == 0 {
            inner.compound = true;
        }

        inner
    }

    pub(super) fn operator(&mut self, ty: &Ty, vars: &[Var]) -> Option<Expr> {
        let (operand, op, code) = match ty {
            Ty::Int => {
                let (op, code) = [
                    (" + ", 43),
                    (" - ", 45),
                    (" * ", 42),
                    (" & ", 38),
                    (" | ", 124),
                ][self.bytes.below(5)];
                (Ty::Int, op, code)
            }
            Ty::Float => {
                let (op, code) = [(" + ", 43), (" - ", 45), (" * ", 42)][self.bytes.below(3)];
                (Ty::Float, op, code)
            }
            Ty::Bool => match self.bytes.below(3) {
                0 => (Ty::Bool, " && ", 133),
                1 => (Ty::Bool, " || ", 134),
                _ => {
                    let (op, code) = [
                        (" == ", 131),
                        (" != ", 132),
                        (" < ", 60),
                        (" > ", 62),
                        (" <= ", 135),
                        (" >= ", 136),
                    ][self.bytes.below(6)];
                    (Ty::Int, op, code)
                }
            },
            _ => return None,
        };

        // Arithmetic on float constants stays untyped, so one operand is a variable.
        let left = if operand == Ty::Float {
            let found: Vec<Var> = vars.iter().filter(|v| v.ty == operand).cloned().collect();

            if found.is_empty() {
                return None;
            }

            let var = found[self.bytes.below(found.len())].clone();
            Expr::atom(self.ident(&var.name, Some(var.decl), Some(operand.name())))
        } else {
            self.expr(&operand, vars)
        };
        let right = self.expr(&operand, vars);
        let mut parts = self.operand(&left);
        parts.push(op.into());
        parts.extend(self.operand(&right));

        let node = self.tree.add("Code_Binary_Operator", parts);
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "left", Expect::Node(left.node));
        self.tree.field(node, "right", Expect::Node(right.node));
        self.tree.typed(node, ty.name());
        Some(Expr {
            node,
            compound: true,
        })
    }

    pub(super) fn unary(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        let (op, code) = match ty {
            Ty::Int => [("-", 45), ("~", 126)][self.bytes.below(2)],
            Ty::Bool => ("!", 33),
            _ => return None,
        };
        // A negated literal is one literal, so the operand is a name.
        let var = self.pick(ty, vars)?;
        let sub = self.ident(&var.name, Some(var.decl), Some(ty.name()));
        let node = self
            .tree
            .add("Code_Unary_Operator", vec![op.into(), sub.into()]);
        self.tree.field(node, "operator_type", Expect::Int(code));
        self.tree.field(node, "subexpression", Expect::Node(sub));
        Some(self.tree.typed(node, ty.name()))
    }

    /// `cast(T) x`, `x.(T)` or `ifx`.
    pub(super) fn conversion(&mut self, ty: &Ty, vars: &[Var]) -> Option<Expr> {
        if !matches!(ty, Ty::Int | Ty::Float) {
            return None;
        }

        let var = self.pick(&Ty::Int, vars)?;
        let from = self.ident(&var.name, Some(var.decl), Some("s64".into()));
        let target = self.type_inst(ty);
        let postfix = self.bytes.flag();
        let parts = if postfix {
            vec![from.into(), ".(".into(), target.into(), ")".into()]
        } else {
            vec!["cast(".into(), target.into(), ") ".into(), from.into()]
        };
        let node = self.tree.add("Code_Cast", parts);
        self.tree.field(node, "target_type", Expect::Node(target));
        self.tree.field(node, "expression", Expect::Node(from));
        let flags = if postfix {
            0x1000
        } else {
            0
        };
        self.tree.field(node, "cast_flags", Expect::Int(flags));
        self.tree.typed(node, ty.name());
        // `cast(T) a + b` converts the sum, so as an operand it takes parentheses.
        Some(Expr {
            node,
            compound: !postfix,
        })
    }

    /// `ifx c then a else b`, on a variable so that it is not a constant.
    pub(super) fn ifx(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        if !matches!(ty, Ty::Int | Ty::Bool | Ty::Str) {
            return None;
        }

        let found: Vec<Var> = vars.iter().filter(|v| v.ty == Ty::Bool).cloned().collect();

        if found.is_empty() {
            return None;
        }

        let var = found[self.bytes.below(found.len())].clone();
        let condition = self.ident(&var.name, Some(var.decl), Some("bool".into()));
        let mut parts: Vec<Part> = vec!["ifx ".into(), condition.into()];
        let mut blocks = Vec::new();

        for word in [" then ", " else "] {
            let value = self.expr(ty, vars);
            let written = self.operand(&value);
            let block = self.block_node(written, vec![value.node], Vec::new());
            self.tree.nodes[block].place = Place::Open;
            parts.extend([word.into(), block.into()]);
            blocks.push(block);
        }

        let node = self.tree.add("Code_If", parts);
        self.tree.field(node, "condition", Expect::Node(condition));
        self.tree.field(node, "then_block", Expect::Node(blocks[0]));
        self.tree.field(node, "else_block", Expect::Node(blocks[1]));
        // `IS_IFX`.
        self.tree.field(node, "if_flags", Expect::Int(0x2));
        Some(self.tree.typed(node, ty.name()))
    }

    /// `x.member` of a struct variable.
    pub(super) fn member(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        let mut found = Vec::new();

        for var in vars {
            if let Ty::Struct(i) = var.ty {
                for (name, member_ty, decl) in &self.structs[i].members {
                    if member_ty == ty {
                        found.push((var.clone(), name.clone(), *decl));
                    }
                }
            }
        }

        if found.is_empty() {
            return None;
        }

        let (var, name, decl) = found[self.bytes.below(found.len())].clone();
        let left = self.ident(&var.name, Some(var.decl), Some(var.ty.name()));
        let right = self.ident(&name, Some(decl), Some(ty.name()));
        // `IS_RHS_OF_DOT_DEREFERENCE`.
        self.tree.field(right, "flags", Expect::Int(0x2));
        Some(self.binary_node(left, ".", 46, right, Some(ty)))
    }

    /// A call returning `ty`, to a procedure declared so far.
    pub(super) fn call(&mut self, ty: &Ty, vars: &[Var]) -> Option<Id> {
        let polys = self
            .procs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.ret == Ty::Poly);
        let fitting: Vec<usize> = self
            .procs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.ret == *ty)
            .map(|(i, _)| i)
            .chain(polys.filter(|_| *ty != Ty::Poly).map(|(i, _)| i))
            .collect();

        if fitting.is_empty() {
            return None;
        }

        let proc = self.procs[fitting[self.bytes.below(fitting.len())]].clone();
        Some(self.call_to(&proc, ty, vars))
    }

    pub(super) fn call_to(&mut self, proc: &Proc, ty: &Ty, vars: &[Var]) -> Id {
        self.sites += 1;
        let site = self.sites;

        let callee_ty = None;
        // An overloaded name has no declaration to point at: the run says which one was reached.
        let declared = (!proc.overloaded).then_some(proc.decl);
        let callee = self.ident(&proc.name, declared, callee_ty);

        let number = self.tree.add("Code_Literal", vec![site.to_string().into()]);
        self.tree.field(number, "value_type", Expect::Int(1));
        self.tree.field(number, "_s64", Expect::Int(site as i64));
        self.tree.field(number, "value_flags", Expect::Int(1));
        self.tree.typed(number, "s64");

        let mut parts: Vec<Part> = vec![callee.into(), "(".into(), number.into()];
        let mut unsorted = vec![self.argument(number, None)];
        let mut sorted = vec![number];

        // Which parameters are written, and in what order.
        let named = !proc.params.is_empty() && self.bytes.below(3) == 2;
        let mut order: Vec<usize> = (0..proc.params.len()).collect();

        if named && order.len() > 1 && self.bytes.flag() {
            order.reverse();
        }

        let mut values = vec![None; proc.params.len()];
        let mut skipped = false;

        for i in order {
            let param = &proc.params[i];

            // Without names, only the last parameters can be left to their defaults.
            if param.default.is_some()
                && (named || skipped || i + 1 == proc.params.len())
                && self.bytes.flag()
            {
                skipped = true;
                continue;
            }

            if skipped && !named {
                skipped = false;
            }

            let wanted = if param.ty == Ty::Poly {
                ty.clone()
            } else {
                param.ty.clone()
            };
            // `$name` takes only a constant.
            let value = if param.bake == 1 {
                Expr::atom(self.literal(&wanted))
            } else {
                self.expr(&wanted, vars)
            };
            parts.push(", ".into());
            let label = named.then(|| self.ident(&param.name, None, None));

            if let Some(label) = label {
                parts.extend([label.into(), " = ".into()]);
            }

            let written = self.operand(&value);
            parts.extend(written);
            unsorted.push(self.argument(value.node, label));
            values[i] = Some(value.node);
        }

        for (value, param) in values.iter().zip(&proc.params) {
            sorted.extend(value.or(param.default));
        }

        parts.push(")".into());

        let node = self.tree.add("Code_Procedure_Call", parts);
        self.tree
            .field(node, "procedure_expression", Expect::Node(callee));
        self.tree
            .field(node, "arguments_unsorted", Expect::Nodes(unsorted));
        self.tree
            .field(node, "arguments_sorted", Expect::Nodes(sorted));
        self.tree.field(
            node,
            "resolved_procedure_expression",
            Expect::Tag("Code_Procedure_Header"),
        );

        if proc.overloaded {
            self.tree.field(node, "overloads", Expect::Skip);
        }

        self.tree.typed(node, ty.name())
    }

    pub(super) fn argument(&mut self, expression: Id, name: Option<Id>) -> Id {
        let node = self.tree.add("Code_Argument", Vec::new());
        self.tree
            .field(node, "expression", Expect::Same(expression));

        if let Some(name) = name {
            self.tree.field(node, "name", Expect::Node(name));
        }

        node
    }
}
