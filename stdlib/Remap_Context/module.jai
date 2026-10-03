// Turns a context built by another program into this program's `#Context`: `remap_context` returns
// it, `Remap_Context()` installs it for the rest of the scope.

#module_parameters(
    // Warns about a context it cannot map; `false` silences it.
    VERBOSE := true
);

#scope_file
#load "remap.jai";
