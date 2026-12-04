// Starts the profiling runtime at the top of `main`.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:27:39], [@jblow-stream-2023-07-21-quality-craftsmanship, 1:47:45]
Prepend_To_Main :: () #expand {
    init_runtime();
}

// The code the plugin puts at the start of `main`.
// Sources: [@jblow-2016-03-04-demo-code-modification, 0:32:40]
prepend_main :: #code context._Iprof.Prepend_To_Main();

#load "client-setup-text.jai";
