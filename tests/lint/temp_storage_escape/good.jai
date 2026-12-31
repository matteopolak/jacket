#import "Basic";
#import "String";

Entry :: struct {
    name: string;
}

current_label: string;
registry: [..] string;

set_label :: (id: int) {
    // Copied out of temporary storage first.
    current_label = copy_string(tprint("item %", id));
}

rename :: (entry: *Entry, id: int) {
    entry.name = sprint("entry %", id);
}

register :: (id: int) {
    array_add(*registry, copy_string(tprint("id %", id)));
}

local_only :: (id: int) -> int {
    // A member of a local struct lives no longer than the procedure.
    entry: Entry;
    entry.name = tprint("entry %", id);

    text := tprint("<%>", id);

    return entry.name.count + text.count;
}

// The note tells callers the result is temporary.
describe :: (id: int) -> string {
    return tprint("<%>", id);
} @TempAllocates

owned :: (id: int) -> string {
    return sprint("<%>", id);
}

Check :: struct {
    status: int;
    detail: string;
}

begin :: (check: *Check) -> bool {
    check.status = 1;

    return true;
}

// A returned struct keeps its temporary member for the caller, whichever way out is taken.
checked :: (id: int) -> Check {
    check: Check;

    if !begin(*check)
        return check;

    detail := describe(id);

    check.detail = detail;

    return check;
}

first_check :: (id: int) -> bool, Check {
    return id > 0, .{ status = id };
}

// So does one that is changed after a call returned it.
rechecked :: (id: int) -> bool, Check {
    ok, check := first_check(id);

    if !ok {
        check.detail = describe(id);

        return false, check;
    }

    return true, check;
}

main :: () {
    entry: Entry;

    set_label(1);
    rename(*entry, 2);
    register(3);
    ok, check := rechecked(8);

    print("% % % % % % % % %\n", current_label, entry.name, registry.count, describe(4), owned(5), local_only(6), checked(7), ok, check);
}
