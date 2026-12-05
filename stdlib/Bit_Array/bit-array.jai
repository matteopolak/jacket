#import "Basic";

// A fixed-length sequence of bits packed into 64-bit words; `count` is the number of bits.
//
// The words live in `slots`, allocated from `allocator` (`context.allocator` when unset) by
// `init_bit_array` or `make_bit_array`, and released by `deinit`. Bits start cleared. Bit `i` is read with
// `bits[i]` and written with `bits[i] = value`; an index outside `0..count-1` fails an assert. The length is
// fixed once made: there is no growing.
//
// When `count` is not a multiple of 64, the unused high bits of the last word are padding. They are not
// reachable through the indexing or iteration, but `set_all_bits` and `toggle_all_bits` change them too, so
// compare `slots` word by word only for lengths that fill whole words.
//
// ```jai
// bits := make_bit_array(10);
// set_bit(*bits, 2);
// bits[5] = true;
// toggle_bit(*bits, 2);
//
// assert(!bits[2] && bits[5]);
//
// set := 0;
// for bits if it set += 1; // `it` is the bit, `it_index` its position
// assert(set == 1);
// deinit(*bits);
// ```
// Sources: [@jblow-stream-2021-03-21-lets-program-video-game-also-snacks, 0:38:43], [@jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private, 0:21:36], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:12:08]
Bit_Array :: struct {
    slots: [] s64;
    count: int;
    allocator: Allocator;
}

// Sets up `array` to hold `count` bits, all cleared, replacing whatever it was. Allocates the words with the array's allocator, taking `context.allocator` if it has none.
//
// Use it on a `Bit_Array` that holds no storage, such as a zeroed one or one after `deinit`; storage it already
// owned would leak. A negative `count` fails an assert.
//
// ```jai
// bits: Bit_Array;
// init_bit_array(*bits, 16);
// assert(bits.count == 16 && !bits[3]);
// deinit(*bits);
// ```
// Sources: [@mimhufford/adventofcode, 2021/16.jai:4], [@rluba/uniform, program.jai:523], [@clorl/chai-8, main.jai:21]
init_bit_array :: (array: *Bit_Array, count: int) {
    assert(count >= 0);
    if !array.allocator.proc array.allocator = context.allocator;

    words := (count + 63) / 64;
    memory := array.allocator.proc(.ALLOCATE, words * 8, 0, null, array.allocator.data);

    assert(memory != null || words == 0);
    memset(memory, 0, words * 8);
    array.slots = .{ words, cast(*s64) memory };
    array.count = count;
}

// A new `Bit_Array` of `count` cleared bits. The caller owns the storage and releases it with `deinit`.
//
// ```jai
// bits := make_bit_array(200);
// assert(bits.count == 200 && !bits[199]);
// deinit(*bits);
// ```
// Sources: [@mimhufford/adventofcode, 2015/18.jai:3], [@tracemyers/ack, mesh/convex.jai:27], [@exercism/jai, exercises/practice/sieve/.meta/example.jai:4]
make_bit_array :: (count: int) -> Bit_Array {
    result: Bit_Array;
    init_bit_array(*result, count);
    return result;
}

// Frees the words and leaves the array empty (`count` is zero). It can be set up again with `init_bit_array`.
//
// ```jai
// bits := make_bit_array(8);
// deinit(*bits);
// assert(bits.count == 0);
// ```
// Sources: [@jblow-stream-2025-02-07-drilling-holes-ocean, 1:14:13], [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:22:53]
deinit :: (array: *Bit_Array) {
    if array.slots.data array.allocator.proc(.FREE, 0, array.slots.count * 8, array.slots.data, array.allocator.data);
    array.slots.data = null;
    array.slots.count = 0;
    array.count = 0;
}

// Sets bit `i`; `bits[i]` reads it back.
//
// ```jai
// bits := make_bit_array(8);
// set_bit(*bits, 3);
// assert(bits[3] && !bits[2]);
// ```
// Sources: [@mimhufford/adventofcode, 2015/18.jai:10], [@rluba/uniform, program.jai:524], [@tracemyers/ack, containers/pool.jai:74]
set_bit :: (array: *Bit_Array, i: int) {
    assert(i >= 0 && i < array.count);
    array.slots[i / 64] |= (cast(s64) 1) << (i % 64);
}

// Clears bit `i`. An index outside `0..count-1` fails an assert.
//
// ```jai
// bits := make_bit_array(4);
// set_bit(*bits, 1);
// clear_bit(*bits, 1);
// assert(!bits[1]);
// deinit(*bits);
// ```
// Sources: [@tracemyers/ack, containers/pool.jai:110], [@mintoya/open-jai, utils/stress.jai:1809]
clear_bit :: (array: *Bit_Array, i: int) {
    assert(i >= 0 && i < array.count);
    array.slots[i / 64] &= ~((cast(s64) 1) << (i % 64));
}

// Flips bit `i`. An index outside `0..count-1` fails an assert.
//
// ```jai
// bits := make_bit_array(4);
// toggle_bit(*bits, 2);
// assert(bits[2]);
// toggle_bit(*bits, 2);
// assert(!bits[2]);
// deinit(*bits);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:1814]
toggle_bit :: (array: *Bit_Array, i: int) {
    assert(i >= 0 && i < array.count);
    array.slots[i / 64] ^= (cast(s64) 1) << (i % 64);
}

