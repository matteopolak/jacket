#import "Basic";
D :: #import "Debug_Info";
Model :: #import "internal/debug-info-model";

#assert Model.Word_Bit_Set.WORD_BITS == 32;
#assert size_of(Model.Word_Bit_Set) == size_of([] u32);

main :: () {
    words := u32.[0x80000001, 0, 0xffffffff, 0x10204080];
    set: Model.Word_Bit_Set = .{ words = words };
    count: u64;

    for i: 0..words.count * 32 - 1 {
        expected := (words[i / 32] & ((cast(u32) 1) << (i % 32))) != 0;
        assert(D.is_set(set, i) == expected);
        if expected count += 1;
    }

    assert(count == 38);
    assert(!D.is_set(set, -1) && !D.is_set(set, 128));
    assert(!D.is_set(set, 0x7fffffffffffffff));
    words[1] = 0xffffffff;
    assert(D.is_set(set, 32) && D.is_set(set, 63));
    empty: Model.Word_Bit_Set;

    assert(!D.is_set(empty, 0));
    print("ok\n");
}
