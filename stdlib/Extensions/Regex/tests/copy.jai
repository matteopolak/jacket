// `Regex.clone` shares the compiled pattern: it gives everything back whatever the order of the frees, and clones searched from
// several threads at once agree with the original.
// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
#import "Basic";
T :: #import "Thread";
Regex :: #import "Extensions/Regex";
#load "../../test-support/counting-allocator.jai";

PATTERN :: "(?i)\\b(\\w+)ing\\b|(?<number>[0-9]{3})-[0-9]+";
LINES :: string.["Running late", "call 555-1234 now", "naïve jumping über 12-3", "no match here", "ÉCOLE singing 007-99", "x"];

// How many matches the pattern finds in all the lines, `rounds` times over.
count_matches :: (re: *Regex.Regex, rounds: int) -> int {
    total: int;

    for 1..rounds {
        for line: LINES {
            matches := Regex.find_all(re, line);

            total += matches.count;
            array_free(matches);

            caps, found := Regex.captures(re, line);

            if found {
                total += 1;
                array_free(caps.slots);
            }
        }
    }

    return total;
}

Job :: struct {
    re: Regex.Regex;
    rounds: int;
    total: int;
}

search_thread :: (thread: *T.Thread) -> s64 {
    job := cast(*Job) thread.data;

    job.total = count_matches(*job.re, job.rounds);

    return 0;
}

free_in_order :: (order: [] int) {
    original, error_ok := Regex.compile(PATTERN);
    ok := error_ok.kind == .NONE;

    assert(ok);

    regexes: [4] Regex.Regex;

    regexes[0] = original;
    regexes[1] = Regex.copy(*original);
    regexes[2] = Regex.copy(*original);
    regexes[3] = Regex.copy(*regexes[1]); // a clone of a clone

    expected := count_matches(*original, 1);

    for index: order {
        assert(count_matches(*regexes[index], 1) == expected);
        Regex.free(*regexes[index]);
        assert(regexes[index].engine == null);
    }
}

main :: () {
    tally: Tally;
    scoped := context;

    scoped.allocator = .{ tally_proc, *tally };

    push_context scoped {
        // The original first, last and in the middle; every regex is searched before it is freed.
        free_in_order(.[0, 1, 2, 3]);
        free_in_order(.[3, 2, 1, 0]);
        free_in_order(.[1, 0, 3, 2]);
    }

    assert(tally.outstanding == 0, "% allocations left", tally.outstanding);

    // Threads, each with its own clone, searching at the same time.
    THREADS :: 8;
    original, error_ok := Regex.compile(PATTERN);
    ok := error_ok.kind == .NONE;

    assert(ok);

    expected := count_matches(*original, 200);
    jobs: [THREADS] Job;
    threads: [THREADS] T.Thread;

    for *job, i: jobs {
        job.re = Regex.copy(*original);
        job.rounds = 200;
        assert(T.thread_init(*threads[i], search_thread));
        threads[i].data = job;
    }

    for *threads T.thread_start(it);

    for *job, i: jobs {
        assert(T.thread_is_done(*threads[i], -1));
        T.thread_deinit(*threads[i]);
        assert(job.total == expected, "thread % found % matches, expected %", i, job.total, expected);
        Regex.free(*job.re);
    }

    Regex.free(*original);
    print("ok\n");
}

//= stdout
//| ok
