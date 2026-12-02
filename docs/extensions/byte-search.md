# Byte_Search

`Extensions/Byte_Search` is vectorized byte and substring search, the job of `memchr` and `memmem`, built on [SIMD](simd.md). Every search is linear in the text, even with adversarial needles, and returns a position in the whole text or -1. [Regex](regex.md) uses it to skip ahead while matching.

```jai
Byte_Search :: #import "Extensions/Byte_Search";

at := Byte_Search.find(text, #char "\n");
at  = Byte_Search.find_any(text, .[#char ",", #char ";"]);
n  := Byte_Search.count(text, #char "\n");
at  = Byte_Search.find(text, "needle");

finder := Byte_Search.make_finder("needle");      // analyse a needle once
at = Byte_Search.find(*finder, text, start = at + 1);

digits := Byte_Search.make_byte_set(cast([] u8) "0123456789");
at = Byte_Search.find(*digits, text);
```

## How the searches work

- **Byte searches.** One generator (`forward_search` and `backward_search`) takes a mask expression and a scalar test. It ORs four 16-byte chunks per iteration, picks the hitting chunk without branching, then finishes with single chunks and an overlapping reread.
- **`Byte_Set`.** It tests 16 bytes with nibble tables (two lookups and an AND). A set with more than 8 distinct high nibbles falls back to a scalar loop.
- **Substrings.** `make_finder` picks the needle's two rarest bytes (`rarity`), checks both in the vector loop and verifies with `memcmp`. When candidates keep failing it switches to Two-Way, which runs in linear time and constant space.
- **Width.** Byte searches exist as a 16-byte version and a 32-byte version compiled with `#target_features "avx2"`. `dispatch` generates both and the first call picks one with `pick_target` ([choosing code by CPU](simd.md#choosing-code-by-cpu)). `Byte_Set` searches stay 16 bytes wide.

Compile-time calls use the portable 16-byte implementation without probing the CPU, so macros that inspect another CPU target's caller `Code` do not reach that target's feature instructions. Running programs keep normal CPU dispatch.

## Credits

The searches do the job of the [memchr](https://github.com/BurntSushi/memchr) crate (Unlicense OR MIT). The substring fallback is the Two-Way algorithm of Crochemore and Perrin. See [Third-party material](../third-party.md) for every credit in the repository.

## Changing it

- New byte search: add an `#insert #run dispatch(...)` line in `#scope_module` using `forward_search` or `backward_search`, then a one-line public procedure.
- Keep vector loops `no_inline`. Inlined into a big caller, LLVM can degrade them to byte loads.
- The rarity table only needs a rough order (`make_rarity`). The Two-Way switch happens when `misses * 32 > scanned`.
- `tests/variants.jai` and `tests/search.jai` compare against naive loops. Run `PYTHONPATH=tools python3 tools/stdlib/stdlib_runtime.py --filter Byte_Search`.
- Run benchmarks with `jacket bench --path benchmarks/stdlib`. Cases live in `benches/`: setup goes before the `for b` loop, and inputs and results use `black_box`.
