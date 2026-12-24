// Assertions for responses and a small test runner. A failed expectation prints where it
// happened, what was expected and what came back (the request, the status, the headers that
// matter and the start of the body), counts as a failure and lets the test go on; `run_tests`
// ends the program with a summary and a non-zero exit code when anything failed.
//
// The expectations also work in the `@test` procedures of `Extensions/Testing`: outside
// `run_tests` and `begin_failure_capture`, a failure is reported through that module, so
// `jacket test` fails the test. Both modules may be imported: `expect_equal` then means this
// one, which hands what it does not report itself to Testing's.
//
// ```jai,ignore
// main :: () {
//     run_tests(.[
//         .{ "creates a note", creates_a_note },
//         .{ "rejects an empty title", rejects_an_empty_title },
//     ]);
// }
//
// creates_a_note :: () {
//     api := test_client(*app);
//
//     note := expect_json(post(api, "/notes", New_Note.{ title = "milk" }), Note, status = 201);
//
//     expect_equal(note.title, "milk");
//     expect_status(get(api, "/notes/1"), 200);
// }
// ```
//
// A response's body is read from the connection the first time an expectation needs it (to
// check it, or to show it in a failure) and kept, so any number of expectations can look at it
// and `read_text` and friends still get it afterwards.
//
// Every `expect_*` returns whether it held (or the value it decoded, empty when it did not), so
// a test can stop early with `if !expect_status(...) return;` when the rest depends on it.
// `loc` is the caller's location; leave it out.

// The RFC 9457 document the server sends for errors, as `expect_problem` decodes it.
//
// ```jai,skip_on(wasm)
// main :: () {
//     app: App;
//     defer free(*app);
//
//     api := test_client(*app);
//     problem := expect_problem(get(api, "/missing"), 404, "no route for GET /missing");
//
//     assert(problem.title == "Not Found");
//     assert(problem.status == 404);
//     assert(problem.instance == "/missing");
// }
// ```
Problem :: struct @json(default) {
    type: string;
    title: string;
    status: int;
    detail: string;
    instance: string;
    location: string; // for bad input: `body`, `query`, `path`, `header` or `form`
    field: string; // for bad input: the parameter, header or JSON path
}

// A condition the test relies on, for anything that is not a response: the state a handler left
// behind, a count. `what` says what the condition means.
//
// ```jai,skip_on(wasm)
// assert(expect(1 + 1 == 2, "arithmetic works"));
// ```
expect :: (condition: bool, what := "", loc := #caller_location) -> bool {
    test_state.checks += 1;

    if condition return true;

    record_failure(loc, ifx what.count then tprint("expected: %", what) else "the condition is false");

    return false;
}

// `actual == expected`, showing both when they differ. Under `run_tests` or
// `begin_failure_capture` this module reports the failure; elsewhere, such as in a `@test`,
// it is `Extensions/Testing`'s `expect_equal`, which also compares arrays and structs.
//
// ```jai,skip_on(wasm)
// assert(expect_equal(2 + 2, 4));
// assert(expect_equal("abc", "abc", "the name"));
// assert(expect_equal(Client_Error_Kind.NONE, .NONE)); // `expected` takes its type from `actual`
// ```
expect_equal :: (actual: $T, expected: T, what: string = "", loc: Source_Code_Location = #caller_location) -> bool {
    return check_equal(actual, expected, what, loc);
}

// `expect_equal` for two types that compare as `Extensions/Testing` compares them: numbers of
// any width, and arrays of different kinds.
//
// ```jai,skip_on(wasm)
// small: u8 = 4;
// large: s64 = 4;
// assert(expect_equal(small, large));
// ```
expect_equal :: (actual: $T, expected: $U, what: string = "", loc := #caller_location) -> bool {
    return check_equal(actual, expected, what, loc);
}

// The status of the response is exactly `status`.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_status(response, 200));
// }
// ```
expect_status :: (response: Client_Response, status: int, loc := #caller_location) -> bool {
    test_state.checks += 1;

    if response.status == status return true;

    fail_response(loc, tprint("expected status %, got %", status_label(status), status_label(response.status)), response);

    return false;
}

// The status is 2xx.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_success(response));
// }
// ```
expect_success :: (response: Client_Response, loc := #caller_location) -> bool {
    test_state.checks += 1;

    if response.status >= HTTP_OK && response.status < HTTP_MULTIPLE_CHOICES return true;

    fail_response(loc, tprint("expected a 2xx status, got %", status_label(response.status)), response);

    return false;
}

