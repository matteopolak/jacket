#import "Basic";

Settings :: struct {
    callback := read_count;
    count: s64;
    owner: *Settings = *settings;
}

settings: Settings;

read_count :: () -> s64 {
    return settings.count;
}

main :: () {
    assert(settings.owner == *settings);
    assert(settings.callback() == 0);
    settings.count = 42;
    assert(settings.callback() == 42);
    print("ok\n");
}
// Cites: [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:17:35], [@valigo-2026-05-19-world-not-ready-jai, 0:30:26]
