// The bit layout of a Windows console attribute word and the hooks the color stack reads and writes it through.

// The bits that hold the foreground color.
FOREGROUND_COLOR_BITS :: 0x000f;

// The bits that hold the background color.
BACKGROUND_COLOR_BITS :: 0x00f0;

// Set for a bright foreground.
FOREGROUND_INTENSE_BIT :: 0x0008;

// Set for a bright background.
BACKGROUND_INTENSE_BIT :: 0x0080;

// Set to underline the text.
UNDERLINE_BIT :: 0x8000;

// Where the attribute word of a stream comes from and goes to. `query` returns the current attributes and whether the stream is a
// console at all; `apply` sets them. A stream redirected to a file is left alone.
Console_Hooks :: struct {
    query: (to_standard_error: bool) -> (u16, bool);
    apply: (to_standard_error: bool, attributes: u16);
}
