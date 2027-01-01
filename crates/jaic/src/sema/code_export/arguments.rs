//! A call's `arguments_sorted`: one value per parameter of the procedure it calls, in the
//! parameters' order, as checking matched them.
use super::Exporter;
use super::constants::node;
use crate::records::{Field, FieldRef, Item, RecordTag};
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
        // A spread argument's node is what is written after the `..`; the slice it is passed as
        // is on a node of its own among the sorted arguments.
        let slices = self.split_spreads(call, written);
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
                SortedArg::Written(at) => written[*at as usize],
                SortedArg::Spread {
                    at, ..
                } => slices
                    .iter()
                    .find(|(spread, _)| spread == at)
                    .map_or(written[*at as usize], |&(_, slice)| slice),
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

    /// Gives the node of each spread argument its own type, and returns, for each whose type
    /// that changes, the argument with a node typed as the slice.
    /// A `return`'s `arguments_sorted`, from the `written` values of `values`.
    pub(super) fn return_order(
        &self,
        values: &[jaic_syntax::ast::Arg],
        written: &[i64],
    ) -> Vec<i64> {
        let order = values.first().and_then(|first| {
            let c = self.c.as_deref()?;

            c.meta.typed.return_order(self.place()?, first.value.id)
        });

        order
            .into_iter()
            .flatten()
            .filter_map(|&at| written.get(at as usize).copied())
            .collect()
    }

    fn split_spreads(
        &mut self,
        call: Option<&(Place, TypedCall)>,
        written: &[i64],
    ) -> Vec<(u32, i64)> {
        let Some(entries) = call.and_then(|(_, call)| call.args.as_deref()) else {
            return Vec::new();
        };
        let mut slices = Vec::new();

        for entry in entries {
            let &SortedArg::Spread {
                at,
                own,
            } = entry
            else {
                continue;
            };
            let node = written[at as usize];
            let Some(FieldRef::Ref(passed)) = self.r.field(node, "type") else {
                continue;
            };

            if own == TypeId::VOID {
                continue;
            }

            let own = self.ty(own);

            if own == passed {
                continue;
            }

            let Some(record) = self.r.get_mut(node) else {
                continue;
            };
            let slice = record.clone();

            record.set("type", Field::Item(Item::Ref(own)));

            let serial = super::NODE_NAMES.with(|names| names.serial);

            slices.push((at, self.r.add_renumbered(slice, serial)));
        }

        slices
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
