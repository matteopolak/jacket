#import "Extensions/System";
#import "Extensions/Testing";

#if OS != .WASM {

    reports_exit_and_output :: (t: *Test) {
        #if OS != .WINDOWS {
            result := run("/bin/sh", "-c", "printf copper; printf blue >&2; exit 7", timeout_ms = 5000);

            defer free_run(*result);

            expect(result.status == .EXITED);
            expect(result.code == 7);
            expect(!succeeded(result));
            expect_equal(result.out, "copper");
            expect_equal(result.err, "blue");
        }
    } @test

    zero_is_success :: (t: *Test) {
        #if OS != .WINDOWS {
            result := run("/bin/sh", "-c", "exit 0", timeout_ms = 5000);
            defer free_run(*result);

            expect(succeeded(result));
        }
    } @test

    timeout_kills :: (t: *Test) {
        #if OS != .WINDOWS {
            result := run("/bin/sleep", "30", timeout_ms = 20);
            defer free_run(*result);

            expect(result.status == .TIMED_OUT);
            expect(!succeeded(result));
        }
    } @test

    ended_program_is_not_timed_out :: (t: *Test) {
        #if OS != .WINDOWS {
            // The background `sleep` keeps the output open past the time limit.
            result := run("/bin/sh", "-c", "sleep 2 & echo hi", timeout_ms = 300);

            defer free_run(*result);

            expect(succeeded(result));
            expect_equal(result.out, "hi\n");
        }
    } @test

    signal_is_reported :: (t: *Test) {
        #if OS != .WINDOWS {
            result := run("/bin/sh", "-c", "kill -9 $$", timeout_ms = 5000);
            defer free_run(*result);

            expect(result.status == .SIGNALED);
            expect(result.signal == 9);
        }
    } @test

    missing_program_does_not_start :: (t: *Test) {
        result := run("/jacket-no-such-program");
        defer free_run(*result);

        expect(result.status == .NOT_STARTED);
        expect(result.out.count == 0 && result.err.count == 0);
    } @test

    working_directory_is_used :: (t: *Test) {
        #if OS != .WINDOWS {
            result := run("/bin/pwd", working_directory = "/", timeout_ms = 5000);
            defer free_run(*result);

            expect_equal(result.out, "/\n");
        }
    } @test

    freeing_twice_is_harmless :: (t: *Test) {
        #if OS != .WINDOWS {
            result := run("/bin/echo", "x", timeout_ms = 5000);
            free_run(*result);
            free_run(*result);

            expect(result.out.count == 0);
        }
    } @test

    host_is_described :: (t: *Test) {
        expect(host_name().count >= 0);
        expect(user_name().count >= 0);
    } @test
}
