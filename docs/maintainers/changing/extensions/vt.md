# Changing VT byte parser

Notes for changing the code behind [VT byte parser](../../../extensions/vt.md).

## Making a change

The state machine and public types are in `stdlib/Extensions/Vt/module.jai`.

- Change `step` for global controls, strings or ground UTF-8. Change `header_step` for escape, CSI and DCS headers.
- Add a regression before changing transitions. Check whole feeds against every chunk boundary.
- Increasing a hard capacity requires updating the inline arrays and the option validation together.

## Tests and benchmark

```sh
jacket test --path stdlib/Extensions/Vt
jacket test --path examples/term
PYTHONPATH=tools python3 tools/conformance/vt/fetch.py   # only to re-derive the ported cases
jacket bench --path stdlib/Extensions/Vt
```

`tests/conformance.jai` is a data port of all 34 named parser tests from [vte's pinned test source](https://github.com/alacritty/vte/blob/89c9c22f5b8fcc3feba0a9d9f50a020801e74acc/src/lib.rs), under its MIT license (notice in the test file). Expected actions adapt private markers, overflow rejection, fixed-buffer options and opt-in C1 to this API. No ported case is skipped.

Tests also cover cancellation, malformed headers, all states, numeric saturation, invalid options, random byte chunking, and zero allocations with a counting allocator. The compiled tests use the committed data port and need no network. The fetcher uses `tools/toolkit/download.py` and verifies the source SHA-256.

There is no random-byte differential test against pyte: its stream exposes emulator commands, lacks the DCS and subparameter action interface, and treats malformed CSI, C1 and cancelled sequences differently. Random-byte tests here compare whole and bytewise feeds.

The benchmark generates text, SGR and cursor commands and feeds a counting callback without a screen; setup is outside the measured loop. The separate Python reference accepts a recorded stream and requires `pyte`, which may batch text callbacks.
