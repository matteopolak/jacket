#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Reads an integer of `Int_Type` (1, 2, 4 or 8 bytes) from the front of `s` and advances `s`.
//
// Bytes are taken in storage order, or reversed when `BIG_ENDIAN` is set, so the default matches the host
// only on little-endian CPUs. Too little input returns zero after a logged error and a failed assertion.
read_front_integer :: ($Int_Type: Type, s: *string, $BIG_ENDIAN := false) -> Int_Type {
    #assert type_info(Int_Type).type == .INTEGER;
    #assert size_of(Int_Type) == 1 || size_of(Int_Type) == 2 || size_of(Int_Type) == 4 || size_of(Int_Type) == 8;
    value: Int_Type;
    width := size_of(Int_Type);

    if s.count < width {
        der_fail("binary integer read exceeds input");
        return value;
    }

    bytes_out := cast(*u8) *value;

    for index: 0..width - 1 {
        #if BIG_ENDIAN bytes_out[index] = s.data[width - index - 1];
        else bytes_out[index] = s.data[index];
    }

    s.data += width;
    s.count -= width;

    return value;
}
