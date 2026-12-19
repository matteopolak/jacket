// The variables the next program started by this thread gets besides its inherited ones, as "NAME=value" entries.
//
// `Process.create_process` reads this field of the calling thread's context; `Extensions/System` sets it around the start and
// restores it. A field of the context belongs to one thread, so starts on other threads are not affected.
#add_context process_environment: [] string;

// The variables the calling thread's next start gives its program.
child_environment :: () -> [] string {
    return context.process_environment;
}

// Makes `environment` the variables of the calling thread's next starts, and returns what was set before, to put back.
swap_child_environment :: (environment: [] string) -> [] string {
    before := context.process_environment;
    context.process_environment = environment;

    return before;
}
