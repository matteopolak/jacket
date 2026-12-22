// A static pattern too large to finish at compile time builds its tables as it is searched. Threads that start with it at the
// same moment, and go on searching together, all find what one thread finds.
// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
#import "Basic";
#import "Atomics";
T :: #import "Thread";
Regex :: #import "Extensions/Regex";

Words :: Regex.Static("(?<first>\\w+)\\s+\\w+@\\w+");
Email :: Regex.Static("(?<user>\\w+)@(?<host>\\w+)\\.\\w+");

LINES :: string.["-- héllo wörld@ünï --", "ab cd@ef gh ij@kl", "no address", "Ωmega  πi@τau x y@z", "日本 語@漢字", "naïve ÉCOLE@Ñandú.com"];
ROUNDS :: 50;

started: s32;

// The length of everything the searches of all the lines return.
search_lines :: () -> int {
    total: int;

    for line: LINES {
        words, found := Regex.captures(Words, line);
        if found total += words.first.count;

        matches := Regex.find_all(Words, line);
        for matches total += it.text.count * 10;

        array_free(matches);

        replaced := Regex.replace_all(Email, line, "<$host>");

        total += replaced.count * 100;
        free(replaced);

        email, whole := Regex.parse(Email, "wörld@ünï.org");
        if whole total += email.host.count * 1000;
    }

    return total;
}

search_thread :: (thread: *T.Thread) -> s64 {
    total := cast(*int) thread.data;

    // Every thread is running before the first search, which builds the engines.
    atomic_increment(*started);
    while atomic_read(*started) < THREADS {}

    for 1..ROUNDS total.* += search_lines();

    return 0;
}

THREADS :: 8;

main :: () {
    totals: [THREADS] int;
    threads: [THREADS] T.Thread;

    for *threads {
        assert(T.thread_init(it, search_thread));
        it.data = *totals[it_index];
    }

    for *threads T.thread_start(it);

    for *threads {
        assert(T.thread_is_done(it, -1));
        T.thread_deinit(it);
    }

    // What this thread finds alone, with the tables built.
    expected := search_lines() * ROUNDS;
    for totals assert(it == expected, "thread % counted %, expected %", it_index, it, expected);

    print("ok\n");
}

//= stdout
//| ok