// The response has the header, with exactly this value (any case in the name). For
// `Content-Type` a value without parameters matches the media type: `"application/json"` accepts
// `application/json; charset=utf-8`.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_header(response, "Content-Type", "text/plain"));
// }
// ```
expect_header :: (response: Client_Response, name: string, value: string, loc := #caller_location) -> bool {
    test_state.checks += 1;

    actual, found := find_header(response.headers, name);

    if found && header_matches(name, actual, value) return true;

    if found {
        fail_response(loc, tprint("expected header `%: %`, got `%: %`", name, value, name, actual), response, name);
    } else {
        fail_response(loc, tprint("expected header `%: %`, but the response has no `%` header", name, value, name), response, name);
    }

    return false;
}

// The response has the header, whatever its value.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_header(response, "Content-Length"));
// }
// ```
expect_header :: (response: Client_Response, name: string, loc := #caller_location) -> bool {
    test_state.checks += 1;

    _, found := find_header(response.headers, name);

    if found return true;

    fail_response(loc, tprint("expected a `%` header, but the response has none", name), response);

    return false;
}

// The response has no header called `name` (any case). A failure names the header and its value.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_no_header(response, "Set-Cookie"));
//     assert(expect_header(response, "Content-Type"));
// }
// ```
expect_no_header :: (response: Client_Response, name: string, loc := #caller_location) -> bool {
    test_state.checks += 1;

    actual, found := find_header(response.headers, name);

    if !found return true;

    fail_response(loc, tprint("expected no `%` header, got `%: %`", name, name, actual), response, name);

    return false;
}

// The body is exactly `expected`.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_text(response, "hello"));
// }
// ```
expect_text :: (response: Client_Response, expected: string, loc := #caller_location) -> bool {
    test_state.checks += 1;

    body, problem := checked_body(response);

    if problem.count == 0 && body == expected return true;

    fail_response(loc, tprint("expected the body \"%\"", expected), response);

    return false;
}

// The body contains `needle`.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(expect_body_contains(response, "ell"));
// }
// ```
expect_body_contains :: (response: Client_Response, needle: string, loc := #caller_location) -> bool {
    test_state.checks += 1;

    body, problem := checked_body(response);

    if problem.count == 0 && find_index_from_left(body, needle) >= 0 return true;

    fail_response(loc, tprint("expected the body to contain \"%\"", needle), response);

    return false;
}

// The response redirects (3xx, or exactly `status` when given) to `location`.
//
// - location: the `Location` the response must have.
// - status: the exact status wanted. 0 accepts any 3xx.
//
// ```jai,skip_on(wasm)
// go_home :: () -> Response {
//     return redirect("/home");
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/", go_home);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/");
//     defer close(*response);
//
//     assert(expect_redirect(response, "/home", 302));
// }
// ```
expect_redirect :: (response: Client_Response, location: string, status := 0, loc := #caller_location) -> bool {
    test_state.checks += 1;

    actual, found := find_header(response.headers, "Location");

    status_ok := ifx status > 0 then response.status == status else (response.status >= HTTP_MULTIPLE_CHOICES && response.status < HTTP_BAD_REQUEST);

    if status_ok && found && actual == location return true;

    if !status_ok {
        fail_response(loc, tprint("expected %, got %", ifx status > 0 then status_label(status) else "a 3xx redirect", status_label(response.status)), response, "Location");
    } else if !found {
        fail_response(loc, tprint("expected a redirect to `%`, but there is no `Location` header", location), response);
    } else {
        fail_response(loc, tprint("expected a redirect to `%`, got `%`", location, actual), response, "Location");
    }

    return false;
}

