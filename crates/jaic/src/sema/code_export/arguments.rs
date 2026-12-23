//! A call's `arguments_sorted`: one value per parameter of the procedure it calls, in the
//! parameters' order.
use super::Exporter;
use super::constants::node;
use crate::records::RecordTag;
use crate::sema::{ProcId, Span, ast};

impl Exporter<'_> {
    /// `written` holds the values of `args` as the call writes them. Named arguments move to
    /// their parameter, an omitted one is its default, and the values for a variadic parameter
    /// become one `Code_Make_Varargs` (a spread `..values` is passed as it is). `written` comes
    /// back unchanged when the arguments do not fit the procedure.
    pub(super) fn sort_arguments(
        &mut self,
        proc: Option<ProcId>,
        args: &[ast::Arg],
        written: Vec<i64>,
        span: Span,
    ) -> Vec<i64> {
        // Only a reader of `arguments_sorted` pays for this.
        if !self.reads("Code_Procedure_Call", "arguments_sorted") {
            return written;
        }

        let (Some(p), Some(c)) = (proc, self.c.as_deref_mut()) else {
            return written;
        };
        let info = c.proc(p);
        let header = info.lit.header.clone();
        let scope = info.bindings.unwrap_or(info.scope);
        let signature = header
            .params
            .iter()
            .any(|p| p.variadic)
            .then(|| c.signature(p, span).ok())
            .flatten();

        // A C variadic procedure makes no array of its arguments.
        if signature.as_ref().is_some_and(|s| s.c_varargs) {
            return written;
        }

        let params = &header.params;
        let mut slots: Vec<Vec<usize>> = vec![Vec::new(); params.len()];
        let mut next = 0;

        for (at, arg) in args.iter().enumerate() {
            let slot = match arg.name {
                Some(name) => params
                    .iter()
                    .position(|p| p.name.is_some_and(|n| n.name == name.name)),
                None => (next < params.len()).then_some(next),
            };
            let Some(slot) = slot else {
                return written;
            };

            slots[slot].push(at);
            next = if params[slot].variadic {
                slot
            } else {
                slot + 1
            };
        }

        let mut sorted = Vec::with_capacity(params.len());

        for (slot, param) in params.iter().enumerate() {
            let values: Vec<i64> = slots[slot].iter().map(|&at| written[at]).collect();
            let spread = slots[slot].first().is_some_and(|&at| args[at].spread);

            if param.variadic && !spread {
                let element = signature
                    .as_ref()
                    .and_then(|s| s.params.get(slot))
                    .and_then(|s| self.c.as_deref()?.ty.jai_variadic_element(s.ty, span).ok());
                let element = element.map_or(0, |t| self.ty(t));
                let mut rec = self.node(RecordTag::CodeMakeVarargs, node::MAKE_VARARGS, span);

                rec.refs("expressions", values).ptr("element_type", element);
                sorted.push(self.unwritten(|export| export.add(rec)));
            } else if let Some(&value) = values.first() {
                sorted.push(value);
            } else if let Some(default) = &param.default {
                // Read where the header is written.
                let outer = std::mem::replace(&mut self.scope, scope);
                let value = self.unwritten(|export| export.expr(default));

                self.scope = outer;
                sorted.push(value);
            } else {
                return written;
            }
        }

        sorted
    }

    /// Export nodes the program did not write at this call: they are in neither `all` nor any
    /// `subexpressions`, so what those lists hold does not depend on who reads
    /// `arguments_sorted`.
    fn unwritten(&mut self, export: impl FnOnce(&mut Self) -> i64) -> i64 {
        let written = std::mem::take(&mut self.sub);
        let node = export(self);

        self.sub = written;
        node
    }
}
