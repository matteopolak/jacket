# Struct layout extensions

`#align` on a whole struct or union.

Extends [Struct layout and data layout](../structs/struct-layout.md).

## Alignment of a type

`#align N` before the body of a struct or union raises the alignment of the whole type and rounds its size up to a multiple of it, so the elements of an array of it are aligned too.

```jai
Vertex :: struct #align 16 {
    x, y, z: float;
}

#assert size_of(Vertex) == 16 && align_of(Vertex) == 16;
#assert size_of([4] Vertex) == 64;

Line :: struct (T: Type, ALIGNMENT: int) #align ALIGNMENT {
    value: T;
}
```

- `N` is a constant power of two of at most 4096, at least as large as the alignment the members need. Anything else is an error.
- `N` can use the struct's parameters.
- It can stand with `#type_info_none` and the other directives of a struct header, in any order.
- With `#no_padding` the size must be a multiple of `N` already.
- `Type_Info_Struct.alignment` holds the alignment. `Code_Struct.alignment` holds it in checked code, and in unchecked code when `N` is a number.
- Locals, globals and members are aligned, and so is `NewArray`.
- Allocators promise 16-byte alignment. For a type that needs more, `New`, dynamic arrays and the standard containers check the pointer they get and assert when it is not aligned. Give them an allocator that aligns that far, such as a `Pool` with its `alignment` set.
- `Handle_Pool` and `Object_Pool` reject such a type at compile time.
