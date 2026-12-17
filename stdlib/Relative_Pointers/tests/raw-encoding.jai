// Stored values of 8-bit relative pointers (sign bit flipped) and a block of pointers copied to a new address.
#import "Basic";
R :: #import "Relative_Pointers";
O :: #import "internal/containers/offset-slots";

Frame8 :: struct {
    target: R.Relative_Pointer(s8, u8);
    data: [8] u8;
}

Back8 :: struct {
    data: [8] u8;
    target: R.Relative_Pointer(s8, u8);
}

Ref16 :: struct {
    target: R.Relative_Pointer(s16, s32);
}

Block :: struct {
    refs: [4] Ref16;
    values: [4] s32;
}

main :: () {
    // The target sits 4 bytes after the pointer: stored as 4 XOR 0x80.
    frame: Frame8;

    O.write_slot(type_of(frame.target.value), *frame.target.value, *frame.target.value, *frame.data[3]);
    print("forward raw=% decoded_offset=%\n", cast(s64) frame.target.value, cast(s64) (cast(*u8) R.decode(*frame.target) - cast(*u8) *frame.target));
    assert(frame.target.value == -124);
    assert(R.decode(*frame.target) == *frame.data[3]);

    // A target at the pointer's own address: stored as 0 XOR 0x80.
    O.write_slot(s8, *frame.target.value, *frame.target.value, *frame.target.value);
    print("self raw=%\n", cast(s64) frame.target.value);
    assert(frame.target.value == -128);

    // A null target: stored as 0.
    O.write_slot(type_of(frame.target.value), *frame.target.value, *frame.target.value, null);
    print("null raw=%\n", cast(s64) frame.target.value);
    assert(frame.target.value == 0 && R.decode(*frame.target) == null);

    // A target 6 bytes before the pointer: -6 XOR 0x80 is 0x7A.
    back: Back8;

    O.write_slot(type_of(back.target.value), *back.target.value, *back.target.value, *back.data[2]);
    print("backward raw=% decoded=%\n", cast(s64) back.target.value, R.decode(*back.target) == *back.data[2]);
    assert(back.target.value == 122);
    assert(R.decode(*back.target) == *back.data[2]);

    // Pointers into a block still resolve after the block is copied; the copy's pointers point into the copy.
    block: Block;
    for 0..3 block.values[it] = cast(s32) (10 * (it + 1));
    for 0..2 O.write_slot(type_of(block.refs[it].target.value), *block.refs[it].target.value, *block.refs[it].target.value, *block.values[it]);

    O.write_slot(type_of(block.refs[3].target.value), *block.refs[3].target.value, *block.refs[3].target.value, null);

    moved := block;
    moved.values[0] = 99;

    for 0..2 {
        original := R.decode(*block.refs[it].target);
        copied := R.decode(*moved.refs[it].target);

        assert(original != copied);
        assert(original == *block.values[it] && copied == *moved.values[it]);
        print("ref % original=% copied=%\n", it, original.*, copied.*);
    }

    assert(R.decode(*moved.refs[3].target) == null);
    assert(block.values[0] == 10 && moved.values[0] == 99);
    print("ok\n");
}

// Cites: [@nick-celestin-zizic/joogle, codex_view/src/info.jai:24], [@jblow-stream-2022-01-10-delivering-value-people, 0:50:02]
//= stdout
//| forward raw=-124 decoded_offset=4
//| self raw=-128
//| null raw=0
//| backward raw=122 decoded=true
//| ref 0 original=10 copied=99
//| ref 1 original=20 copied=20
//| ref 2 original=30 copied=30
//| ok
