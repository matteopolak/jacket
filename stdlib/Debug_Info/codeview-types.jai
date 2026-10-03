// Returns the record for `type`, and whether it exists.
//
// Indexes below `0x1000` are builtin types and return a record from a shared table that must not be modified or freed; others index `types` from `0x1000`.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:34:09], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:23:15]
get_type :: (types: [] *Cv_Type_Record, type: Cv_Type_Ref) -> *Cv_Type_Record, success: bool {
    id := cast(u32) type;
    if id < 0x1000 {
        name := cv_builtin_type_for(type);
        if !name.count return null, false;

        free(name);

        return cast(*Cv_Type_Record) *cv_builtin_records[id], true;
    }

    if types.count < 0 || !types.data || id - 0x1000 >= types.count return null, false;

    result := types[id - 0x1000];

    return result, result != null;
}

#scope_module

#import "Basic";

#scope_file
#import "internal/debug-info-model";
