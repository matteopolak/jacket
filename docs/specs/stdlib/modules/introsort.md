# IntroSort

## Public declaration inventory

- `intro_sort :: (array: [] $T, f: (T, T) -> $R)`
- `insertion_sort :: (array: [] $T, f: (T, T) -> $R)`

## Behavioral contract and constraints

`intro_sort` sorts the supplied array view in place using the comparison callback; negative/zero/positive results define less/equal/greater ordering. `insertion_sort` exposes the same mutation and comparator contract. Neither returns a separate sorted array, and stable ordering of equal elements is not promised. The callback must be consistent and the array view must describe valid storage. No error result is defined for invalid storage or a contradictory comparator.
