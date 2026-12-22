# VT byte parser

`Extensions/Vt` parses a terminal byte stream and does nothing else: no IO and no screen. [Terminal](terminal.md) and `examples/term/vt` consume its actions and keep the grid, modes, attributes and replies. The runtime needs only `Basic`.

```jai
#import "Basic";
#import "Extensions/Vt";

on_action :: (data: *void, action: Vt_Action) {
    if action.kind == {
        case .PRINT;        print("print %\n", action.code);
        case .CSI_DISPATCH; print("csi % %\n", action.code, action.params.count);
        case .OSC_DISPATCH; print("osc\n");
    }
}

main :: () {
    parser: Vt_Parser;
    error := vt_feed(*parser, "hi\x1b[31", on_action);     // split inside the sequence
    print("%\n", error.kind);
    vt_feed(*parser, "m\x1b]0;title\x07", on_action);
    vt_finish(*parser, on_action);
}
```

```text
print 104
print 105
NONE
csi 109 1
osc
```

`vt_feed` takes arbitrary chunks, split anywhere including inside UTF-8 and escape sequences, consumes all of it and returns the first error in that call. `vt_finish` at the end of the stream replaces an incomplete UTF-8 tail, unhooks an active DCS, discards unfinished headers and OSC (an unterminated OSC isn't dispatched) and resets the parser, keeping options and the byte offset. Action slices borrow parser storage and expire when the callback returns, and the callback mustn't reenter or change the parser. Set options before a stream and leave them until `vt_finish`. A parser owns only inline storage, so there's nothing to free and no queue to grow, and callbacks must bound what they keep.

## Actions

Callbacks get `PRINT`, `EXECUTE`, `CSI_DISPATCH`, `ESC_DISPATCH`, `OSC_DISPATCH`, `DCS_HOOK`, `DCS_PUT` or `DCS_UNHOOK`, with `code` a codepoint for print, a byte for execute and put and the final byte for a dispatch or hook. CSI and DCS have a flat `params` view in which `subparam = true` follows a colon and otherwise a parameter starts a semicolon group, empty fields being zero and an absent list one zero, and intermediates are separate bytes: `CSI ?38:2::255;1m` has values `38, 2, 0, 255, 1`, flags `false, true, true, true, false` and `private_marker` `?`. OSC fields split on semicolons keeping empty ones, an empty OSC having one.

The states are ground, escape and escape intermediate, CSI entry, param, intermediate and ignore, DCS entry, param, intermediate, passthrough and ignore, OSC string and the SOS, PM and APC strings whose payloads are discarded. CAN and SUB cancel a sequence and emit `EXECUTE`; ESC interrupts it and starts another, emitting `DCS_UNHOOK` when leaving DCS; BEL ends OSC, and ESC dispatches the OSC so a following backslash is an `ESC_DISPATCH` for ST; C0 bytes execute in ground, escape and CSI states, are dropped in OSC and DCS headers except terminators and cancels and are `DCS_PUT` in DCS passthrough; and DEL is ignored outside OSC.

Ground state decodes UTF-8 across calls: a completed overlong, surrogate or out-of-range codepoint is one U+FFFD, an interrupted partial sequence is U+FFFD before the interrupting byte and each stray invalid byte is U+FFFD.

## Options and errors

`Vt_Options` defaults to 32 numeric fields (subparameters included) or OSC fields, values saturated at 65535, two intermediates, 4096 OSC bytes including separators and `c1 = false`, with hard capacities of 64 fields, eight intermediates and 4096 OSC bytes; saturation can be any `u32`, zero OSC bytes and intermediates are allowed and at least one field is required. With `c1`, raw 8-bit C1 bytes introduce CSI, DCS, OSC, SOS, PM and APC, end strings with ST or execute other C1 controls, a pending UTF-8 continuation taking precedence in ground; without it raw high bytes are decoded as UTF-8 and encoded C1 codepoints are printed.

Errors have a static message, a kind and a zero-based byte offset. `LIMIT` discards the whole offending sequence and resynchronizes at its end, never dispatching a truncated command; `OPTIONS` (a null callback included) consumes no input; saturation is deliberate and reports nothing; and malformed transitions follow the state machine's ignore rules. The terminal example saturates at 1000000, interprets only semicolon SGR and its supported commands and its grid ignores DCS and colon SGR.
