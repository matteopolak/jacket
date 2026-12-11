// The path of an Apple SDK (`macosx`, `iphoneos`, `iphonesimulator`), as `xcrun --show-sdk-path` prints it,
// and whether xcrun printed one. Logs an error when it did not.
apple_sdk_path :: (sdk: string) -> path: string, found: bool {
    status, output, errors, timed_out := run_command("/usr/bin/xcrun", "--sdk", sdk, "--show-sdk-path", capture_and_return_output = true, timeout_ms = 30000);

    defer free(errors);

    path := trim(output);
    if status.type != .EXITED || status.exit_code != 0 || timed_out || !path {
        free(output);
        log_error("xcrun found no % SDK\n", sdk);
        return "", false;
    }

    return path, true;
}

#scope_file
#import "Basic";
#import "Process";
#import "String";
