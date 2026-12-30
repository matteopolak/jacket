//! Mixed return origins remain may contracts, so callers retain the temporary risk.
use super::{Event, Procs, Resolver, Summary, possible::steps};

impl Resolver<'_> {
    pub(super) fn infer_may_returns(
        &self,
        next: &mut Summary,
        all: &Procs,
        live: &super::flow::Live,
    ) {
        next.may_returns.clear();
        next.may_return_fields.clear();

        for event in self
            .body
            .blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| live.contains(*i))
            .flat_map(|(_, b)| &b.events)
        {
            if let Event::Return {
                value,
                index,
                ty,
                ..
            } = event
            {
                if self.compiler.ty.types.as_struct(*ty).is_none()
                    && self.may_be_temporary(*value, *ty, &[], all)
                {
                    next.may_returns.insert(*index);
                }

                for projections in self.storage_fields(*ty, 0) {
                    if self.may_be_temporary(*value, *ty, &projections, all)
                        && let Some(path) = steps(&projections)
                    {
                        next.may_return_fields.insert((*index, path));
                    }
                }
            }
        }
    }
}