// The body decoded as JSON into a `T`. The status must be `status`, or 2xx when it is left out,
// and the `Content-Type` JSON. On failure the value is empty. The strings in it are allocated
// with the context allocator; a test may leave them.
//
// - status: the exact status wanted. 0 accepts any 2xx.
//
// ```jai,skip_on(wasm)
// Note :: struct {
//     title: string;
// }
//
// show :: () -> Response {
//     return json(Note.{ title = "milk" });
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/note", show);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/note");
//     defer close(*response);
//
//     note := expect_json(response, Note);
//     assert(note.title == "milk");
// }
// ```
expect_json :: (response: Client_Response, $T: Type, status := 0, loc := #caller_location) -> T {
    test_state.checks += 1;

    result: T;

    if status > 0 {
        if response.status != status {
            fail_response(loc, tprint("expected status %, got %", status_label(status), status_label(response.status)), response);

            return result;
        }
    } else if response.status < HTTP_OK || response.status >= HTTP_MULTIPLE_CHOICES {
        fail_response(loc, tprint("expected a 2xx status, got %", status_label(response.status)), response);

        return result;
    }

    content_type, found := find_header(response.headers, "Content-Type");

    if !found || !(media_type_is(content_type, "application/json") || ends_with(media_type_of(content_type), "+json")) {
        fail_response(loc, tprint("expected a JSON body, but the Content-Type is %", ifx found then tprint("`%`", content_type) else "missing"), response, "Content-Type");

        return result;
    }

    body, problem := checked_body(response);

    if problem.count {
        fail_response(loc, tprint("the body cannot be read: %", problem), response);

        return result;
    }

    value, failure := from_json(T, body);

    if failure.kind != .NONE {
        fail_response(loc, tprint("the body is not the JSON expected (a %): %", T, error_text(failure)), response);

        return result;
    }

    return value;
}

// The response is an RFC 9457 problem document with this status and, when `detail` is given, a
// `detail` that contains it. Returns the decoded document (empty when the check failed).
//
// - status: the status the problem must have.
// - detail: the text the `detail` member must have. Empty skips that check.
//
// ```jai,skip_on(wasm)
// find :: (id: Path("id", int)) -> string, Http_Error {
//     return "", not_found("No note %", id.value);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/notes/{id}", find);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/notes/9");
//     defer close(*response);
//
//     problem := expect_problem(response, 404, "No note 9");
//     assert(problem.title == "Not Found");
// }
// ```
expect_problem :: (response: Client_Response, status: int, detail := "", loc := #caller_location) -> Problem {
    test_state.checks += 1;

    result: Problem;

    if response.status != status {
        fail_response(loc, tprint("expected a problem with status %, got %", status_label(status), status_label(response.status)), response);

        return result;
    }

    content_type, found := find_header(response.headers, "Content-Type");

    if !found || !media_type_is(content_type, "application/problem+json") {
        fail_response(loc, tprint("expected an application/problem+json body, but the Content-Type is %", ifx found then tprint("`%`", content_type) else "missing"), response, "Content-Type");

        return result;
    }

    body, unreadable := checked_body(response);

    if unreadable.count {
        fail_response(loc, tprint("the body cannot be read: %", unreadable), response);

        return result;
    }

    problem, failure := from_json(Problem, body);

    if failure.kind != .NONE {
        fail_response(loc, tprint("the body is not a problem document: %", error_text(failure)), response);

        return result;
    }

    if problem.status != status {
        fail_response(loc, tprint("the problem document says status %, but the response has %", problem.status, status), response);

        return result;
    }

    if detail.count && find_index_from_left(problem.detail, detail) < 0 {
        fail_response(loc, tprint("expected the problem detail to contain \"%\", got \"%\"", detail, problem.detail), response);

        return result;
    }

    return problem;
}

// Running tests

// A test procedure. It takes no arguments.
Test_Proc :: #type ();

// One test for `run_tests`: a name to print and a procedure to run. The procedure makes its checks with the `expect_` calls;
// a failed one is printed and counted, and the test goes on.
//
// ```jai,skip_on(wasm)
// check_math :: () {
//     expect_equal(1 + 1, 2, "addition");
// }
//
// main :: () {
//     run_tests(.[.{ name = "math", run = check_math }]);
// }
// ```
Test_Case :: struct {
    name: string;
    run: Test_Proc;
}

