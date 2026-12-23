# Variant

`Extensions/Variant` is a tagged union with named cases, like a Rust enum. You name the cases yourself or list types and let each case take its type's name, and a `void` case has no payload.

```jai
#import "Basic";
#import "Extensions/Variant";

Circle :: struct { radius: float; }
Rect :: struct { width, height: float; }

// Named cases: two cases may share a type.
Contact :: Variant(struct { email: string; phone: string; });
// A type list: the cases are `circle`, `rect` and `s64_`.
Shape :: Variant(Circle, Rect, s64);

describe :: (s: Shape) {
    if #complete s.which == {                   // every tag must be handled
        case .CIRCLE; print("circle %\n", s.circle.radius);
        case .RECT;   print("rect %\n", s.rect.width);
        case .S64;    print("number %\n", s.s64_);
    }
}

main :: () {
    c: Contact;                                 // the first case, zeroed
    print("% ", c.which);
    c.which = .PHONE;
    c.phone = "555-0100";
    print("% %\n", c.which, variant_to_string(c,, temp));

    s := variant(Shape, Circle.{ 2 });          // pick the case by the value's type
    describe(s);
    set(*s, Rect.{ 1, 2 });
    describe(s);
    p := get_pointer(*s, Rect);                 // into the storage, or null
    p.width = 3;
    describe(s);
    print("%\n", get_pointer(*s, Circle) == null);

    Id :: Variant(void, s64, string);           // the zero value is .NONE
    id := variant(Id);
    print("% ", id.which);
    set(*id, copy_string("abc"));
    print("% %\n", id.which, variant_to_string(id,, temp));
    free_variant(*id);
    print("% %\n", id.which, size_of(Variant(u8)));
}
```

```text
EMAIL PHONE 555-0100
circle 2
rect 1
rect 3
true
NONE STRING abc
NONE 2
```

## Cases

In the named form the case names are the struct's field names. In a type list the name is the type's in snake_case (`HttpServer` and `HTTP_Server` become `http_server`, `*Node` becomes `node`), built-in types getting a trailing `_` (`s64_`, `string_`) because `s64: s64` isn't allowed, and unnamed types such as arrays and procedures, or two cases with one name, are compile errors that suggest the named form. `Which` is an `enum u8`, or `u16` past 255 cases, with an UPPER_CASE tag per case numbered from 0 in order.

Read and write cases as fields, checking `which` first. `variant`, `set` and `get_pointer` choose the case by type instead, which is a compile error for a type two cases share, so set `which` and the field yourself there. `set` doesn't free the old case, and `free_variant` frees what the live case owns and goes back to the first, so only put allocator-owned payloads there: the literal `"abc"` had to be copied above.

A Variant that wasn't set holds case 0 with every payload byte zero, even if that case's type has other defaults (`Variant(Rect, s64)` with `Rect.width := 5` starts at 0), as do `free_variant` and `v = .{}`. For a "nothing" state make the first case `void`, which has no storage: in a type list it's named `none`, so a list holds one, and in the named form any `void` field is one; `variant(V)` and `set(*v)` select it when there is exactly one, it prints as its name and two Variants on the same `void` case are equal.

## Printing, layout and recursion

`use_variant_printing()` installs a struct printer so `print("%", v)` writes the payload, `variant_to_string(v)` does that without installing anything, `print("%", v.which)` writes the tag and Json encodes variants by case name ([json](json.md#variants)). A variant can contain itself only through a pointer that passes through a named struct:

```jai fragment
Tree :: Variant(Leaf, Branch);
Branch :: struct { children: [..] *Tree; }
```

The layout is `which: Which` then an anonymous union of one field per case and `payload: [N] u8`, sized and aligned for the largest and strictest case, so a Variant of small cases is small (`Variant(u8)` is 2 bytes). The payload comes first in the union and the case fields are declared `= ---`, so no case's initializer runs.
