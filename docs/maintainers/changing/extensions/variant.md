# Changing Variant

Notes for changing the code behind [Variant](../../../extensions/variant.md).

- `declare_variant` (`layout.jai`) writes the whole layout with `#insert`, plus `case_type_K` aliases and `case_names` and `case_infos` for printing, equality, freeing and Json.
- Equality and `free_variant` (`reflect.jai`) run code generated for each Variant type at compile time: `variant_equal_code` and `variant_free_code`, plus `value_equal_code` and `value_free_code` for what a case holds. Printing still reads type information, because it takes an `Any`.
- New operation over every case: write a generator like `variant_free_code` (a `switch` on `which` with one `case` per case name) and `#insert #run` it. For an operation that only has `Type_Info`, such as printing, `live_case(info, data)` gives the case index and the payload is at `offset_of_member(info, "payload")`.
- New naming rule or case-list check: `derived_name` and `collect_cases` in `layout.jai`, reporting with `compiler_report`. Names the Variant declares itself are in `RESERVED_NAMES`.
- Tests are in `stdlib/Extensions/Variant/tests/`, with compile errors in `negative/`.
