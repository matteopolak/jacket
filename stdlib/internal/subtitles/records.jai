// One line of a section: something a character says, or a stage direction.
Dialogue_Line :: struct {
    type: enum u8 {
        UNINITIALIZED :: 0;
        SPOKEN :: 1;
        DIRECTION :: 2;
    }
    text: string;
}

// A named cue (an animation or sound, say) with an optional parameter, tied to an instant or to
// explicit start and end times. A time of -1 is unset.
Cue :: struct {
    name: string;
    parameter: string;
    instant_index: s32;
    time_begin: float64 = -1;
    time_end: float64 = -1;
}

// A moment of dialogue: one speaker, the lines they say, and when (-1 when untimed). A speaker of
// `_` in the source reads back as an empty `speaker`.
Utterance :: struct {
    lines: [..] Dialogue_Line;
    speaker: string;
    time: float64 = -1;
}

// A named scene or conversation: its instants and events in order.
Scene :: struct {
    name: string;
    embed: string;
    instants: [..] Utterance;
    events: [..] Cue;
    flags: enum_flags u32 {
        FINALIZED :: 1;
    }
}
