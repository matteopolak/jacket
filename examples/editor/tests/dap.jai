// The debug client against the scripted adapter of fake-adapter.sh: no lldb, no compiler. `jacket debug`
// runs on Linux and macOS.
#if OS == .LINUX || OS == .MACOS {
    #import "Basic";
    #import "String";
    #import "Extensions/Testing";
    #import "File";

    // A session with the adapter playing `scenario`; `log` collects what it was asked.
    scripted :: (t: *Test, client: *Dap.Client, scenario: string) -> log: string {
        log := tprint("%/log", temp_dir(t));
        script := tprint("%fake-adapter.sh", #filepath);
        command := string.["sh", script, scenario, log, "/nowhere/main.jai", "3"];

        ok := Dap.start(client, command, temp_dir(t), "{\"args\":[\"a\"]}");

        expect(ok);

        return log;
    }

    // Poll until `done` answers true; a session that never gets there fails the test.
    wait_for :: (t: *Test, client: *Dap.Client, done: (client: *Dap.Client) -> bool) -> bool {
        for 0..1999 {
            Dap.poll(client);

            if done(client) return true;

            sleep_milliseconds(5);
        }

        expect(false);

        return false;
    }

    listed :: (client: *Dap.Client) -> bool {
        return client.variables.count >= 4;
    }

    over :: (client: *Dap.Client) -> bool {
        return client.phase == .IDLE;
    }

    asked :: (log: string) -> string {
        text, _ := read_entire_file(log,, temp);

        return text;
    }

    named :: (client: *Dap.Client, name: string) -> int {
        for client.variables if it.name == name return it_index;

        return -1;
    }

    a_client_is_as_new_after_shutdown :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        Dap.set_breakpoints(*client, "/nowhere/main.jai", int.[3]);
        scripted(t, *client, "normal");
        require(wait_for(t, *client, listed));
        Dap.shutdown(*client);
        expect_equal(client.breakpoints.allocated, 0);
        expect_equal(client.output.allocated, 0);
        expect_equal(client.opened.count, 0);
        Dap.set_breakpoints(*client, "/nowhere/main.jai", int.[3]);
        scripted(t, *client, "normal");
        require(wait_for(t, *client, listed));
    } @test

    closing_the_first_scope_is_remembered :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        scripted(t, *client, "normal");
        require(wait_for(t, *client, listed));
        Dap.toggle(*client, client.scopes[0]);
        Dap.step_over(*client);
        require(wait_for(t, *client, (client: *Dap.Client) -> bool {
            return client.stop_reason == "step" && client.scopes.count > 0;
        }));
        expect(!client.variables[client.scopes[0]].open);
    } @test

    a_session_stops_at_a_breakpoint_and_shows_the_stack_and_variables :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        Dap.set_breakpoints(*client, "/nowhere/main.jai", int.[3, 7]);
        log := scripted(t, *client, "normal");

        require(wait_for(t, *client, listed));
        expect(client.phase == .STOPPED);
        expect_equal(client.stop_reason, "breakpoint");
        expect_equal(client.frames.count, 2);
        expect_equal(client.frames[0].line, 3);
        expect_equal(client.frame, 0);
        expect_equal(client.variables[named(*client, "n")].value, "3");
        expect(Dap.verified(*client, "/nowhere/main.jai", 7));
        expect(contains(asked(log), "\"command\":\"setBreakpoints\""));
        expect(contains(asked(log), "\"lines\"") == false && contains(asked(log), "{\"line\":3},{\"line\":7}"));
        expect(contains(asked(log), "\"args\":[\"a\"]"));
        // lldb-dap's own startup lines are not shown.
        expect_equal(Dap.take_output(*client), "built\nhello\n");
    } @test

    variables_open_into_their_members_and_stay_open_across_a_step :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        scripted(t, *client, "normal");
        require(wait_for(t, *client, listed));

        Dap.toggle(*client, named(*client, "point"));
        require(wait_for(t, *client, (client: *Dap.Client) -> bool {
            return named(client, "y") >= 0;
        }));
        expect_equal(client.variables[named(*client, "y")].value, "4");

        Dap.step_over(*client);
        expect(client.phase == .RUNNING && client.frames.count == 0);
        require(wait_for(t, *client, (client: *Dap.Client) -> bool {
            return client.phase == .STOPPED && named(client, "y") >= 0;
        }));
        expect_equal(client.stop_reason, "step");
        expect_equal(client.frames[0].line, 4);
        expect(client.variables[named(*client, "point")].open);
        // A member listed once is not asked again when it is closed and opened.
        Dap.toggle(*client, named(*client, "point"));
        expect(!client.variables[named(*client, "point")].open);
    } @test

    a_long_array_is_listed_in_pages :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        log := scripted(t, *client, "normal");

        require(wait_for(t, *client, listed));

        Dap.toggle(*client, named(*client, "big"));
        require(wait_for(t, *client, (client: *Dap.Client) -> bool {
            return named(client, "[0]") >= 0;
        }));

        more := -1;

        for client.variables if it.more more = it_index;

        require(more >= 0);
        expect_equal(client.variables[more].name, "249 more…");
        Dap.toggle(*client, more);
        require(wait_for(t, *client, (client: *Dap.Client) -> bool {
            return named(client, "[1]") >= 0;
        }));
        expect(contains(asked(log), "\"start\":1,\"count\":100"));
    } @test

    the_console_evaluates_in_the_selected_frame :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        log := scripted(t, *client, "normal");

        require(wait_for(t, *client, listed));
        Dap.take_output(*client);

        Dap.evaluate(*client, "point.x * n");
        Dap.evaluate(*client, "boom");
        require(wait_for(t, *client, (client: *Dap.Client) -> bool {
            return client.pending.count == 0;
        }));

        output := Dap.take_output(*client);

        expect(contains(output, "> point.x * n\n"));
        expect(contains(output, "21\n"));
        expect(contains(output, "boom is not a variable of this frame\n"));
        expect(contains(asked(log), "\"context\":\"repl\",\"frameId\":10"));
    } @test

    a_program_that_ends_ends_the_session_and_says_how :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        scripted(t, *client, "normal");
        require(wait_for(t, *client, listed));

        Dap.resume(*client);
        require(wait_for(t, *client, over));
        expect_equal(client.ended, "The program exited with code 3");
        expect(contains(Dap.take_output(*client), "done\n"));
        expect(client.frames.count == 0);
    } @test

    stop_ends_a_stopped_program :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        log := scripted(t, *client, "normal");

        require(wait_for(t, *client, listed));

        Dap.stop(*client);
        require(wait_for(t, *client, over));
        expect(contains(asked(log), "\"terminateDebuggee\":true"));
    } @test

    a_failed_build_says_so_and_keeps_the_compilers_messages :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        scripted(t, *client, "no-build");
        require(wait_for(t, *client, over));
        expect(contains(client.ended, "the build failed"));
        expect(contains(Dap.take_output(*client), "error: unknown name"));
    } @test

    a_missing_lldb_dap_says_how_to_get_it :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        scripted(t, *client, "no-adapter");
        require(wait_for(t, *client, over));
        expect(contains(Dap.take_output(*client), "apt install lldb-20"));
        expect(contains(client.ended, "could not start"));
    } @test

    an_adapter_that_dies_is_reported_with_what_it_said :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        scripted(t, *client, "dies");
        require(wait_for(t, *client, over));
        expect(contains(client.ended, "ended unexpectedly"));
        expect(contains(Dap.take_output(*client), "the adapter crashed"));
    } @test

    a_missing_jacket_is_said_at_once :: (t: *Test) {
        client: Dap.Client;

        defer Dap.shutdown(*client);
        command := string.["/no/such/jacket", "debug"];

        expect(!Dap.start(*client, command, temp_dir(t), "{}"));
        expect(contains(client.ended, "Cannot start `/no/such/jacket`"));
    } @test

    Dap :: #import,dir "../dap";
}
