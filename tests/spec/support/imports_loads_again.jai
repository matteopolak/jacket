// Loaded by tests/spec/imports.jai with `#load`: it loads a file that program has loaded already.
#load "imports_loaded.jai";

loaded_answer_again :: () -> int {
    return loaded_answer();
}
