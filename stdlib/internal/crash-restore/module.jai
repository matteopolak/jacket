// What a module that changed process state (a terminal's mode, say) wants done when the program crashes, for a crash
// handler that ends the program without calling the handler that was installed before it.

// Set by the module that made the change, null otherwise. `Debug`'s crash handler calls it before it reports.
on_crash: () #c_call;