// Runs the tests one after another on the calling thread, prints a line per test (and the
// details of what failed), then a summary. Exits with status 1 when any expectation failed.
// Clients made by `test_client` are released after each test.
//
// ```jai,skip_on(wasm)
// adds_up :: () {
//     expect_equal(1 + 1, 2, "addition");
// }
//
// still_adds_up :: () {
//     expect(2 * 3 == 6, "multiplication");
// }
//
// main :: () {
//     // Prints a line per test and a summary; exits with status 1 if a check failed.
//     run_tests(.[
//         .{ name = "adds up", run = adds_up },
//         .{ name = "still adds up", run = still_adds_up },
//     ]);
//
//     assert(test_failure_count() == 0);
// }
// ```
run_tests :: (cases: [] Test_Case) {
    started := to_milliseconds(current_time_monotonic());

    for cases {
        test_state.name = it.name;
        test_state.running = true;
        test_state.announced = false;
        test_state.tests += 1;

        before := test_state.failures;
        checks_before := test_state.checks;

        it.run();

        free_test_clients();
        reset_temporary_storage();

        if test_state.failures > before {
            test_state.failed_tests += 1;
        } else {
            print("  ok    % (% check%)\n", it.name, test_state.checks - checks_before, ifx test_state.checks - checks_before == 1 then "" else "s");
        }
    }

    test_state.name = "";
    test_state.running = false;

    elapsed := to_milliseconds(current_time_monotonic()) - started;

    if test_state.failed_tests {
        print("\n% of % tests failed (% failed checks of %, % ms)\n", test_state.failed_tests, test_state.tests, test_state.failures, test_state.checks, elapsed);

        exit(1);
    }

    print("\n% test%, % check%, all passed (% ms)\n", test_state.tests, ifx test_state.tests == 1 then "" else "s", test_state.checks, ifx test_state.checks == 1 then "" else "s", elapsed);
}

// Collects the failure text that would be printed instead of printing it, and does not count the
// failures against the run: for tests of the test tools themselves. `end_failure_capture`
// returns the text and how many failures there were.
//
// ```jai,skip_on(wasm)
// #import "String";
//
// main :: () {
//     begin_failure_capture();
//     expect(1 > 2, "one is bigger");
//     text, count := end_failure_capture();
//
//     assert(count == 1);
//     assert(find_index_from_left(text, "one is bigger") >= 0);
//     assert(test_failure_count() == 0); // captured failures are not counted
// }
// ```
begin_failure_capture :: () {
    test_state.capture = New(String_Builder);
    test_state.captured = 0;
}

// Ends a `begin_failure_capture` and returns the failure text collected since, in the temporary allocator, and how many
// expectations failed. Failures that were captured are not counted against the run.
//
// ```jai,skip_on(wasm)
// main :: () {
//     begin_failure_capture();
//     expect_equal(1, 2, "numbers");
//     text, count := end_failure_capture();
//
//     assert(count == 1);
//     assert(text.count > 0);
// }
// ```
end_failure_capture :: () -> string, int {
    text := builder_to_string(test_state.capture,, temp);
    count := test_state.captured;

    free(test_state.capture);

    test_state.capture = null;
    test_state.captured = 0;

    return text, count;
}

// Totals so far, for programs that run their own loop instead of `run_tests`.
//
// ```jai,skip_on(wasm)
// main :: () {
//     assert(test_failure_count() == 0);
//
//     begin_failure_capture();
//     expect_equal(1, 2);
//     end_failure_capture();
//
//     assert(test_failure_count() == 0); // captured failures do not count
// }
// ```
test_failure_count :: () -> int {
    return test_state.failures;
}

#scope_module

Test_State :: struct {
    tests: int;
    failed_tests: int;
    checks: int;
    failures: int;

    name: string;
    running: bool; // inside `run_tests`
    announced: bool;

    capture: *String_Builder;
    captured: int;
}

test_state: Test_State;

// The body of `response` for a check, without using it up, and why it is not available when it
// is not. Copies of a response share the body, so reading through this one is seen by all.
checked_body :: (response: Client_Response) -> string, string {
    local := response;

    return peek_body(*local);
}

status_label :: (status: int) -> string {
    if status == 0 return "no response";

    return tprint("% %", status, status_reason(status));
}

header_matches :: (name: string, actual: string, expected: string) -> bool {
    if actual == expected return true;

    if equal_nocase(name, "Content-Type") && find_index_from_left(expected, #char ";") < 0 {
        return media_type_is(actual, expected);
    }

    return false;
}

// A file name relative to the working directory when it is below it.
shown_path :: (file: string) -> string {
    directory := get_working_directory();

    if directory.count == 0 || !begins_with(file, directory) || file.count <= directory.count + 1 return file;

    separator := file[directory.count];

    if separator != #char "/" && separator != #char "\\" return file;

    return slice(file, directory.count + 1, file.count - directory.count - 1);
}

