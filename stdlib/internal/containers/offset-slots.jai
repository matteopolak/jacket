#import "Basic";

// Self-relative offsets stored in 1, 2, 4 or 8 byte slots.
//
// A slot holds `offset XOR sign bit`, so zero means "no target" and an offset of zero is still storable.

// Reads the slot of `width` bytes at `slot`. Returns the address it leads to, counting the offset from `base`, and the offset. An empty slot gives `null` and 0.
read_slot :: (width: s32, slot: *void, base: *void) -> (target: *void, offset: s64) {
    raw: s64;

    if width == {
        case 1; raw = (cast(*s8) slot).*;
        case 2; raw = (cast(*s16) slot).*;
        case 4; raw = (cast(*s32) slot).*;
        case 8; raw = (cast(*s64) slot).*;
        case; assert(false, "an offset slot is 1, 2, 4 or 8 bytes wide");
    }

    if raw == 0 return null, 0;

    offset := raw ^ sign_bits(width);

    return cast(*void) (cast(s64) base + offset), offset;
}

// Writes the slot of type `Slot` at `slot` so that it leads to `target`, counting the offset from `base`. A `null` target empties the slot.
write_slot :: ($Slot: Type, slot: *void, base: *void, target: *void) {
    if !target {
        (cast(*Slot) slot).* = 0;
        return;
    }

    offset := cast(s64) target - cast(s64) base;

    (cast(*Slot) slot).* = cast,trunc(Slot) (offset ^ sign_bits(cast(s32) size_of(Slot)));
}

#scope_file

// Every bit from the sign bit of a `width` byte slot upwards.
sign_bits :: (width: s32) -> s64 {
    if width == 8 return cast(s64) 0x8000000000000000;
    return -(cast(s64) 1 << (width * 8 - 1));
}
