// What a module that changed process state (a terminal's mode, say) wants done when the program ends by a way that
// runs no handler of its own: `Debug`'s crash handler, and `exit` on Windows.

// Set by the module that made the change, null otherwise.
on_end: () #c_call;
