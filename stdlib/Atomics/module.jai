// Lock-free reads and updates of a shared integer, pointer or bool.
//
// - [atomic_add], [atomic_increment] and [atomic_decrement] for counters.
// - [atomic_and], [atomic_or], [atomic_xor] and [atomic_bit_test_and_set] for flag words.
// - [atomic_read], [atomic_write] and [atomic_swap] for plain loads, stores and exchanges.
//
// Targets must be 1, 2, 4 or 8 bytes and naturally aligned. `compare_and_swap` is built into the language.
//
// ```jai
// counter: s64;
// before := atomic_add(*counter, 5);
// assert(before == 0 && counter == 5);
// ```

// Stores `value` in `dest` and returns what was there before.
//
// ```jai
// x := 1;
// old := atomic_swap(*x, 2);
// assert(old == 1 && x == 2);
// ```
// Sources: [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:49:36], [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 4:41:04], [@gufnz/jai, oldModules/File_Async/thread_pool.jai:416]
atomic_swap :: atomic_exchange;

// Returns the value at `pointer`.
//
// ```jai
// x := 7;
// assert(atomic_read(*x) == 7);
// ```
// Sources: [@gufnz/jai, oldModules/File_Async/thread_pool.jai:278], [@0xab3/webrtc-jai, modules/IO/io_uring.jai:110], [@blanktiger/thread_context, pool.jai:87]
atomic_read :: atomic_load;

// Stores `value` at `pointer`.
//
// ```jai
// x := 0;
// atomic_write(*x, 9);
// assert(x == 9);
// ```
// Sources: [@luisthiamnye/butterytaskbar2, main.jai:323], [@rexarx/jecs, src/query/plan.jai:124], [@0xab3/webrtc-jai, modules/IO/io_uring.jai:138]
atomic_write :: atomic_store;

#load "atomics.jai";
