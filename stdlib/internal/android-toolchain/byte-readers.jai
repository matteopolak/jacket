#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Reads an integer of type `Int_Type` (one, two, four or eight bytes) from the front of `s`.
//
// The bytes are little-endian, or big-endian with `BIG_ENDIAN`. Advances `s`. Too little input returns zero
// with a logged error that also fails an assertion. The little-endian read stores bytes in order, so it
// matches the host only on little-endian CPUs.
Tc_read_silly_alias :: ($Int_Type: Type, s: *string, $BIG_ENDIAN := false) -> Int_Type {
    #assert type_info(Int_Type).type == .INTEGER;
    #assert size_of(Int_Type) == 1 || size_of(Int_Type) == 2 || size_of(Int_Type) == 4 || size_of(Int_Type) == 8;
    result: Int_Type;
    count := size_of(Int_Type);

    if s.count < count {
        wire_failure("binary integer read exceeds input");
        return result;
    }

    // Current supported compiler targets have little-endian storage.
    destination := cast(*u8) *result;

    for index: 0..count - 1 {
        #if BIG_ENDIAN destination[index] = s.data[count - index - 1];
        else destination[index] = s.data[index];
    }

    s.data += count;
    s.count -= count;

    return result;
}
