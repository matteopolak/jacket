//! The allocator ownership query observes an address; it does not access that block.
use jaic::intern::Sym;
use jaic::sema::{
    Value,
    scope::{EntityState, Resolved},
};

use super::super::{
    Compiler, Event, HashSet, LifetimeArgument, ProcId, Procs, Resolver, Root, Seen, Summary,
};

pub(in crate::rules) fn address_query(
    compiler: &Compiler,
    proc: ProcId,
    args: &[LifetimeArgument],
) -> bool {
    // This is the bootstrap Allocator ABI, like ALLOCATE/RESIZE/FREE elsewhere.
    if args.iter().find(|a| a.formal == 0).and_then(|a| a.constant) != Some(9) {
        return false;
    }

    let Some(signature) = compiler.pr.procs[proc.0 as usize].sig.as_ref() else {
        return false;
    };
    let Some(preload) = compiler.ns.preload else {
        return false;
    };
    let scope = compiler.ns.modules[preload.0 as usize].scope;

    compiler
        .scope_names(scope, Sym::intern("Allocator"))
        .into_iter()
        .flatten()
        .any(|id| {
            let EntityState::Done(Resolved::Const {
                value: Value::Type(ty),
                ..
            }) = &compiler.entity(*id).state
            else {
                return false;
            };

            compiler.ty.types.as_struct(*ty).is_some_and(|st| {
                compiler
                    .ty
                    .types
                    .struct_info(st)
                    .fields
                    .iter()
                    .any(|field| {
                        field.name == Some(Sym::intern("proc")) && field.ty == signature.ty
                    })
            })
        })
}

impl Resolver<'_> {
    /// The parameters of this body that are only passed on to such a query. A wrapper keeps the
    /// meaning only when the queried parameter is never accessed, kept, returned, written, or
    /// passed to an operation that may end it.
    pub(super) fn address_queries(&self, summary: &Summary, all: &Procs) -> HashSet<usize> {
        let mut queries = HashSet::default();

        for event in self.body.blocks.iter().flat_map(|b| &b.events) {
            let Event::Call {
                callee,
                args,
                expands: false,
                ..
            } = event
            else {
                continue;
            };
            let direct = address_query(self.compiler, *callee, args);
            let wrapped = all.get(callee).map(|s| &s.address_queries);

            for arg in args {
                if (direct && arg.formal == 3
                    || wrapped.is_some_and(|queries| queries.contains(&arg.formal)))
                    && let Some(path) = self.argument_trace(arg, all, &mut Seen::default(), 0)
                    && let Root::Parameter(formal) = path.root
                    && path.steps.is_empty()
                {
                    queries.insert(formal);
                }
            }
        }

        queries.retain(|n| {
            let own = Root::Parameter(*n);

            !summary.may_reads.contains_key(n)
                && !summary.unknown_write.contains(n)
                && !summary.escapes.contains(n)
                && !summary.may.keys().any(|e| e.target.root == own)
                && !summary.returns.values().any(|(p, _)| p.root == own)
        });
        queries
    }
}
