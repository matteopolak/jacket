# Reflect

`Extensions/Reflect` reads notes into structs. Declare a struct for what a note takes, and the module parses the note, applies the field defaults and reports what is wrong.

```jai
Reflect :: #import "Extensions/Reflect";
#import "Basic";

Scale :: enum {
    LINEAR;
    LOGARITHMIC;
}

Slider :: struct {
    min: float; @Required @Positional
    max: float; @Required @Positional
    step: float = 0.1;
    scale: Scale = .LINEAR;
} @On(NUMBER)

Settings :: struct {
    volume: float; @Slider(0, 1, step=0.05)
    frequency: float; @Slider(20, 20000, scale=LOGARITHMIC)
}

SLIDERS :: #run Reflect.member_notes(Settings, Slider);

main :: () {
    for SLIDERS {
        print("%: % to %, step %, %\n", it.name, it.value.min, it.value.max, it.value.step, it.value.scale);
    }
}
```

```text
volume: 0 to 1, step 0.05, LINEAR
frequency: 20 to 20000, step 0.1, LOGARITHMIC
```

`SLIDERS` is a constant, so the program parses nothing while it runs.

## The note format

A note is `Name` or `Name(arguments)`, on one line. Commas separate the arguments.

| Argument | Meaning |
| --- | --- |
| `value` | fills the next field marked `@Positional` |
| `name=value` | sets a field |
| `name` | sets a `bool` field to true |
| `name(arguments)` | fills a struct, a list or an `enum_flags` field |

A positional value cannot follow a named argument.

The field's type decides how a value is read:

| Field | Written as |
| --- | --- |
| `bool` | `name`, `name=false` |
| integer | `3`, `-3`, `0xff`, `1_000` |
| float | `0.5`, `-2.5e3` |
| `string` | `"text"`, with the escapes of a string literal |
| enum | the member's name, without a dot |
| `enum_flags` | `name(A, B)` |
| `[] T` | `name(1, 2, 3)` |
| struct | `name(arguments)` |
| `Reflect.Number` | any number, kept as written |
| `Reflect.Literal` | any single value; a string is unquoted |

A string is always quoted. This way a bare word can only be a name: a flag, or a member of a positional enum. A note struct where one word can be both is an error.

Names of notes and fields match without regard to case or `_`, so `@Slider`, `@slider` and `@SLIDER` are the same note. This page writes note names in PascalCase and argument names in snake_case. Enum members and strings must match exactly.

## Describing a note

The note is named after its struct. A field's default is the field's default in the struct. Fields of a `using` member count as fields of the struct.

| On a field | Meaning |
| --- | --- |
| `@Required` | the note must set it |
| `@Positional` | a value without a name can set it; a positional list takes every value left |
| `@Range(low, high)` | the number must be in the range |
| `@OneOf(values)` | the value must be one of these |
| `@Alias("name")` | another name for the field |
| `@Excludes("field")` | cannot be given with that field |
| `@Needs("field")` | can only be given with that field |
| `@Example("value")` | shown in error messages |

| On the struct | Meaning |
| --- | --- |
| `@Note("Name")` | the note's name, in place of the struct's |
| `@On(NUMBER, STRING)` | the types of the members it may be written on |
| `@Repeatable` | it may be written more than once; read with `read_notes` |

## Reading notes

| Procedure | Reads | Reports errors |
| --- | --- | --- |
| `read_note(notes, N)`, `read_notes(notes, N)` | note texts | no: `problems` holds them |
| `member_note(owner, member, N)` | one member of a struct | compile error |
| `struct_note(info, N)` | a struct | compile error |
| `member_notes(S, N)` | every member of `S`, for a constant | compile error |
| `declaration_note(declaration, N)` | a declaration in a metaprogram | compile error |

`parse_note(text)` takes a note apart without a struct, and `same_name(a, b)` compares two names as above.

A compile error names the note, the struct and the member:

```text
error: `@Slider` on Settings.volume: unknown field `stp`, did you mean `step`?
```

From type information, the error points at the struct. From a metaprogram, it points at the note. A note whose name is one letter away from the one read, such as `@Slidr`, gets a warning from the procedures that report errors. Other notes are left alone.

A note one letter away from the one `read_note` asks for, such as `Slidr` for `Slider`, is not read; `reading.similar` holds its name, for you to warn about.

## Memory

Lists, strings with escapes, `given` and problems are allocated with `context.allocator`. Read with `,, temp` to keep them in temporary storage. A string with no escape is a slice of the note's text.
