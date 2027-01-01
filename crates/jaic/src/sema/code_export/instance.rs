//! What an instance of a polymorphic procedure was made for: the constants bound in it.
use super::Exporter;
use super::constants::node;
use super::flags::{decl_flags, value_flags};
use super::names::declaration_span;
use super::node_end;
use crate::records::{Field, FieldRef, Item, RecordTag};
use crate::sema::scope::Resolved;
use crate::sema::value::Value;
use crate::sema::{ProcId, Span};

impl Exporter<'_> {
    /// `Code_Procedure_Header.constants_block`: a declaration for each constant the instance
    /// `p` binds, with the value it was made for. 0 when `p` is no instance.
    pub(super) fn constants_block(&mut self, p: ProcId, span: Span) -> i64 {
        let Some(c) = self.c.as_deref() else {
            return 0;
        };
        let Some(bindings) = c.proc(p).bindings else {
            return 0;
        };
        let header = c.proc(p).lit.header.clone();
        let mut declarations = Vec::new();

        for (id, name) in c.declared(bindings) {
            let Some(c) = self.c.as_deref_mut() else {
                break;
            };
            let Ok(Resolved::Const {
                value, ..
            }) = c.resolve_entity(id)
            else {
                continue;
            };
            // A constant a parameter binds is declared by that whole parameter, as the
            // header's argument is.
            let parameter = header
                .params
                .iter()
                .find(|p| (p.baked || p.auto_bake) && p.name.is_some_and(|n| n.name == name));
            let at = parameter.map_or_else(|| declaration_span(c.entity(id)), |p| p.span);
            let Some(declaration) = self.entity_declaration(name, id) else {
                continue;
            };

            if parameter.is_some() {
                self.cover(declaration, at);
            }

            let written = matches!(
                self.r.field(declaration, "expression"),
                Some(FieldRef::Ref(expression)) if expression != 0
            );

            if !written {
                let expression = self.bound_value(&value, at);

                if let Some(record) = self.r.get_mut(declaration) {
                    record.set("expression", Field::Item(Item::Ref(expression)));
                    record.set("flags", Field::Item(Item::Int(decl_flags::IS_CONSTANT)));
                }
            }

            declarations.push(declaration);
        }

        if declarations.is_empty() {
            return 0;
        }

        let mut block = self.node(RecordTag::CodeBlock, node::BLOCK, span);

        block
            .int("block_type", 2)
            .refs("members", declarations.clone())
            .refs("statements", declarations);
        self.add(block)
    }

    /// Gives the node `id` the range of `span`.
    fn cover(&mut self, id: i64, span: Span) {
        let Some(c) = self.c.as_deref() else {
            return;
        };

        if span.file.0 as usize >= c.src.sources.len() {
            return;
        }

        let source = c.src.sources.get(span.file);
        let (l0, c0) = source.line_col(span.start);
        let (l1, c1) = source.line_col(node_end(&source.text, span));

        if let Some(record) = self.r.get_mut(id) {
            for (name, at) in [("l0", l0), ("c0", c0), ("l1", l1), ("c1", c1)] {
                record.set(name, Field::Item(Item::Int(at as i64)));
            }
        }
    }

    /// A literal of a bound constant's value, or the node of a bound type; 0 for a value
    /// neither writes.
    fn bound_value(&mut self, value: &Value, span: Span) -> i64 {
        let (value_type, field, number) = match value {
            Value::Int(v) => (1, "_s64", *v as i64),
            Value::Float(v) => (1, "_float64", v.value().to_bits() as i64),
            Value::Bool(b) => (3, "_s64", i64::from(*b)),
            Value::String(s) => {
                let mut record = self.literal(span, 2);

                record.str("_string", s);

                return self.add(record);
            }
            Value::Type(t) => {
                let named = self.ty(*t);
                let mut record = self.node(
                    RecordTag::CodeTypeInstantiation,
                    node::TYPE_INSTANTIATION,
                    span,
                );

                record.ptr("result", named);

                return self.add(record);
            }
            _ => return 0,
        };
        let mut record = self.literal(span, value_type);

        record.int(field, number);

        if value_type == 1 {
            let float = if matches!(value, Value::Float(_)) {
                value_flags::FLOAT
            } else {
                0
            };

            record.int("value_flags", value_flags::IS_A_NUMBER | float);
        }

        self.add(record)
    }
}
