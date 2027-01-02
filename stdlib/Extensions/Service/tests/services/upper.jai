// A toy service for ../call.jai: upper-cases each request. Requests starting with "fail:" fail,
// "gone:" says the service is unavailable, "slow:" answers after 300 ms, "hold:<file>" answers
// "LATE" once <file> exists, "gone-after:<file>" says the service is unavailable once <file> exists, "children" runs a program that writes into whatever it inherited, and
// "crash" ends the process mid-request.

#import "Basic";
#import "String";
#import "File_Utilities";

#if OS != .WASM {
    #import "Process";
}

Service :: #import "Extensions/Service";

#if OS != .WINDOWS && OS != .WASM {
    POSIX :: #import "POSIX";
}

answers_descriptor: s32;

main :: () {
    #if OS != .WINDOWS && OS != .WASM {
        // The descriptor `serve` keeps the answers pipe on: the lowest free one.
        answers_descriptor = POSIX.dup(1);
        POSIX.close(answers_descriptor);
    }

    Service.serve(answer);
}

answer :: (request: string) -> Service.Status, string {
    if begins_with(request, "fail:") return .FAILED, advance(request, 5);
    if begins_with(request, "gone:") return .UNAVAILABLE, advance(request, 5);
    if request == "crash" exit(3);

    if request == "children" {
        #if OS != .WINDOWS && OS != .WASM {
            // Not every descriptor: the others belong to whoever started the compiler.
            run_command("/bin/sh", "-c", tprint("(echo noise >&%) 2>/dev/null", answers_descriptor));
        }

        return .OK, "ran";
    }

    if begins_with(request, "slow:") {
        sleep_milliseconds(300);
        return .OK, to_upper_copy(advance(request, 5),, temp);
    }

    if begins_with(request, "hold:") {
        if opened(advance(request, 5)) return .OK, "LATE";
        return .FAILED, "the gate never opened";
    }

    if begins_with(request, "gone-after:") {
        if opened(advance(request, 11)) return .UNAVAILABLE, "no database";
        return .FAILED, "the gate never opened";
    }

    return .OK, to_upper_copy(request,, temp);
}

// Waits for the file `gate`, for up to five minutes.
opened :: (gate: string) -> bool {
    for 1..30000 {
        if file_exists(gate) return true;
        sleep_milliseconds(10);
    }

    return false;
}
