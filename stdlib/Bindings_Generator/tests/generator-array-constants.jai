// test: only(.LINUX,.MACOS)
// A constant array of a header keeps its values, each at the place C gives it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

CONSTANTS :: #string END
LIST: [3] s32 : .[1, 2, 3];
PARTIAL: [4] s32 : .[1, 2, 0, 0];
PLACED: [5] s32 : .[1, 0, 0, 7, 8];
WORDS: [2] u32 : .[cast(u32) (4294967295), 3];
BYTES: [2] u8 : .[255, 2];
REALS: [2] float32 : .[1.5, -(2.0)];
TEXT: [3] u8 : .[104, 105, 0];
NAMES: [2] *u8 : .["a", "b"];
NONE: [3] *s32 : .[null, null, null];
HUES: [2] Hue : .[Hue.BLUE, Hue.RED];
PAIRS: [2] Pair : .[.{1, 2}, .{3, 4}];
GRID: [2] [2] s32 : .[.[1, 2], .[3, 4]];
ROW: Row : .{values = .[0, 4, 0, 0]};
SWITCHES: [3] bool : .[true, false, false];
SHADES: [3] Hue : .[Hue.BLUE, cast(Hue) (0), cast(Hue) (0)];
PANEL: Panel : .{.[true, false], cast(Hue) (0), .[1, 0]};
END

Pair :: struct {
    x: s32;
    y: float32;
}

Row :: struct {
    values: [4] s32;
}

Hue :: enum u32 {
    RED;
    BLUE;
}

Panel :: struct {
    lit: [2] bool;
    hue: Hue;
    rows: [2] s32;
}

#insert CONSTANTS;

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-array-constants.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.strip_flags = 0;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    lines := split(CONSTANTS, "\n");

    defer array_free(lines);
    for lines if it assert(contains(text, it), "the output lacks: %", it);

    assert(!contains(text, "RANGE"), "an initializer that cannot be written is not replaced by zeros");
    assert(contains(text, "changing: [2] s32;") && contains(text, "outside: [2] s32;"), "a variable has no constant value");
    assert(SWITCHES[0] && !SWITCHES[1] && SHADES[1] == .RED && PANEL.lit[0]);
    assert(PLACED[3] == 7 && GRID[1][0] == 3 && ROW.values[1] == 4 && NAMES[1][0] == #char "b");
}

// Ours: the generator's output for constant arrays
//= exit 0