// Both `expect_equal`. Testing's compares and reports wherever this module's report would not
// be seen or cannot be made.
check_equal :: (actual: $T, expected: $U, what: string, loc: Source_Code_Location) -> bool {
    test_state.checks += 1;

    ours := test_state.running || test_state.capture != null;

    // `==` needs one type, and arrays and structs have none.
    #if T == U && type_info(T).type != .ARRAY && type_info(T).type != .STRUCT {
        if ours {
            if actual == expected return true;

            label := ifx what.count then tprint("%: ", what) else "";

            #if T == string {
                record_failure(loc, tprint("%expected \"%\", got \"%\"", label, expected, actual));
            } else {
                record_failure(loc, tprint("%expected %, got %", label, expected, actual));
            }

            return false;
        }
    }

    if Testing.expect_equal(actual, expected, what, loc) return true;

    // Testing printed the difference; `run_tests` and a capture still get the place.
    if ours record_failure(loc, tprint("%the values differ", ifx what.count then tprint("%: ", what) else ""));
    else count_failure();

    return false;
}

// Counts a failed expectation, and returns the line that names the test before its first one.
count_failure :: () -> string {
    if test_state.capture {
        test_state.captured += 1;

        return "";
    }

    test_state.failures += 1;

    if !test_state.name.count || test_state.announced return "";

    test_state.announced = true;

    return tprint("FAIL  %\n", test_state.name);
}

record_failure :: (loc: Source_Code_Location, text: string) {
    builder: String_Builder;

    append(*builder, count_failure());

    // Nothing here reads the count: `Extensions/Testing` fails the running `@test`.
    if !test_state.running && test_state.capture == null {
        free_buffers(*builder);
        Testing.expect(false, text, loc);

        return;
    }

    print(*builder, "  %:%\n", shown_path(loc.fully_pathed_filename), loc.line_number);

    line_start := true;

    for text {
        if line_start append(*builder, "    ");

        append(*builder, string.{ 1, *it });

        line_start = it == #char "\n";
    }

    append(*builder, "\n");

    output := builder_to_string(*builder,, temp);

    if test_state.capture {
        append(test_state.capture, output);
    } else {
        print("%", output);
    }
}

// A failure that shows the response and the request behind it. `focus` names a header to show
// besides the usual ones.
fail_response :: (loc: Source_Code_Location, headline: string, response: Client_Response, focus := "") {
    builder: String_Builder;

    append(*builder, headline);
    append(*builder, "\n");

    print(*builder, "  request   % %", method_name(response.method), response.url);

    if response.request_body_size > 0 {
        append(*builder, "  ");
        append_shown(*builder, response.request_body, response.request_body_size);
    }

    append(*builder, "\n");

    if response.status == 0 {
        print(*builder, "  response  none: %", response.reason);

        record_failure(loc, builder_to_string(*builder,, temp));

        return;
    }

    print(*builder, "  response  %", status_label(response.status));

    for response.headers {
        if shown_header(it.name, focus) print(*builder, "\n            %: %", it.name, it.value);
    }

    append(*builder, "\n            ");

    body, problem := checked_body(response);

    if problem.count && response.source && response.source.sample.count {
        // The test read it already: the start was kept.
        append_shown(*builder, string.{ response.source.sample.count, response.source.sample.data }, response.source.sample_total);
    } else if problem.count {
        print(*builder, "(the body is not available: %)", problem);
    } else if body.count == 0 {
        append(*builder, "(no body)");
    } else {
        append_shown(*builder, body, body.count);
    }

    record_failure(loc, builder_to_string(*builder,, temp));
}

SHOWN_BODY :: 400;

// `text`, cut at SHOWN_BODY bytes, or a note when it is not text. `size` is the full size when
// `text` is only the start.
append_shown :: (builder: *String_Builder, text: string, size: int) {
    for text {
        if it < #char "\t" || (it > #char "\r" && it < 32) {
            print(builder, "<% bytes of binary data>", size);

            return;
        }
    }

    shown := min(text.count, SHOWN_BODY);

    append(builder, slice(text, 0, shown));

    if size > shown print(builder, "... (% more bytes)", size - shown);
}

shown_header :: (name: string, focus: string) -> bool {
    if focus.count && equal_nocase(name, focus) return true;

    return equal_nocase(name, "Content-Type") || equal_nocase(name, "Location") || equal_nocase(name, "Allow") || equal_nocase(name, "WWW-Authenticate") || equal_nocase(name, "Retry-After") || equal_nocase(name, "ETag") || equal_nocase(name, "Set-Cookie");
}
