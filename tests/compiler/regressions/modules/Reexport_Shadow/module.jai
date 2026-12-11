using #import "Reexport_Shadow_Base";

// Takes the same parameters as the re-exported `target (s32)`, so it replaces that one.
target :: (a: s32) -> string {
    return "own";
}
