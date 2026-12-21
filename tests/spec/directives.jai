// Spec conformance: docs/spec/compile-time/directives.md
#import "Basic";
#import "Compiler";

// Alignment: #align on a struct member aligns it, measured from the start of the struct.
Aligned :: struct {
    a: u8;
    b: u8 #align 16;
    c: u8;
}

// The largest alignment #align accepts is 4096.
Page_Aligned :: struct {
    a: u8 #align 4096;
}

// Assertions: a true condition passes, with or without a message, and an assertion can sit
// inside a struct.
#assert size_of(u32) == 4;
#assert size_of(u32) == 4 "u32 is four bytes";
#assert(size_of(u16) == 2);
#assert(size_of(u16) == 2, "u16 is two bytes");
#assert(size_of(u16) == 2, message = "u16 is two bytes");

Checked :: struct(T: Type) {
    #assert size_of(T) == 4 || size_of(T) == 8 "T must be four or eight bytes";
    value: T;
}

// A condition can compare the type of a value against a type written with #type.
aligned_pointer: *Aligned;
#assert type_of(aligned_pointer) == #type *Aligned;

// Compile-time checks: #compile_time separates compile-time execution from runtime.
compile_time_result :: () -> bool {
    return #compile_time;
}

AT_COMPILE_TIME :: #run compile_time_result();

// Export: #program_export marks a procedure for export from the program.
exported_double :: (x: s32) -> s32 #program_export {
    return x * 2;
}

// #as and #overlay.
Entity :: struct {
    id: int = 7;
}

Player :: struct {
    #as using entity: Entity;
    name: string;
}

Npc :: struct {
    name: string;
    using entity: Entity;
}

Overlaid :: struct {
    whole: u32;
    #overlay(whole) low: u16;
}

// Enum completeness.
Platform :: enum {
    WINDOWS;
    LINUX;
    MACOS;
}

platform_code :: (p: Platform) -> int {
    if #complete p == {
        case .WINDOWS; return 1;
        case .LINUX; return 2;
        case .MACOS; return 3;
    }

    return 0;
}

// no_reset: data placed in a segment that is not cleared.
kept: int #no_reset = 9;

// Notes: an @ followed by text, on any declaration; they have no effect by themselves.
Noted :: struct @Whatever @"free text" {
    a: int; @Unknown
    b: int; @First @Second
}

// Note syntax: the text ends at whitespace, a bracket group runs to its closing bracket spaces
// included, and `,` is part of the text.
Note_Syntax :: struct {
    a: int; @note(hello world)
    b: int; @Slider,0,1,1
    c: int; @first @second(x y) @third[1 2]
    d: int;
}

// A note can end a parameter list: the `)` closes no bracket the note opened.
hidden_note :: (x: int @hidden) -> int {
    return x;
}

Plain :: struct {
    a: int;
    b: int;
}

noted_add :: (x: int, y: int) -> int {
    return x + y;
} @SomeNote

Wave :: struct {
    wave_dir: [3] float; @NoSerialize
    speed: float;
}

PROGRAM :: #string JAI
Box :: struct @Boxed { v: int; }
main :: () {}
JAI

// The compiler hands struct notes to a metaprogram as the notes of its Code_Struct.
#run {
    w := compiler_create_workspace("notes");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(PROGRAM, w);
    struct_ok := false;

    while true {
        message := compiler_wait_for_message();
        if message.kind == .TYPECHECKED {
            checked := cast(*Message_Typechecked) message;
            for checked.declarations {
                e := it.expression.expression;
                if !e continue;

                if it.expression.name == "Box" && e.kind == .STRUCT {
                    notes := (cast(*Code_Struct) e).notes;
                    struct_ok = notes.count == 1 && notes[0].text == "Boxed";
                }
            }
        }

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
    assert(struct_ok, "Code_Struct.notes");
}

main :: () {
    a: Aligned;

    assert((cast(u64) *a.b) % 16 == 0);
    assert(size_of(Aligned) % 16 == 0);

    c32: Checked(s32);
    c64: Checked(s64);

    assert(c32.value == 0 && c64.value == 0);

    assert(AT_COMPILE_TIME);
    assert(!#compile_time);

    if !#compile_time {
        assert(AT_COMPILE_TIME);
    } else {
        assert(false);
    }

    // #char is a numeric literal fixed by its context.
    assert(#char "A" == 65);
    byte: u8 = #char "z";

    assert(byte == 122);
    wide: s64 = #char "0";

    assert(wide == 48);

    assert(exported_double(21) == 42);

    // #as lets the containing struct convert to the member's type, as `using` does.
    p: Player;
    npc: Npc;

    take_entity :: (e: Entity) -> int {
        return e.id;
    }

    assert(take_entity(p) == 7 && p.id == 7 && take_entity(npc) == 7);

    // #overlay places the field at the start of the named field.
    o: Overlaid;
    o.whole = 0x1234_5678;
    assert(o.low == 0x5678 && size_of(Overlaid) == 4);

    assert(platform_code(.WINDOWS) == 1 && platform_code(.LINUX) == 2 && platform_code(.MACOS) == 3);

    assert(kept == 9);

    // Notes take no space and add no members; they are strings in the type information.
    n := Noted.{ 1, 2 };

    assert(n.a + n.b == 3);
    assert(size_of(Noted) == size_of(Plain));
    assert(type_info(Noted).members.count == 2);
    assert(noted_add(2, 3) == 5);

    info := type_info(Noted);

    assert(info.notes.count == 2 && info.notes[0] == "Whatever" && info.notes[1] == "free text");
    assert(info.members[0].notes.count == 1 && info.members[0].notes[0] == "Unknown");
    assert(info.members[1].notes.count == 2 && info.members[1].notes[1] == "Second");

    // Note text and groups.
    syntax := type_info(Note_Syntax);

    assert(syntax.members[0].notes.count == 1 && syntax.members[0].notes[0] == "note(hello world)");
    assert(syntax.members[1].notes.count == 1 && syntax.members[1].notes[0] == "Slider,0,1,1");
    assert(syntax.members[2].notes.count == 3 && syntax.members[2].notes[1] == "second(x y)" && syntax.members[2].notes[2] == "third[1 2]");
    assert(syntax.members[3].notes.count == 0);
    assert(hidden_note(4) == 4);
    assert(size_of(Page_Aligned) == 4096);

    wave := type_info(Wave);
    has_skip := false;

    for wave.members {
        for note: it.notes if note == "NoSerialize" assert(it.name == "wave_dir");
    }

    for wave.members[0].notes if it == "NoSerialize" has_skip = true;

    assert(has_skip && wave.members[1].notes.count == 0);

    // An empty statement is a statement.
    answer := true;
    reached := 0;

    if answer;

    reached += 1;
    ;; // jailint: allow(unnecessary_semicolon)
    if !answer;
    else reached += 1;

    assert(reached == 2);
}

// test.interpreter_only: true
