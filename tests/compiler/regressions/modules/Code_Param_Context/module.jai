// A module with a `Code` parameter whose `#add_context` type names a type from an import written
// at the end of the file.
#module_parameters (ENTRY: Code) ();

Worker_State :: struct {
    thread: *Thread;
    count: int;
}

#add_context worker: Worker_State;

bump :: () -> int {
    context.worker.count += 1;
    return context.worker.count;
}

#import "Thread";