// Sets bit `i` when `value` is `true` and clears it otherwise; this is what `bits[i] = value` does.
//
// ```jai
// bits := make_bit_array(4);
// set_bit_to(*bits, 1, true);
// assert(bits[1]);
// set_bit_to(*bits, 1, false);
// assert(!bits[1]);
// deinit(*bits);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:13928], [@clorl/chai-8, main.jai:308]
set_bit_to :: (array: *Bit_Array, i: int, value: bool) {
    if value set_bit(array, i);
    else clear_bit(array, i);
}

// Clears every bit, including the padding bits of the last word.
//
// ```jai
// bits := make_bit_array(70);
// set_all_bits(*bits);
// clear_all_bits(*bits);
// for bits assert(!it);
// deinit(*bits);
// ```
// Sources: [@mimhufford/adventofcode, 2015/18.jai:9], [@rluba/uniform, program.jai:980], [@clorl/chai-8, main.jai:189]
clear_all_bits :: (array: *Bit_Array) {
    memset(array.slots.data, 0, array.slots.count * 8);
}

// Sets every bit, including the padding bits of the last word, so `slots` holds all ones.
//
// ```jai
// bits := make_bit_array(5);
// set_all_bits(*bits);
// for bits assert(it);
// deinit(*bits);
// ```
// Sources: [@jblow-stream-2021-03-24-how-score, 1:57:09], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:55:14], [@exercism/jai, exercises/practice/sieve/.meta/example.jai:5]
set_all_bits :: (array: *Bit_Array) {
    memset(array.slots.data, 255, array.slots.count * 8);
}

// Flips every bit, including the padding bits of the last word.
//
// ```jai
// bits := make_bit_array(3);
// bits[0] = true;
// toggle_all_bits(*bits);
// assert(!bits[0] && bits[1] && bits[2]);
// deinit(*bits);
// ```
// Sources: [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 2:44:00], [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:10:08]
toggle_all_bits :: (array: *Bit_Array) {
    for *word: array.slots word.* = ~word.*;
}

// Lets a `Bit_Array` be used in a `for` loop over all its bits, in order: `it` is the bit and `it_index` its position.
//
// ```jai
// bits := make_bit_array(4);
// bits[2] = true;
// for bits if it assert(it_index == 2);
// deinit(*bits);
// ```
//
// Pointer and reverse loops (`for *`, `for <`) are not supported and fail an assert. See `only_set` and `only_unset` to
// skip the others.
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 0:09:45], [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:35:02], [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:45:58]
for_expansion :: (array: *Bit_Array, body: Code, flags: For_Flags) #expand {
    assert(flags == 0);

    for i: 0..array.count - 1 {
        `it := read_bit(array, i);
        `it_index := i;
        #insert body;
    }
}

// A loop body for visiting just the set bits, used as `for: only_set bits`; `it` is `true` and `it_index` the position.
//
// ```jai
// bits := make_bit_array(8);
// bits[1] = true;
// bits[6] = true;
//
// positions: [..] int;
// for: only_set bits array_add(*positions, it_index);
// assert(positions.count == 2 && positions[1] == 6);
// array_free(positions);
// deinit(*bits);
// ```
// Sources: [@jblow-stream-value, 2:22:13], [@jblow-stream-2019-10-01-compiler-programming-better-error-messages, 4:41:16], [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:11:17]
only_set :: #bake_arguments only_set_or_unset(target_value = true);
// Like `only_set`, but visits the cleared bits.
//
// ```jai
// bits := make_bit_array(4);
// bits[0] = true;
// cleared := 0;
// for: only_unset bits cleared += 1;
// assert(cleared == 3);
// deinit(*bits);
// ```
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 0:09:45], [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:45:58], [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:11:45]
only_unset :: #bake_arguments only_set_or_unset(target_value = false);

// Returns bit `i`. Fails an assert when `i` is out of range.
// Sources: [@mimhufford/adventofcode, 2015/18.jai:11], [@rluba/uniform, program.jai:565], [@clorl/chai-8, main.jai:307]
operator [] :: (array: Bit_Array, i: int) -> bool {
    return read_bit(*array, i);
}

// Sets bit `i` to `value`. Fails an assert when `i` is out of range.
// Sources: [@clorl/chai-8, main.jai:55]
operator []= :: (array: *Bit_Array, i: int, value: bool) {
    set_bit_to(array, i, value);
}

#scope_module

read_bit :: (array: *Bit_Array, i: int) -> bool {
    assert(i >= 0 && i < array.count);
    return (array.slots[i / 64] & ((cast(s64) 1) << (i % 64))) != 0;
}

#scope_file

only_set_or_unset :: (array: *Bit_Array, body: Code, flags: For_Flags, $target_value: bool) #expand {
    assert(flags == 0);

    for i: 0..array.count - 1 {
        value := read_bit(array, i);
        if value == target_value {
            `it := value;
            `it_index := i;
            #insert body;
        }
    }
}
