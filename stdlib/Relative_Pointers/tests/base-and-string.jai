// Explicit-base relative pointers in 64-bit storage, and Relative_String values that survive a copy.
#import "Basic";
R :: #import "Relative_Pointers";
O :: #import "internal/containers/offset-slots";

Name :: struct {
    text: R.Relative_String(s32);
    tail: [5] u8;
}

main :: () {
    // A 64-bit slot points 12 bytes before its base address.
    region: [32] u8;
    base := region.data + 16;
    target := region.data + 4;
    slot: s64;

    O.write_slot(s64, *slot, base, target);
    decoded, offset := O.read_slot(cast(s32) size_of(s64), *slot, base);

    print("explicit base offset=% matches=%\n", offset, decoded == target);
    assert(offset == -12 && decoded == target);

    // A slot whose target is its base has offset zero.
    O.write_slot(s64, *slot, base, base);
    decoded, offset = O.read_slot(cast(s32) size_of(s64), *slot, base);
    assert(offset == 0 && decoded == base);

    // A string whose bytes live in the same struct.
    name: Name;
    for byte, index: "hello" name.tail[index] = byte;

    name.text.count = 5;
    O.write_slot(s32, *name.text.data, *name.text.data, name.tail.data);
    view := R.decode(*name.text);

    assert(view == "hello" && view.data == name.tail.data);

    moved := name;

    view = R.decode(*moved.text);
    print("copied string=%  points into copy=%\n", view, view.data == moved.tail.data);
    assert(view == "hello" && view.data == moved.tail.data);
    assert(R.decode(*name.text) == "hello");

    // A zero-length string.
    empty: Name;
    empty.text.count = 0;
    O.write_slot(s32, *empty.text.data, *empty.text.data, empty.tail.data);
    view = R.decode(*empty.text);
    print("empty count=%\n", view.count);
    assert(view.count == 0);
    print("ok\n");
}

// Cites: [@nick-celestin-zizic/joogle, codex_view/src/info.jai:24], [@jblow-stream-2022-01-10-delivering-value-people, 1:47:32]
//= stdout
//| explicit base offset=-12 matches=true
//| copied string=hello  points into copy=true
//| empty count=0
//| ok
