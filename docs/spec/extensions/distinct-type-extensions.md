# Distinct type extensions

`#from`, which lets a distinct integer type take other integers as its own bits.

Extends [Types](../types/types.md).

## `#from`

`#from` after a `#type,distinct` or `#type,isa` integer type lists types whose values it takes: a value of a listed type goes wherever the distinct type is expected, with no cast and no conversion, because only the type changes.

```jai
#import "Basic";

Size :: #type,isa s32 #from(s32, u32);

area :: (width: Size, height: Size) -> int {
    return cast(int) width * height;
}

main :: () {
    width: u32 = 800;
    height: s32 = 600;
    print("%\n", area(width, height));       // both are Size as they are

    counts := u32.[1, 2, 3];
    view: [] Size = counts;                  // the same bits, so no cast
    print("%\n", view);

    big: u32 = 0xffff_fffe;
    negative: Size = big;
    print("%\n", negative);
}
```

```text
480000
[1, 2, 3]
-2
```

Since nothing is converted, the relation holds behind pointers and in arrays of the same shape, so a `*u32` goes where a `*Size` is expected and a `[] u32` or `[4] u32` where a `[] Size` is. A `u32` of 2^31 or more becomes a negative `Size`, as casting its bits would, and a typed constant keeps its bits the same way.

The relation goes one way: `#type,isa` lets the distinct type go where its base is expected and `#from` lets the listed types go where the distinct type is, so a `Size` doesn't go where a `u32` is wanted. In overload resolution a listed type ranks after ordinary widening, so an overload that takes it directly wins, and the base needs listing like any other (`#type,isa s32 #from(u32)` takes `u32` and not `s32`). Listed types are integers of the base's size, the base being an integer, and `#from` on a plain `#type` alias is an error (`distinct-from`), since an alias is its base and the rule would apply to all its values. A metaprogram reading the declaration as `Code` sees the `#type` directive without the `#from` list.

`GL` declares `GLsizei` this way: it's `int` in the C headers, and programs written against an unsigned `GLsizei` keep passing `u32` sizes and `*u32` lengths.
