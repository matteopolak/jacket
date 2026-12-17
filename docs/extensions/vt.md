# VT byte parser

`Extensions/Vt` parses a terminal byte stream. It performs no I/O and keeps no screen. `examples/term/vt` consumes its actions and owns the terminal grid, modes, attributes and replies. The runtime depends only on `Basic`, with no OS, terminal, allocator or external library requirement.

```jai
#import "Basic";
#import "Extensions/Vt";

on_action :: (data: *void, action: Vt_Action) {
    if action.kind == .PRINT print("codepoint: %\n", action.code);
}

main :: () {
    parser: Vt_Parser;
    error := vt_feed(*parser, "hello\x1b[31m", on_action);
    assert(error.kind == .NONE);
    vt_finish(*parser, on_action);
}
```

## Feeding the parser

`vt_feed` accepts arbitrary chunks, including splits inside UTF-8 and escape sequences. It consumes the full input and returns the first error in that call. Call `vt_finish` at the end of the stream. It replaces an incomplete UTF-8 tail, unhooks an active DCS, discards unfinished headers and OSC (an unterminated OSC is not dispatched), and resets the parser, keeping options and the absolute byte offset.

Action slices borrow parser storage and expire when the callback returns, so copy anything you keep. Do not reenter or mutate the parser from its callback.

Set options before a stream begins and keep them unchanged until `vt_finish`. A parser owns only inline storage: nothing to free and no output queue that can grow. Callbacks must bound their own retained output.

## Actions

Callbacks receive `PRINT`, `EXECUTE`, `CSI_DISPATCH`, `ESC_DISPATCH`, `OSC_DISPATCH`, `DCS_HOOK`, `DCS_PUT` or `DCS_UNHOOK`. `code` holds a Unicode codepoint for print, a byte for execute and put, and the final byte for a dispatch or hook.

CSI and DCS carry a flat `params` view. A parameter with `subparam = true` follows a colon; otherwise it begins a semicolon group. Empty numeric fields are zero, and an absent parameter list is one zero. Intermediates are separate bytes.

For `CSI ?38:2::255;1m`, the values are `38, 2, 0, 255, 1`, with flags `false, true, true, true, false`. `private_marker` is `?`.

OSC fields split on semicolons, preserving empty fields. An empty OSC has one empty field.

## States and control bytes

The parser implements these states: ground, escape, escape intermediate, CSI (entry, param, intermediate, ignore), DCS (entry, param, intermediate, passthrough, ignore), OSC string, and SOS, PM and APC strings (payloads discarded).

Control bytes behave as follows:

- CAN and SUB cancel a sequence and emit `EXECUTE`.
- ESC interrupts a sequence and starts another escape. Leaving DCS emits `DCS_UNHOOK`.
- BEL terminates OSC. ESC dispatches the accumulated OSC and enters escape state, so a following backslash produces an `ESC_DISPATCH` for ST.
- C0 bytes execute in ground, escape and CSI states. Inside OSC and DCS headers, C0 bytes other than terminators and cancellation are discarded; DCS passthrough emits them as `DCS_PUT`.
- DEL is ignored except inside OSC.

## UTF-8

Ground state decodes UTF-8 across calls.

- A completed overlong sequence, surrogate or out-of-range codepoint produces one U+FFFD.
- An interrupted partial sequence produces U+FFFD before the interrupting byte is processed.
- Stray invalid bytes each produce U+FFFD.

## Options and errors

`Vt_Options` defaults:

- 32 numeric fields (including subparameters) or OSC fields
- numeric values saturated at 65535
- two intermediates
- 4096 OSC bytes including separators
- `c1 = false`

Hard capacities are 64 fields, eight intermediates and 4096 OSC bytes. Numeric saturation can be any `u32`. Zero OSC bytes and zero intermediates are allowed; at least one field is required.

With `c1 = true`, raw 8-bit C1 bytes introduce CSI, DCS, OSC, SOS, PM and APC, terminate strings with ST, or execute other C1 controls; in ground state a pending UTF-8 continuation takes precedence. With C1 disabled, raw high bytes in ground are decoded as UTF-8 and encoded C1 codepoints are printed.

Errors have a static message, a kind and a zero-based absolute byte offset.

- `LIMIT` discards the entire offending sequence and resynchronizes at its terminator or cancellation. It never dispatches a truncated command.
- `OPTIONS` consumes no input. It also covers a null callback.
- Numeric saturation is intentional and does not report an error.
- Malformed transitions follow the state machine's ignore rules.

The terminal example sets numeric saturation to 1000000. It interprets only semicolon SGR and its supported commands, and its grid ignores DCS and colon SGR actions.
