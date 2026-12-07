// Extra members for the records that Bindings_Generator writes.
//
// A header sometimes lacks a member that public code uses. Listing it here makes the generator add it to the record,
// laid over a member the record already has, so both read and write the same bytes. `generate_bindings` reads the list
// when it runs; the other options are not involved.
//
// ```jai,skip_on(wasm)
// array_add(*member_overlays, .{ record = "_OVERLAPPED", member = "Offset64", type = "u64", over = "Offset" });
// assert(member_overlays.count == 1);
// clear_member_overlays();
// ```

// One member to add: `member`, of the integer type `type` (`u8` to `u64` or `s8` to `s64`), in the record named
// `record` in the header, laid over the member `over` of that record. `over` is searched through the record's
// anonymous unions and structs, and the new member is added next to it, so it starts at the same byte.
//
// The generator stops with a message naming the entry when the record or `over` does not exist, when the record
// already has a member of that name, or when the type would reach past the end of the struct or union that holds `over`.
Member_Overlay :: struct {
    record: string;
    member: string;
    type: string;
    over: string;
}

// The members `generate_bindings` adds. The generator does not free the strings.
member_overlays: [..] Member_Overlay;

// Empties `member_overlays`.
//
// ```jai,skip_on(wasm)
// array_add(*member_overlays, .{ record = "R", member = "m", type = "u8", over = "n" });
// clear_member_overlays();
// assert(member_overlays.count == 0);
// ```
clear_member_overlays :: () {
    array_reset(*member_overlays);
}

#import "Basic";
