// test: only(.MACOS) args("$TEMP")
// An FSEvents stream scheduled on the run loop reports a file made in the folder it watches.
#import "Basic";
#import "File";
#import "String";
M :: #import "macOS";

Watch :: struct {
    found: bool;
}

on_events :: (stream: M.ConstFSEventStreamRef, info: *void, count: u64, event_paths: *void, flags: *M.FSEventStreamEventFlags, ids: *M.FSEventStreamEventId) -> void #c_call {
    watch := cast(*Watch) info;
    paths := cast(**u8) event_paths;

    for 0..cast(s64) count - 1 {
        push_context {
            if ends_with(to_string(paths[it]), "/made-while-watching.txt") && flags[it] & M.kFSEventStreamEventFlagItemCreated watch.found = true;
        }
    }
}

main :: () {
    arguments := get_command_line_arguments();

    defer array_free(arguments);

    folder := tprint("%/fsevents", arguments[1]);

    make_directory_if_it_does_not_exist(folder);

    path := M.cfstring_from_string(folder);

    defer M.CFRelease(path);

    values := M.kCFTypeArrayCallBacks;
    element := cast(*void) path;
    watched := M.CFArrayCreate(null, *element, 1, *values);

    defer M.CFRelease(watched);

    watch: Watch;
    stream_context: M.FSEventStreamContext;
    stream_context.info = *watch;

    stream := M.FSEventStreamCreate(null, on_events, *stream_context, watched, M.kFSEventStreamEventIdSinceNow, 0.0,
        M.kFSEventStreamCreateFlagFileEvents | M.kFSEventStreamCreateFlagNoDefer);

    print("created: %\n", stream != null);
    M.FSEventStreamScheduleWithRunLoop(stream, M.CFRunLoopGetCurrent(), M.kCFRunLoopDefaultMode);
    print("started: %\n", M.FSEventStreamStart(stream) != 0);

    write_entire_file(tprint("%/made-while-watching.txt", folder), "text");

    // The run loop delivers the events; this leaves as soon as the file's has arrived.
    for 1..100 {
        if watch.found break;
        M.CFRunLoopRunInMode(M.kCFRunLoopDefaultMode, 0.1, 0);
    }

    print("reported the new file: %\n", watch.found);

    M.FSEventStreamStop(stream);
    M.FSEventStreamInvalidate(stream);
    M.FSEventStreamRelease(stream);
}

// Cites: [@yanchith/editor, src/main.jai:807]
//= stdout
//| created: true
//| started: true
//| reported the new file: true
