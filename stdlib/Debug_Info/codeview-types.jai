// Returns the record for `type`, and whether it exists.
//
// Indexes below `0x1000` are builtin types and return a record from a shared table that must not be modified or freed; others index `types` from `0x1000`.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:34:09], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:23:15]
get_type :: (types: [] *Dbg_Codeview_Type, type: Dbg_Type_Id) -> *Dbg_Codeview_Type, success: bool {
    id := cast(u32) type;
    if id < 0x1000 {
        name := Dbg_describe_builtin(type);
        if !name.count return null, false;

        free(name);

        return cast(*Dbg_Codeview_Type) *Dbg_builtin_types[id], true;
    }

    if types.count < 0 || !types.data || id - 0x1000 >= types.count return null, false;

    result := types[id - 0x1000];

    return result, result != null;
}

#scope_module

#import "Basic";

#scope_file
#import "internal/debug-info-model";
