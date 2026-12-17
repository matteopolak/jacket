#import "Basic";
R :: #import "Relative_Pointers";
O :: #import "internal/containers/offset-slots";

Bundle :: struct(Word: Type) {
    pointer: R.Relative_Pointer(Word, u8);
    target: [8] u8;
}

Text_Blob :: struct(Word: Type) {
    text: R.Relative_String(Word);
    bytes: [6] u8;
}

exercise :: ($Word: Type) {
    if type_info(R.Relative_Pointer(Word, u8)).name != "Relative_Pointer" exit(2);
    if type_info(R.Relative_String(Word)).name != "Relative_String" exit(3);

    #assert size_of(R.Relative_Pointer(Word, u8)) == size_of(Word);
    #assert size_of(R.Relative_String(Word)) == 2 * size_of(Word);
    storage: Word;
    bytes: [256] u8;
    base := bytes.data + 128;

    for offset: s64.[-127, -1, 0, 1, 127] {
        target := base + offset;
        O.write_slot(Word, *storage, base, target);
        decoded, reported := O.read_slot(cast(s32) size_of(Word), *storage, base);
        if decoded != target || reported != offset exit(4);
    }

    O.write_slot(Word, *storage, base, null);
    decoded, reported := O.read_slot(cast(s32) size_of(Word), *storage, base);
    if storage != 0 || decoded != null || reported != 0 exit(5);

    O.write_slot(Word, *storage, *storage, *storage);
    decoded, reported = O.read_slot(cast(s32) size_of(Word), *storage, *storage);
    if storage == 0 || decoded != *storage || reported != 0 exit(6);

    decoded, reported = O.read_slot(cast(s32) size_of(Word), *storage, *storage);
    if decoded != *storage exit(7);

    O.write_slot(Word, *storage, *storage, null);
    decoded, reported = O.read_slot(cast(s32) size_of(Word), *storage, *storage);
    if decoded != null exit(8);

    bundle: Bundle(Word);
    bundle.target[7] = 93;
    O.write_slot(type_of(bundle.pointer.value), *bundle.pointer.value, *bundle.pointer.value, bundle.target.data + 7);
    if R.decode(*bundle.pointer) != bundle.target.data + 7 || R.decode(*bundle.pointer).* != 93 exit(9);

    relocated := bundle;
    if R.decode(*relocated.pointer) != relocated.target.data + 7 || R.decode(*relocated.pointer).* != 93 exit(10);
    if R.decode(*relocated.pointer) == R.decode(*bundle.pointer) exit(11);

    O.write_slot(type_of(bundle.pointer.value), *bundle.pointer.value, *bundle.pointer.value, null);
    if R.decode(*bundle.pointer) != null || bundle.pointer.value != 0 exit(12);

    blob: Text_Blob(Word);
    for byte, index: "abcdef" blob.bytes[index] = byte;

    blob.text.count = 3;
    O.write_slot(Word, *blob.text.data, *blob.text.data, blob.bytes.data + 1);
    view := R.decode(*blob.text);
    if view != "bcd" || view.data != blob.bytes.data + 1 exit(13);

    moved := blob;

    view = R.decode(*moved.text);
    if view != "bcd" || view.data != moved.bytes.data + 1 exit(14);

    moved.bytes[2] = 90;
    if view != "bZd" || R.decode(*blob.text) != "bcd" exit(15);
}

main :: () {
    #assert !#exists(R.signed_mask);
    #assert !#exists(R.Impl);
    exercise(s8);
    exercise(s16);
    exercise(s32);
    exercise(s64);
    write_string("ok\n");
}

// Cites: [@nick-celestin-zizic/joogle, codex_view/src/info.jai:24], [@jblow-stream-2022-01-10-delivering-value-people, 0:50:02]
//= stdout
//| ok
