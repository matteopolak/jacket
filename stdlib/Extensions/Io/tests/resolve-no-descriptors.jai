// test: only(.LINUX)
// A lookup that cannot open the pipe its helpers answer through says why.
#import "Basic";
#import "POSIX";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run(() {
        before: rlimit;

        assert(getrlimit(RLIMIT_NOFILE, *before) == 0);

        // No descriptor above the three standard ones can be opened.
        none := before;
        none.rlim_cur = 3;
        assert(setrlimit(RLIMIT_NOFILE, *none) == 0);

        _, error := Io.resolve_all("localhost", 80);

        setrlimit(RLIMIT_NOFILE, *before);
        assert(error == .TOO_MANY_OPEN_FILES, "resolving with no descriptor to spare gave %", error);
    });

    print("ok\n");
}

//= stdout
//| ok
