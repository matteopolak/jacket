// Signals, memos, effects and scopes, with no window. The test runner's leak check covers
// ownership: every test ends by freeing its `Reactive`, and anything still allocated fails it.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Probe :: struct {
        a: *Signal(int);
        b: *Signal(int);
        runs: int;
        seen: int;
        memo_runs: int;
        text: string;
    }

    start :: () -> Reactive {
        r: Reactive;
        r.quiet = true;
        return r;
    }

    a_signal_reads_and_writes_its_value :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        s := signal(5);

        expect_equal(get(s), 5);
        set(s, 9);
        expect_equal(get(s), 9);
        expect_equal(peek(s), 9);
    } @test

    an_effect_runs_once_when_created_and_again_after_flush :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        effect(*p, (p: *Probe) {
            p.seen = get(p.a);
            p.runs += 1;
        });

        expect_equal(p.runs, 1);
        expect_equal(p.seen, 1);

        set(p.a, 2);
        expect_equal(p.runs, 1); // set only marks; flush runs
        flush();
        expect_equal(p.runs, 2);
        expect_equal(p.seen, 2);

        flush();
        expect_equal(p.runs, 2);
    } @test

    setting_an_equal_value_does_nothing :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(3);
        effect(*p, (p: *Probe) {
            get(p.a);
            p.runs += 1;
        });
        set(p.a, 3);
        flush();
        expect_equal(p.runs, 1);
    } @test

    many_writes_before_a_flush_run_the_effect_once :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(0);
        p.b = signal(0);
        effect(*p, (p: *Probe) {
            p.seen = get(p.a) + get(p.b);
            p.runs += 1;
        });
        set(p.a, 1);
        set(p.b, 2);
        set(p.a, 3);
        flush();
        expect_equal(p.runs, 2);
        expect_equal(p.seen, 5);
    } @test

    an_effect_follows_only_the_signals_its_last_run_read :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(0); // the switch
        p.b = signal(10);
        effect(*p, (p: *Probe) {
            p.runs += 1;
            if get(p.a) == 0 p.seen = get(p.b);
            else p.seen = -1;
        });

        set(p.b, 11);
        flush();
        expect_equal(p.runs, 2);
        expect_equal(p.seen, 11);

        set(p.a, 1);
        flush();
        expect_equal(p.runs, 3);
        expect_equal(p.seen, -1);

        set(p.b, 12); // no longer read
        flush();
        expect_equal(p.runs, 3);
    } @test

    peek_does_not_subscribe :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        effect(*p, (p: *Probe) {
            p.seen = peek(p.a);
            p.runs += 1;
        });
        set(p.a, 2);
        flush();
        expect_equal(p.runs, 1);
    } @test

    a_memo_is_lazy_and_computes_once_for_many_readers :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(2);
        double := memo(*p, (p: *Probe) -> int {
            p.memo_runs += 1;
            return get(p.a) * 2;
        });

        expect_equal(p.memo_runs, 0);

        expect_equal(get(double), 4);
        expect_equal(get(double), 4);
        expect_equal(p.memo_runs, 1);

        set(p.a, 5);
        expect_equal(p.memo_runs, 1);
        expect_equal(get(double), 10);
        expect_equal(get(double), 10);
        expect_equal(p.memo_runs, 2);
    } @test

    two_effects_reading_one_memo_compute_it_once_per_change :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        double := memo(*p, (p: *Probe) -> int {
            p.memo_runs += 1;
            return get(p.a) * 2;
        });

        Reader :: struct {
            memo: *Memo(int);
            total: int;
        }

        one := Reader.{ memo = double };
        two := Reader.{ memo = double };

        effect(*one, (x: *Reader) {
            x.total = get(x.memo);
        });
        effect(*two, (x: *Reader) {
            x.total = get(x.memo) + 100;
        });
        expect_equal(p.memo_runs, 1);

        set(p.a, 4);
        flush();
        expect_equal(p.memo_runs, 2);
        expect_equal(one.total, 8);
        expect_equal(two.total, 108);
    } @test

    a_memo_that_recomputes_to_the_same_value_does_not_wake_readers :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(3);
        sign := memo(*p, (p: *Probe) -> int {
            if get(p.a) > 0 return 1;
            return -1;
        });

        Reader :: struct {
            memo: *Memo(int);
            runs: int;
        }

        reader := Reader.{ memo = sign };

        effect(*reader, (x: *Reader) {
            get(x.memo);
            x.runs += 1;
        });

        set(p.a, 7);
        flush();
        expect_equal(reader.runs, 1);

        set(p.a, -2);
        flush();
        expect_equal(reader.runs, 2);
    } @test

    a_diamond_runs_the_effect_once :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        left := memo(*p, (p: *Probe) -> int {
            return get(p.a) + 1;
        });
        right := memo(*p, (p: *Probe) -> int {
            return get(p.a) * 10;
        });

        Join :: struct {
            left: *Memo(int);
            right: *Memo(int);
            runs: int;
            total: int;
        }

        join := Join.{ left = left, right = right };

        effect(*join, (j: *Join) {
            j.total = get(j.left) + get(j.right);
            j.runs += 1;
        });
        expect_equal(join.total, 12);

        set(p.a, 2);
        flush();
        expect_equal(join.runs, 2);
        expect_equal(join.total, 23);
    } @test

    string_signals_and_memos_own_their_text :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        name := signal("ada");
        upper := memo(name, (n: *Signal(string)) -> string {
            return tprint("<%>", get(n));
        });

        expect_equal(get(upper), "<ada>");
        set(name, copy_string("grace",, temp));
        expect_equal(get(upper), "<grace>");
        expect_equal(get(name), "grace");
    } @test

    freeing_a_scope_stops_its_effects_and_runs_cleanups :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        inner := scope();

        push_scope(inner);
        effect(*p, (p: *Probe) {
            get(p.a);
            p.runs += 1;
            on_cleanup(p, (p: *Probe) {
                p.seen += 1;
            });
        });
        pop_scope();

        expect_equal(p.runs, 1);
        expect_equal(p.seen, 0);

        set(p.a, 2);
        flush();
        expect_equal(p.runs, 2);
        expect_equal(p.seen, 1); // the first run's cleanup ran before the second run

        free(inner);
        expect_equal(p.seen, 2);
        set(p.a, 3);
        flush();
        expect_equal(p.runs, 2);
    } @test

    what_an_effect_creates_is_disposed_when_it_runs_again :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        Outer :: struct {
            trigger: *Signal(int);
            inner_source: *Signal(int);
            outer_runs: int;
            inner_runs: int;
        }

        o: Outer;
        o.trigger = signal(0);
        o.inner_source = signal(0);

        effect(*o, (o: *Outer) {
            get(o.trigger);
            o.outer_runs += 1;
            effect(o, (o: *Outer) {
                get(o.inner_source);
                o.inner_runs += 1;
            });
        });

        set(o.trigger, 1);
        flush();
        expect_equal(o.outer_runs, 2);
        expect_equal(o.inner_runs, 2);

        // Only the newest inner effect is alive, so one change runs one inner effect.
        set(o.inner_source, 1);
        flush();
        expect_equal(o.inner_runs, 3);
    } @test

    scoped_new_memory_dies_with_the_scope :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        inner := scope();

        push_scope(inner);
        // jailint: allow(leaked_allocation): the scope owns it and frees it when it is freed
        cell := scoped_new(int);
        cell.* = 4;
        pop_scope();
        free(inner); // the leak check fails the test if `cell` survives
    } @test

    freeing_a_scope_unsubscribes_the_readers_of_its_signals :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        inner := scope();

        push_scope(inner);
        p.a = signal(1);
        pop_scope();
        reader := effect(*p, (p: *Probe) {
            get(p.a);
            p.runs += 1;
        });

        free(inner);
        flush();
        expect_equal(p.runs, 1);
        free(reader);
    } @test

    freeing_a_signal_unsubscribes_its_readers_and_frees_it :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        reader := effect(*p, (p: *Probe) {
            get(p.a);
            p.runs += 1;
        });

        free(p.a);
        flush();
        expect_equal(p.runs, 1);
        expect_equal(r.root.owned.count, 1); // only the effect is left in the root scope
        free(reader);
    } @test

    freeing_a_memo_unsubscribes_its_readers_and_frees_it :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(2);
        double := memo(*p, (p: *Probe) -> int {
            return get(p.a) * 2;
        });

        expect_equal(get(double), 4);

        free(double);
        expect_equal(p.a.observers.count, 0);
        expect_equal(r.root.owned.count, 1); // only the signal is left in the root scope
    } @test

    a_memo_that_reads_itself_is_reported :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        Loop :: struct {
            self: *Memo(int);
        }

        loop: Loop;
        loop.self = memo(*loop, (l: *Loop) -> int {
            return get(l.self) + 1;
        }, "counter");
        get(loop.self);

        found := errors(*r);

        expect_equal(found.count, 1);
        expect(found[0].kind == .MEMO_CYCLE);
        expect(contains_text(found[0].message, "counter"));
    } @test

    two_memos_that_read_each_other_are_reported_with_the_path :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        Pair :: struct {
            first: *Memo(int);
            second: *Memo(int);
        }

        pair: Pair;
        pair.first = memo(*pair, (p: *Pair) -> int {
            return get(p.second);
        }, "first");
        pair.second = memo(*pair, (p: *Pair) -> int {
            return get(p.first);
        }, "second");
        get(pair.first);

        found := errors(*r);

        expect_equal(found.count, 1);
        expect(found[0].kind == .MEMO_CYCLE);
        expect(contains_text(found[0].message, "first"));
        expect(contains_text(found[0].message, "second"));
    } @test

    // Ours: the new value of a string signal, or the new text of a node, may be part of the old one.
    a_string_may_be_set_to_a_slice_of_itself :: () {
        r := start();

        defer free(*r);

        push_reactive(*r);
        defer pop_reactive();

        value := signal("> keep this, all of it");
        text := peek(value);

        set(value, string.{ text.count - 2, text.data + 2 });
        expect_equal(peek(value), "keep this, all of it");

        ui := headless();

        defer free(*ui);
        push_ui(*ui);
        node := label("> keep this, all of it");

        set_text(node, .{ node.text.count - 2, node.text.data + 2 });
        expect_equal(node.text, "keep this, all of it");
        pop_ui();
    } @test

    setting_a_signal_inside_a_memo_is_reported_and_dropped :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(1);
        bad := memo(*p, (p: *Probe) -> int {
            set(p.a, 99);
            return 0;
        });

        get(bad);

        found := errors(*r);

        expect_equal(found.count, 1);
        expect(found[0].kind == .WRITE_IN_MEMO);
        expect_equal(peek(p.a), 1);
    } @test

    an_effect_that_keeps_waking_itself_is_stopped_and_reported :: () {
        r := start();

        push_reactive(*r);
        defer pop_reactive();
        defer free(*r);

        p: Probe;
        p.a = signal(0);
        effect(*p, (p: *Probe) {
            p.runs += 1;
            set(p.a, get(p.a) + 1);
        }, "ticker");
        flush();

        found := errors(*r);

        expect_equal(found.count, 1);
        expect(found[0].kind == .EFFECT_LOOP);
        expect(contains_text(found[0].message, "ticker"));
        expect(p.runs < 100);

        clear_errors(*r);
        expect_equal(errors(*r).count, 0);
    } @test

    contains_text :: (text: string, needle: string) -> bool {
        if needle.count > text.count return false;

        for 0..text.count - needle.count {
            if string.{ needle.count, text.data + it } == needle return true;
        }

        return false;
    }
}
