// Returns the type in `unit` with the given id, or null if there is none.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:34:09], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:23:15]
get_type :: (cu: Dbg_Compilation_Unit, type: u32) -> *Dbg_Debug_Type {
    if cu.types.count < 0 || (cu.types.count > 0 && !cu.types.data) {
        log_error("Debug_Info: invalid DWARF type table\n");
        return null;
    }

    found: *Dbg_Debug_Type;

    for *entry: cu.types {
        if entry.offset != type continue;

        if found {
            log_error("Debug_Info: ambiguous DWARF type offset %\n", type);
            return null;
        }

        found = entry;
    }

    return found;
}

#scope_file
#import "Basic";

#scope_file
#import "internal/debug-info-model";
