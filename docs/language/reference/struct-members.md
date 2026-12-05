# Struct members and access

Members, fields, member access and dereferencing struct pointers.

## Fields

### Declaration syntax

A struct field declaration places a colon between the field's name and its type. [@andreherman-2026-11-29-space-invaders-from-scratch-jai-part, 0:16:00]

```jai
position: Vector2
```

A field's placement can be specified with `place`. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 5:28:37]

```jai
place mi;
```

The fields of a struct can be iterated over. [@jblow-stream-2021-08-26-juicing-2, 4:07:58]

## Layout and construction

Memory layout follows the declaration order of a struct's members. [@jblow-stream-2019-09-04-compiler-restructuration, 0:15:03] Members of `Context` are sorted alphabetically, with `base` placed first. [@jblow-stream-2022-11-01-delivering-value-people, 0:50:34]

Construction visits members in the sequence they are written inside the struct. [@jblow-2017-07-10-q-constructors-destructors, 0:18:30]

Deprecated members stay in the struct and add to its runtime size. [@jblow-stream-2019-09-04-game-development-do-list-infinity-minus-yzdqge3bg08, 2:28:01] Code that depends on a struct's memory layout may break when unused fields are removed. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 8:40:08]

## Default values and assignments

A struct member can have a default value. [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 3:54:48] A default is given with `:=` in the member's declaration, as in the example below. [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04]

```jai
first_move := true;
```

Assignment statements can appear in a struct body, where assignments to members are ordinarily run as code and can override a member's default value. [@jblow-stream-2019-01-29-compiler-programming-6, 1:09:26] [@jblow-stream-2019-09-04-compiler-big-structural-changes, 0:24:01]

## Constant members

A constant member occupies no space in a struct instance and is kept in global storage instead. [@jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws, 1:41:25] [@jblow-2016-03-17-demo-structs-parameters, 0:53:11]

A struct whose members are all `const` raises no error. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 0:53:54]

## Member access

The dot operator reaches a member whether the value being accessed is a pointer or a plain object. [@the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real, 1:23:26]

Members may also be addressed by index. [@x-2019-11-04-1191276319297830913] In `s.a[b]`, the subscript applies to the member `a` of `s`. [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 0:55:35]

A member access on an array with `.` is resolved as if the array were a struct with a matching layout. [@jblow-2015-04-23-array-data-pointers-cast-syntax-change, 0:06:48] An array's `count` member is a signed 64-bit integer. [@jblow-2015-04-23-array-data-pointers-cast-syntax-change, 0:13:40]

### Using at top level

A struct declared with `using` at top level makes its members top-level names that procedures can read as globals. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:13:30]

## Pointers

A pointer to a struct is dereferenced automatically. [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:22:06] A struct can hold a pointer to another struct whose definition is not yet complete, so two structs may refer to each other. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:37:46]

A procedure is not compiled until each struct that its pointers point to has a known definition. [@jblow-2017-02-04-livestream-compiler-debugging, 0:22:06] A member access is held back until the definition of its struct has been resolved. [@jblow-2017-06-05-q-temporary-storage-expandable-context, 0:11:20]

## Zero-size members

Members whose size is zero, such as `void` or `[0]` arrays, may occupy no memory. [@x-2026-08-13-2087703915341176917]

## Errors

Accessing a member that the type does not define is reported by the compiler as an error. [@jblow-2023-05-15-treemap-viewer-part-3, 0:01:41] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:10:02] [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 2:30:38]

Using a struct whose member shares a name with an existing member is a compile-time error. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks, 0:21:54]

A non-constant member cannot be used without an instance of its struct, and the compiler rejects such use. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:17:11]
