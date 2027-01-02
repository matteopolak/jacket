# VT byte parser

`Extensions/Vt` splits a terminal's byte stream into printable characters, control bytes and escape sequences, and does nothing else: there's no IO and no screen. Use it to build your own view of terminal output. If you want a grid of cells and a shell behind it, use [Terminal](terminal.md), which is built on this. It needs only `Basic` and runs everywhere.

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

## Feeding bytes

`vt_feed` takes chunks split anywhere, including inside a UTF-8 character or an escape sequence, consumes all of each and returns the first error in it. At the end of the stream, `vt_finish` flushes an incomplete character as U+FFFD, drops unfinished sequences and resets the parser. The parser allocates nothing, so there's nothing to free. The slices in an action are valid only inside the callback, which mustn't call back into the parser.

## Actions

The callback gets `PRINT`, `EXECUTE`, `CSI_DISPATCH`, `ESC_DISPATCH`, `OSC_DISPATCH`, `DCS_HOOK`, `DCS_PUT` or `DCS_UNHOOK`. `code` is the character for a print, the byte for an execute or put and the final byte for a dispatch or hook.

CSI and DCS parameters arrive in `params`, where `subparam = true` means the value followed a colon, and an empty field is zero. `CSI ?38:2::255;1m` has the values `38, 2, 0, 255, 1`, the `subparam` flags `false, true, true, true, false` and `private_marker` `?`. OSC fields are split on semicolons, keeping empty ones. BEL or ESC ends an OSC string, so the ST terminator shows up as a following `ESC_DISPATCH` of a backslash. Invalid UTF-8 prints as U+FFFD.

## Options and errors

Set `Vt_Options` before a stream and leave them until `vt_finish`.

| Option | Default | Most |
| --- | --- | --- |
| CSI parameters or OSC fields | 32 | 64 |
| largest parameter value, larger ones being clamped | 65535 | any `u32` |
| intermediate bytes | 2 | 8 |
| OSC bytes | 4096 | 4096 |
| `c1`, reading raw 8-bit C1 bytes as controls | false | |

An error has a static message, a kind and a byte offset. `LIMIT` discards the whole sequence that was too long, so you never get a truncated command, and `OPTIONS`, for bad options or a null callback, consumes nothing.
