# Bit_Array

## Public declaration inventory

- `Bit_Array :: struct`
- `init_bit_array :: (array: *Bit_Array, count: int)`
- `make_bit_array :: (count: int) -> Bit_Array`
- `deinit :: (using array: *Bit_Array)`
- `set_bit :: (using array: *Bit_Array, i: int)`
- `clear_bit :: (using array: *Bit_Array, i: int)`
- `toggle_bit :: (using array: *Bit_Array, i: int)`
- `set_bit_to :: (using array: *Bit_Array, i: int, value: bool)`
- `clear_all_bits :: (using array: *Bit_Array)`
- `set_all_bits :: (using array: *Bit_Array)`
- `toggle_all_bits :: (using array: *Bit_Array)`
- `for_expansion :: (array: *Bit_Array, body: Code, flags: For_Flags) #expand`
- `only_set :: #bake_arguments only_set_or_unset(target_value = true)`
- `only_unset :: #bake_arguments only_set_or_unset(target_value = false)`

## Public type members

#### `Bit_Array` (struct)

- `count: int` (number of logical bits)
- `allocator: Allocator` (storage allocator; the context allocator is used when unset)

## Behavioral contract and constraints

`init_bit_array` allocates storage for `count` bits through `array.allocator` or, when unset, `context.allocator`. Newly allocated storage is zeroed; calling init twice without deinit leaks/replaces the previous allocation and is unsupported. `make_bit_array` returns the initialized value. `deinit` frees storage with the recorded allocator and leaves the array without storage; it does not promise to clear `count`.

Indexed access and mutation require `0 <= i < count`; the upper bound is asserted, but nonnegativity is not asserted, so negative indexes are invalid input. `set_bit`, `clear_bit`, `toggle_bit`, `set_bit_to`, and `operator []=` modify only the addressed bit. `clear_all_bits`, `set_all_bits` and `toggle_all_bits` apply to all storage; only logical indexes `[0,count)` are observable. Reads and iteration are limited to logical indexes `[0,count)`. Ordinary `for` iteration visits every logical bit in increasing order: `it` is that bit's boolean value and `it_index` is its index. Flags must be zero. `only_set`/`only_unset` visit indexes whose value matches the requested state, yielding the selected boolean as `it` and the original logical index as `it_index`. No resize operation or concurrent-access guarantee is provided.
