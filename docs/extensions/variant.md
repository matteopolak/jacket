# Variant

`Extensions/Variant` is a tagged union with named cases, like a Rust enum. Name the cases yourself, or list types and let each case be named after its type. A `void` case is the case with no payload.

```jai
#import "Extensions/Variant";

// Named cases: two cases may share a type.
Contact :: Variant(struct { email: string; phone: string; });

// A type list: the cases are `circle`, `rect` and `s64_`.
Shape :: Variant(Circle, Rect, s64);

c: Contact;                             // the first case, zeroed: c.which == .EMAIL
c.which = .PHONE;
c.phone = "555-0100";

s := variant(Shape, Circle.{ 2 });      // pick the case by the value's type
set(*s, Rect.{ 1, 2 });

if #complete s.which == {               // every tag must be handled
    case .CIRCLE; print("circle %\n", s.circle.radius);
    case .RECT;   print("rect %\n", s.rect.width);
    case .S64;    print("number %\n", s.s64_);
}

if s.which == .RECT print("%\n", s.rect.width);
p := get_pointer(*s, Rect);             // pointer into the storage, or null
free_variant(*s);                       // frees what the live case owns; back to the first case

// "Nothing" is a void case: `none` in a type list, any name in the named form.
Id :: Variant(void, s64, string);       // zero value: .NONE
Reply :: Variant(struct { none: void; error: string; });
id := variant(Id);                      // the void case
set(*id, "abc");
set(*id);                               // back to the void case
```

## Case names

- In the named form, the case names are the struct's field names.
- In a type list, the name is the type's name in snake_case. `HttpServer` and `HTTP_Server` become `http_server`, and `*Node` becomes `node`.
- Built-in types get a trailing `_`, as in `s64_` and `string_`, because `s64: s64` is not allowed.
- Types without a name, such as arrays and procedures, and two cases with one name are compile errors. The error suggests the named form.

`Which` is an `enum u8`, or `u16` past 255 cases, with one UPPER_CASE tag per case. Tags are numbered from 0 in case order.

## Reading and writing cases

Read and write cases as fields, checking `which` first. `variant`, `set` and `get_pointer` pick the case by type instead. A type that two cases share is a compile error there, so set `which` and the field yourself.

`set` does not free the old case. `free_variant` frees what the live case owns, so only put payloads there that came from the allocator.

## The zero value and `void` cases

A Variant that was not set holds case 0 with every payload byte zero. This holds even when that case's type has other defaults. `Variant(Rect, s64)` with `Rect.width := 5` starts with `width` 0. `free_variant` and `v = .{}` give the same value.

To have a "nothing" state, make the first case `void`.

A `void` case has no payload and no storage.

- In a type list it is named `none` (tag `.NONE`), so a list holds one.
- In the named form, any `void` field is one.
- `variant(V)` and `set(*v)` select it. They need exactly one `void` case. With several, set `which` yourself.
- It prints as its name, and two Variants on the same `void` case are equal.

## Printing, equality and Json

- `use_variant_printing()` installs a struct printer, so `print("%", v)` writes the payload. A `void` case prints as its name.
- `variant_to_string(v)` prints without installing anything.
- `print("%", v.which)` prints the tag.
- Json encodes variants by case name. See [json](json.md#variants).

## Recursive variants

A variant can contain itself only through a pointer that passes through a named struct:

```jai
Tree :: Variant(Leaf, Branch);
Branch :: struct { children: [..] *Tree; }
```

## Layout

The layout is `which: Which`, then an anonymous union of one field per case and `payload: [N] u8`. The union is sized and aligned for the largest and strictest case. A Variant of small cases is small: `Variant(u8)` is 2 bytes.

The payload comes first in the union and the case fields are declared `= ---`, so no case's initializer runs.

## Changing it

- `declare_variant` (`layout.jai`) writes the whole layout with `#insert`. It also writes `case_type_K` aliases, and `case_names` and `case_infos` for printing, equality, freeing and Json.
- Equality and `free_variant` (`reflect.jai`) run code generated for each Variant type at compile time: `variant_equal_code` and `variant_free_code`, plus `value_equal_code` and `value_free_code` for what a case holds. Printing still reads type information, because it takes an `Any`.
- New operation over every case: write a generator like `variant_free_code`, which is a `switch` on `which` with one `case` per case name, and `#insert #run` it. For an operation that only has `Type_Info`, such as printing, `live_case(info, data)` gives the case index. The payload is at `offset_of_member(info, "payload")`.
- New naming rule or case-list check: `derived_name` and `collect_cases` in `layout.jai`, reporting with `compiler_report`. Names the Variant declares itself are in `RESERVED_NAMES`.
- Tests are in `stdlib/Extensions/Variant/tests/`, with compile errors in `negative/`.
