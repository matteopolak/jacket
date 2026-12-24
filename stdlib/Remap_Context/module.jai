// Turns a context built by another program into this program's `#Context`: `remap_context` returns
// it, `Remap_Context()` installs it for the rest of the scope.

#module_parameters(
    // Warns about a context it cannot map; `false` silences it.
    // Sources: [@awayofmusic/awayofmusic, guides_dl/audio_timing/audio_timing_dl.jai:1], [@kevinw/peel-c94c182cff8, src/App_Common.jai:102], [@de-senk/pimp, module.jai:87]
    VERBOSE := true
);

#scope_file
#load "remap.jai";
