// A pointer passed for a struct value parameter is dereferenced, for a distinct struct type
// too (ostef/Vk-Engine's `SelectEntity(id)` with `id: *EntityID`).
//
// Ours: jaic's own regression
#import "Basic";

UUID :: struct {
    low: u64;
}

EntityID :: #type,distinct UUID;

select :: (entity: EntityID) -> u64 {
    return (cast(UUID) entity).low;
}

main :: () {
    id: EntityID = cast(EntityID) UUID.{ 7 };
    pointer := *id;

    assert(select(pointer) == 7);
}
