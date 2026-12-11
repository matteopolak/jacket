# Distinct types that take other integers: `#from`

`#from` after a `#type,distinct` or `#type,isa` integer type lists the types whose values it takes as its own bits. A value of a listed type goes wherever the distinct type is expected, with no cast and no conversion: the bits are the same, only the type changes.

```jai
GLsizei :: #type,isa s32 #from(s32, u32);

glViewport :: (x: GLint, y: GLint, width: GLsizei, height: GLsizei) #foreign gl_lib;

width: u32 = 800;
height: s32 = 600;
glViewport(0, 0, width, height);   // both are GLsizei as they are
```

Because nothing is converted, the relation holds behind pointers and inside arrays of the same shape: a `*u32` goes where a `*GLsizei` is expected, and a `[] u32` or `[4] u32` where a `[] GLsizei` is. A `u32` of 2^31 or more is a negative `GLsizei`, as a cast of its bits would be; a typed constant keeps its bits the same way.

- The relation goes one way. `#type,isa` lets the distinct type go where its base is expected; `#from` lets the listed types go where the distinct type is expected. A `GLsizei` does not go where a `u32` is expected.
- In overload resolution a listed type ranks after ordinary widening, so an overload that takes the listed type itself wins.
- The base needs listing like any other type: `#type,isa s32 #from(u32)` takes `u32` values and not `s32` ones.
- Each listed type is an integer of the base's size, and the base is an integer. `#from` on a plain `#type` alias is an error (`distinct-from`), because an alias is the same type as its base and the rule would apply to every value of the base.
- A metaprogram that reads the declaration as `Code` sees the `#type` directive without its `#from` list.

`GL` declares `GLsizei` this way: it is `int` in the C headers, and programs written against an unsigned `GLsizei` keep passing `u32` sizes and `*u32` lengths.
