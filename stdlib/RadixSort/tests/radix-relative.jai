#import "Basic";
using R :: #import "RadixSort";
P :: #import "Relative_Pointers";
O :: #import "internal/containers/offset-slots";

main :: () {
    sorter: R.RadixSort;
    values: [5] u64 = .[9, 0, 0xffffffffffffffff, 4, 4];

    R.sort(*sorter, values);
    assert(sorter.valid_ranks && sorter.ranks.count == 5);
    for i: 1..4 assert(values[R.rank(*sorter, i - 1)] <= values[R.rank(*sorter, i)]);

    R.sort(*sorter, cast(*u64) null, 0);
    assert(sorter.valid_ranks && sorter.ranks.count == 0);

    floats: [4] float = .[2, -3, 0, 1];

    R.sort(*sorter, floats);
    assert(R.rank(*sorter, 0) == 1 && R.rank(*sorter, 3) == 0);
    R.free_resources(*sorter);

    Pair :: struct {
        p: P.Relative_Pointer(s32, s64);
        target: s64 = 91;
    }

    pair: Pair;

    O.write_slot(type_of(pair.p.value), *pair.p.value, *pair.p.value, *pair.target);
    assert(P.decode(*pair.p) == *pair.target);
    copy := pair;

    assert(P.decode(*copy.p) == *copy.target && P.decode(*copy.p).* == 91);
    O.write_slot(type_of(pair.p.value), *pair.p.value, *pair.p.value, null);
    assert(P.decode(*pair.p) == null);
    self: P.Relative_Pointer(s64, u8);

    O.write_slot(type_of(self.value), *self.value, *self.value, cast(*u8) *self);
    assert(P.decode(*self) == cast(*u8) *self);
    print("ok\n");
}

// Cites: [@mintoya/open-jai, utils/stress.jai:3174], [@mintoya/open-jai, utils/stress.jai:3171]
//= stdout
//| ok
