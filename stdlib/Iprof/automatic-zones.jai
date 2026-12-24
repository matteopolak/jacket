// Opens a zone for the rest of the enclosing procedure. The plugin inserts it; a client program
// uses it to time a procedure without writing `zone_end`.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:27:39], [@jblow-stream-2023-07-21-quality-craftsmanship, 1:47:45]
#if IMPORT_MODE == .CLIENT Automatic_Zone :: Automatic_Zone_Guarded;
// Does nothing: only client programs time procedures.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:27:39], [@jblow-stream-2023-07-21-quality-craftsmanship, 1:47:45]
else Automatic_Zone :: (index: s64) #expand {}

// Opens zone `index` and closes it when the procedure returns, unless a profiler call is already running or this
// is not the thread that started the profiler.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:27:39], [@jblow-stream-2023-07-21-quality-craftsmanship, 1:47:45]
Automatic_Zone_Guarded :: (index: s64) #expand {
    active := !Iprof_Context.is_active() && (!profile_ready || context.thread_index == profile_thread);
    if active zone_begin(index);
    `defer if active zone_end();
}
