#import "Basic";

// A pointer to a `Pointer_To_Type`, stored in a signed `Storage_Type` (`s8` to `s64`) as its offset from `value`'s own
// address with the sign bit flipped. A stored zero means null. An offset of zero is stored as the sign bit alone, so a
// pointer to its own address can be held. The offset has to fit in `Storage_Type`.
//
// ```jai
// node: struct {
//     pointer: Relative_Pointer(s16, u8);
//     target: u8;
// };
// offset := cast(s64) *node.target - cast(s64) *node.pointer.value;
// node.pointer.value = cast,trunc(s16) (offset ^ -0x8000); // flips the sign bit of an s16
// assert(decode(*node.pointer) == *node.target);
// ```
// Sources: [@jblow-stream-2022-01-10-delivering-value-people, 0:50:02]
Relative_Pointer :: struct(Storage_Type: Type, Pointer_To_Type: Type) {
    value: Storage_Type;
    #assert Storage_Type == s8 || Storage_Type == s16 || Storage_Type == s32 || Storage_Type == s64;
}

// A string stored as a length and a relative pointer to its bytes, each a `Storage_Type`. `data` is encoded as the
// `value` of a `Relative_Pointer` is, counting from `data`'s own address.
// Sources: [@jblow-stream-2022-01-10-delivering-value-people, 1:47:32], [@jblow-2023-05-15-treemap-viewer-part-4, 0:56:14]
Relative_String :: struct(Storage_Type: Type) {
    count: Storage_Type;
    data: Storage_Type;
    #assert Storage_Type == s8 || Storage_Type == s16 || Storage_Type == s32 || Storage_Type == s64;
}

// Returns the pointer a [Relative_Pointer] holds, or null if it is unset.
//
// ```jai
// holder: struct {
//     pointer: Relative_Pointer(s32, u8);
// };
// assert(decode(*holder.pointer) == null); // zero means unset
// ```
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/info.jai:24]
decode :: inline (p: *Relative_Pointer) -> (result: *p.Pointer_To_Type) {
    pointer := Offsets.read_slot(cast(s32) size_of(p.Storage_Type), *p.value, *p.value);
    return cast(*p.Pointer_To_Type) pointer;
}

// Returns the string a [Relative_String] holds.
//
// ```jai
// blob: struct {
//     text: Relative_String(s16);
// };
// blob.text.count = 0;
// assert(decode(*blob.text).count == 0);
// ```
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/info.jai:24]
decode :: (p: *Relative_String) -> string {
    pointer := Offsets.read_slot(cast(s32) size_of(p.Storage_Type), *p.data, *p.data);
    return .{ cast(s64) p.count, cast(*u8) pointer };
}

#scope_file
Offsets :: #import "internal/containers/offset-slots";
