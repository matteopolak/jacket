// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// Extensions/Http and Extensions/Testing in one program: `run_tests`, `Test_Case` and `expect`
// are one declaration each, and `run_tests` counts Testing's checks and this module's alike.
#import "Basic";
#import "Extensions/Http";
#import "Extensions/Testing";

holds :: () {
    expect(1 + 1 == 2);
    expect_near(0.1 + 0.2, 0.3, 0.0001);
}

near :: () {
    expect_near(1, 2, 0.1);
}

response :: () {
    app: App;
    defer free(*app);

    api := test_client(*app);

    expect_status(get(api, "/missing"), 200);
}

main :: () {
    cases := Test_Case.[.{ "holds", holds }, .{ name = "near", run = near }, .{ "response", response }];

    run_tests(cases);
}

//= exit 1
//= stdout
//| test holds ... ok
//| test near ... FAILED
//| test response ... FAILED
//|
//| 1 passed, 2 failed, 0 skipped
