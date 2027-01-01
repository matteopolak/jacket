//! A call's `arguments_sorted`: one value per parameter of the procedure it calls, in the
//! parameters' order, as checking matched them.
use super::Exporter;
use super::constants::node;
use crate::records::RecordTag;
use crate::sema::typed::{Place, SortedArg, TypedCall, Unit};
use crate::sema::{Span, TypeId};

impl Exporter<'_> {
    /// `written` holds the values of the call's arguments as it writes them. Named arguments are
    /// at their parameter, an omitted one is its default, and the values for a variadic
    /// parameter are one `Code_Make_Varargs` (a spread `..values` is passed as it is). `written`
    /// comes back unchanged for a call nothing matched (one nothing checked, C varargs).
    pub(super) fn sorted_arguments(
        &mut self,
        call: Option<&(Place, TypedCall)>,
        written: &[i64],
        span: Span,
    ) -> Vec<i64> {
        // Only a reader of `arguments_sorted` pays for this.
        let entries = call
            .filter(|_| self.reads("Code_Procedure_Call", "arguments_sorted"))
            .and_then(|(_, call)| Some((call.callee, call.args.as_deref()?)));
        let Some((callee, entries)) = entries else {
            return written.to_vec();
        };
        let mut sorted = Vec::with_capacity(entries.len());

        for entry in entries {
            let value = match entry {
                SortedArg::Written(at) | SortedArg::Spread(at) => written[*at as usize],
                SortedArg::Varargs {
                    element,
                    written: gathered,
                } => {
                    let values: Vec<i64> =
                        gathered.iter().map(|&at| written[at as usize]).collect();
                    let element = match *element {
                        TypeId::VOID => 0,
                        element => self.ty(element),
                    };
                    let mut rec = self.node(RecordTag::CodeMakeVarargs, node::MAKE_VARARGS, span);

                    rec.refs("expressions", values).ptr("element_type", element);
                    self.unwritten(|export| export.add(rec))
                }
                SortedArg::Default(param) => self.default_argument(callee, *param as usize, span),
            };

            sorted.push(value);
        }

        sorted
    }

    /// The default of parameter `param` of `callee`, read where the header is written.
    fn default_argument(&mut self, callee: crate::sema::ProcId, param: usize, span: Span) -> i64 {
        let Some(c) = self.c.as_deref_mut() else {
            return 0;
        };
        let header = c.proc(callee).lit.header.clone();
        let (Some(default), Ok(sig)) = (&header.params[param].default, c.signature(callee, span))
        else {
            return 0;
        };
        let scope = std::mem::replace(&mut self.scope, sig.scope);
        let at = self.at.replace(Place::root(Unit::Scope(sig.scope)));
        let runtime_index = header.params[..param].iter().filter(|p| !p.baked).count();
        let number = super::procs::number_literal(Some(default))
            .zip(sig.params.get(runtime_index).map(|p| p.ty));
        let was = std::mem::replace(&mut self.default_number, number);
        let in_default = std::mem::replace(&mut self.in_default, true);
        let value = self.unwritten(|export| export.expr(default));

        self.default_number = was;
        self.in_default = in_default;

        self.scope = scope;
        self.at = at;
        value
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
