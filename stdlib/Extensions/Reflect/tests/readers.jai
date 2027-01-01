// Ours: the compile-time readers, and the table that is kept as a constant.

#scope_file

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
    scale: Scale;
    names: [] string;
} @On(NUMBER)

Table :: struct {
    name: string; @Positional @Required
}

Settings :: struct {
    volume: float; @Slider(0, 1, step=0.05, names("a","b\n"))
    title: string; @Allocator
    gain: float; @slider(max=2, min=1, scale=LOGARITHMIC)
} @Table("settings")

SLIDERS :: #run Reflect.member_notes(Settings, Slider);

read_table_name :: () -> string {
    table, found := Reflect.struct_note(cast(*Type_Info_Struct) type_info(Settings), Table);
    assert(found);
    return table.name;
}

TABLE_NAME :: #run read_table_name();

#scope_export

note_readers :: () {
    assert(TABLE_NAME == "settings");
    assert(SLIDERS.count == 3);

    volume := SLIDERS[0];

    assert(volume.name == "volume" && volume.found && volume.value.max == 1 && volume.value.step == 0.05);
    assert(volume.value.names.count == 2 && volume.value.names[1] == "b\n");
    assert(!SLIDERS[1].found && SLIDERS[1].value.step == 0.1);
    assert(SLIDERS[2].value.min == 1 && SLIDERS[2].value.scale == .LOGARITHMIC);
} @test
