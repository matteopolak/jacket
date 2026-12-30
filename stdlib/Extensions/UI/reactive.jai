// Signals, memos, effects and scopes: the reactive core under the UI. See docs/extensions/ui-reactive.md.
//
// Everything is one heap allocation owned by the scope that was current when it was made. `set`
// marks readers stale; `flush` runs the stale effects.
//
// ```jai
// #import "Basic";
// reactive: Reactive;
// reactive.quiet = true;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// count := signal(1);
// double := memo(count, (c: *Signal(int)) -> int {
//     return get(c) * 2;
// });
// assert(get(double) == 2);
// set(count, 4);
// assert(get(double) == 8);
// ```

// What a mistake in the reactive graph was.
Reactive_Error_Kind :: enum u8 {
    MEMO_CYCLE; // a memo read itself, directly or through other memos
    WRITE_IN_MEMO; // a memo's procedure set a signal
    EFFECT_LOOP; // an effect kept making itself stale during one `flush`
}

// One reported mistake. `message` names the memos or the effect involved and is owned by the
// `Reactive`.
Reactive_Error :: struct {
    kind: Reactive_Error_Kind;
    message: string;
}

// The reactive graph of one UI, or of a test. Make one as a plain value and make it current with
// `push_reactive`; `free` disposes everything still in it. A `UI_State` has its own.
//
// ```jai
// reactive: Reactive;
// reactive.quiet = true; // do not log reported errors
// push_reactive(*reactive);
// count := signal(0);
// pop_reactive();
// free(*reactive);
// ```
Reactive :: struct {
    quiet: bool; // reported errors are kept but not logged
    computations: int; // memo and effect runs since the `Reactive` was made

    root: Cell;
    current: *Cell; // the computation whose reads are being tracked
    owner: *Cell; // the scope that owns what is created now
    owners: [..] *Cell; // `push_scope` stack
    stack: [..] *Cell; // computations running, outermost first
    queue: [..] *Cell; // stale effects, shallowest first
    errors: [..] Reactive_Error;
    flushing: bool;
    flush_id: int;
    outers: [PUSH_DEPTH] *Reactive; // what was current at each `push_reactive`, innermost last
    pushed: int;
    pool: Small_Pool; // where cells, and the arrays they own, are made
}

#add_context reactive: *Reactive;

// A value that can change. Make one with `signal`.
Signal :: struct(T: Type) {
    using #as cell: Cell;
    value: T;
}

// A value derived from other values, computed when read and only if an input changed. Make one with
// `memo`.
Memo :: struct(T: Type) {
    using #as cell: Cell;
    value: T;
    fn: (data: *void) -> T;
    data: *void;
}

// A procedure that runs again when what it read changes. Make one with `effect`.
Effect :: struct {
    using #as cell: Cell;
    fn: (data: *void);
    data: *void;
}

// Owns what is created while it is current. Make one with `scope`.
Scope :: struct {
    using #as cell: Cell;
}

// How many times one `Reactive` or UI can be pushed while it is already pushed.
PUSH_DEPTH :: 16;

// Make `reactive` the one that `signal` and the rest use, until `pop_reactive`.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// assert(context.reactive == *reactive);
// pop_reactive();
// ```
push_reactive :: (reactive: *Reactive) {
    assert(reactive.pushed < PUSH_DEPTH, "push_reactive is nested too deeply");
    reactive.outers[reactive.pushed] = context.reactive;
    reactive.pushed += 1;
    reactive.root.reactive = reactive;
    context.reactive = reactive;
}

// Restore the `Reactive` that was current before the matching `push_reactive`.
pop_reactive :: () {
    current := context.reactive;
    current.pushed -= 1;
    context.reactive = current.outers[current.pushed];
}

// Dispose everything in `reactive` and release it.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// signal(1);
// pop_reactive();
// free(*reactive);
// ```
free :: (reactive: *Reactive) {
    reactive.root.reactive = reactive;
    dispose_contents(*reactive.root);

    for reactive.errors free(it.message.data);

    array_free(reactive.errors);
    array_free(reactive.queue);
    array_free(reactive.stack);
    array_free(reactive.owners);
    array_free(reactive.root.owned);
    array_free(reactive.root.cleanups);

    // A `Reactive` freed while still pushed must still pop back to where it came from.
    outers := reactive.outers;
    pushed := reactive.pushed;

    pool_release(*reactive.pool);

    reactive.* = .{};
    reactive.outers = outers;
    reactive.pushed = pushed;
}

// A new signal holding `value`, owned by the current scope. A string is copied.
//
// - value: the first value.
// - name: names the signal in reported errors.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// label := signal("one");
// set(label, "two");
// assert(get(label) == "two");
// ```
signal :: (value: $T, name: string = "") -> *Signal(T) {
    r := context.reactive;

    assert(r != null, "signal needs a current Reactive: call push_reactive first");

    s := pool_new(*r.pool, Signal(T));

    adopt(r, s, .SIGNAL, name);
    assign(*s.value, value);

    #if T == string {
        s.release = (cell: *Cell) {
            free((cast(*Signal(string)) cell).value.data);
        };
    }

    return s;
}

// The signal's value. Inside a memo, an effect or a tracked paint or layout, the reader depends on
// the signal from then on. A string stays valid until the signal is next set.
get :: (s: *Signal($T)) -> T {
    track(s.reactive, s);
    return s.value;
}

// The signal's value, without making the reader depend on it.
peek :: (s: *Signal($T)) -> T {
    return s.value;
}

// Store a new value. Equal values do nothing; otherwise every reader is marked stale and the
// effects among them run on the next `flush`. A string is copied. A memo may not call this.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// n := signal(1);
// set(n, 2);
// assert(peek(n) == 2);
// ```
set :: (s: *Signal($T), value: T) {
    r := s.reactive;

    if r.current && r.current.kind == .MEMO {
        report(r, .WRITE_IN_MEMO, tprint("a signal was set inside memo \"%\"", describe(r.current)));
        return;
    }

    if same(s.value, value) return;

    assign(*s.value, value);

    for s.observers mark(r, it, .DIRTY);
}

// A new memo, owned by the current scope. `fn(data)` computes it; it runs when first read and again
// when read after a signal or memo it read has changed. When it recomputes to an equal value,
// whatever read it stays as it was.
//
// - data: passed to `fn`.
// - fn: computes the value. It reads signals with `get`.
// - name: names the memo in reported errors.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// a := signal(2);
// b := signal(3);
// Pair :: struct {
//     a: *Signal(int);
//     b: *Signal(int);
// }
// pair := Pair.{ a, b };
// sum := memo(*pair, (p: *Pair) -> int {
//     return get(p.a) + get(p.b);
// });
// assert(get(sum) == 5);
// ```
memo :: (data: *$D, fn: (*D) -> $T, name: string = "") -> *Memo(T) {
    r := context.reactive;

    assert(r != null, "memo needs a current Reactive: call push_reactive first");

    m := pool_new(*r.pool, Memo(T));

    adopt(r, m, .MEMO, name);
    m.state = .DIRTY;
    m.fn = cast((data: *void) -> T) fn;
    m.data = data;
    m.compute = (cell: *Cell) -> bool {
        return memo_step(cast(*Memo(T)) cell);
    };

    #if T == string {
        m.release = (cell: *Cell) {
            free((cast(*Memo(string)) cell).value.data);
        };
    }

    return m;
}

// The memo's value, computed first if an input changed. The reader depends on it. A cycle is
// reported and the last value returned.
get :: (m: *Memo($T)) -> T {
    r := m.reactive;

    if m.running {
        report_cycle(r, m);
        return m.value;
    }

    update_if_necessary(r, m);
    track(r, m);

    return m.value;
}

// The memo's value without making the reader depend on it.
peek :: (m: *Memo($T)) -> T {
    if m.running return m.value;

    update_if_necessary(m.reactive, m);
    return m.value;
}

// A new effect, owned by the current scope. `fn(data)` runs now, and again on a `flush` after
// anything it read has changed. What it created on its last run is disposed first.
//
// - data: passed to `fn`.
// - fn: the work. It reads signals with `get`.
// - name: names the effect in reported errors.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// n := signal(0);
// seen := 0;
// Watch :: struct {
//     n: *Signal(int);
//     seen: *int;
// }
// watch := Watch.{ n, *seen };
// effect(*watch, (w: *Watch) {
//     w.seen.* = get(w.n);
// });
// set(n, 7);
// flush();
// assert(seen == 7);
// ```
effect :: (data: *$D, fn: (*D), name: string = "") -> *Effect {
    r := context.reactive;

    assert(r != null, "effect needs a current Reactive: call push_reactive first");

    e := pool_new(*r.pool, Effect);

    adopt(r, e, .EFFECT, name);
    e.state = .DIRTY;
    e.fn = cast((data: *void)) fn;
    e.data = data;
    e.compute = (cell: *Cell) -> bool {
        e := cast(*Effect) cell;
        e.fn(e.data);
        return false;
    };

    update_if_necessary(r, e);

    return e;
}

// A new scope, owned by the current scope. Make it current with `push_scope`; `free` frees
// everything created in it.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// inner := scope();
// push_scope(inner);
// signal(1);
// pop_scope();
// free(inner);
// ```
scope :: (name: string = "") -> *Scope {
    r := context.reactive;

    assert(r != null, "scope needs a current Reactive: call push_reactive first");

    s := pool_new(*r.pool, Scope);

    adopt(r, s, .SCOPE, name);

    return s;
}

// Make `target` the owner of what is created next, until `pop_scope`.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// inner := scope();
// push_scope(inner);
// signal(1); // owned by `inner`
// pop_scope();
// ```
push_scope :: (target: *Scope) {
    r := target.reactive;
    array_add(*r.owners, r.owner);
    r.owner = target;
}

// Go back to the owner that was current before the matching `push_scope`.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// inner := scope();
// push_scope(inner);
// pop_scope();
// assert(context.reactive.owner == null);
// ```
pop_scope :: () {
    r := context.reactive;
    r.owner = pop(*r.owners);
}

// Free a scope and everything created in it, newest first, running their cleanups. Whatever read
// a signal or memo that is freed stops depending on it. Freeing null does nothing. Do not free a
// scope from inside a computation it owns.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// inner := scope();
// push_scope(inner);
// signal(1);
// pop_scope();
// free(inner);
// ```
free :: (s: *Scope) {
    dispose_cell(s);
}

// Free a signal before its scope does. Whatever read it stops depending on it.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// count := signal(1);
// free(count);
// ```
free :: (s: *Signal($T)) {
    dispose_cell(s);
}

// Free a memo before its scope does. Whatever read it stops depending on it, and it stops
// depending on what it read.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// base := signal(2);
// Source :: struct {
//     base: *Signal(int);
// }
// source := Source.{ base };
// double := memo(*source, (s: *Source) -> int {
//     return get(s.base) * 2;
// });
// free(double);
// ```
free :: (m: *Memo($T)) {
    dispose_cell(m);
}

// Free an effect and everything it created on its last run. It does not run again.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// Watch :: struct {
//     runs: int;
// }
// watch: Watch;
// run := effect(*watch, (w: *Watch) {
//     w.runs += 1;
// });
// free(run);
// assert(watch.runs == 1);
// ```
free :: (e: *Effect) {
    dispose_cell(e);
}

// Run `proc(data)` when the current scope or effect run is disposed or runs again. Cleanups of one
// owner run newest first.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// closed := false;
// inner := scope();
// push_scope(inner);
// on_cleanup(*closed, (c: *bool) {
//     c.* = true;
// });
// pop_scope();
// free(inner);
// assert(closed);
// ```
on_cleanup :: (data: *$D, proc: (*D)) {
    r := context.reactive;
    array_add(*owner_of(r).cleanups, .{ cast((data: *void)) proc, data });
}

// Zeroed memory for one `T`, freed when the current scope or effect run is disposed or runs again.
// It holds plain data; register `on_cleanup` for anything the data points to.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// counter := scoped_new(int);
// counter.* += 1;
// ```
scoped_new :: ($T: Type) -> *T {
    item := pool_new(*context.reactive.pool, T);
    erased: *void = item;

    on_cleanup(erased, (item: *void) {
        pool_free(item);
    });

    return item;
}

// Run every effect that is stale, shallowest first, until none is. Each effect runs at most once
// per round. An effect that keeps making itself stale is reported as `.EFFECT_LOOP` and stopped.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
// flush(); // nothing stale: nothing runs
// ```
flush :: () {
    flush(context.reactive);
}

// Run every stale effect of `r`, as `flush()` does for the current one.
//
// - r: the reactive graph whose stale effects run.
flush :: (r: *Reactive) {
    if r.flushing return;

    r.flushing = true;
    defer r.flushing = false;
    r.flush_id += 1;

    while r.queue.count {
        cell := r.queue[0];
        array_ordered_remove_by_index(*r.queue, 0);
        cell.queued = false;

        update_if_necessary(r, cell);
    }
}

// The errors reported since the last `clear_errors`.
//
// ```jai
// reactive: Reactive;
// reactive.quiet = true;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// assert(errors(*reactive).count == 0);
// ```
errors :: (r: *Reactive) -> [] Reactive_Error {
    return r.errors;
}

// Forget the reported errors.
//
// ```jai
// reactive: Reactive;
// reactive.quiet = true;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// clear_errors(*reactive);
// assert(errors(*reactive).count == 0);
// ```
clear_errors :: (r: *Reactive) {
    for r.errors free(it.message.data);
    array_reset(*r.errors);
}

// Whether any effect is waiting to run.
//
// ```jai
// reactive: Reactive;
// push_reactive(*reactive);
// defer pop_reactive();
// defer free(*reactive);
//
// assert(!pending(*reactive));
// ```
pending :: (r: *Reactive) -> bool {
    return r.queue.count > 0;
}

#scope_module

// Drop the cleanup registered on `owner` for `data`, without running it. For a resource that was
// released early.
forget_cleanup :: (owner: *Cell, data: *void) {
    for owner.cleanups {
        if it.data == data {
            array_ordered_remove_by_index(*owner.cleanups, it_index);
            return;
        }
    }
}

Cell_Kind :: enum u8 {
    SIGNAL;
    MEMO;
    EFFECT;
    SCOPE;
    WATCH; // runs `fn` when what it tracked changed, without tracking again by itself
}

Cell_State :: enum u8 {
    CLEAN;
    CHECK; // an input may have changed
    DIRTY; // an input changed
}

Cleanup :: struct {
    proc: (data: *void);
    data: *void;
}

// What every reactive value starts with.
Cell :: struct {
    kind: Cell_Kind;
    state: Cell_State;
    running: bool;
    queued: bool;
    reported: bool;
    embedded: bool; // lives inside another allocation, which frees it
    reactive: *Reactive;
    owner: *Cell;
    depth: int;
    owned: [..] *Cell;
    cleanups: [..] Cleanup;
    sources: [..] *Cell; // what this read, in read order
    previous: [..] *Cell; // `sources` before the current run
    observers: [..] *Cell;
    compute: (cell: *Cell) -> bool; // returns whether the value changed
    release: (cell: *Cell);
    name: string;
    flush_id: int;
    runs_in_flush: int;
}

// Reads that are tracked by hand, such as a node's paint: the watch is told once when any of them
// changes, and tracks again only when `watch_begin` is called.
Watch :: struct {
    using #as cell: Cell;
    fn: (data: *void);
    data: *void;
    saved: *Cell;
}

// A scope owned by the reactive's root, whatever scope is current. For state that outlives the
// widget that first needed it, such as the signals of a `Text_Edit`.
create_root_scope :: () -> *Scope {
    r := context.reactive;
    r.root.reactive = r;

    s := pool_new(*r.pool, Scope);
    s.kind = .SCOPE;
    s.reactive = r;
    s.owner = *r.root;
    s.depth = 1;
    array_add(*r.root.owned, s);

    return s;
}

// Make a signal that lives inside a larger value, such as a node. `free` unlinks it but does not
// free it, and it has no owner.
embed_signal :: (s: *Signal($T), r: *Reactive, value: T) {
    s.kind = .SIGNAL;
    s.reactive = r;
    s.embedded = true;
    assign(*s.value, value);
}

EFFECT_RUN_LIMIT :: 32;

create_watch :: (data: *$D, fn: (*D)) -> *Watch {
    r := context.reactive;
    w := pool_new(*r.pool, Watch);

    // A watch belongs to the node that tracks with it, which disposes it.
    w.kind = .WATCH;
    w.reactive = r;
    w.name = "watch";
    w.depth = 1;
    w.fn = cast((data: *void)) fn;
    w.data = data;

    return w;
}

// What was read becomes `previous`; the memory `previous` held is reused to record the next run.
swap_sources :: (cell: *Cell) {
    spare := cell.previous;
    cell.previous = cell.sources;
    cell.sources = spare;
    cell.sources.count = 0;
}

watch_begin :: (w: *Watch) {
    r := w.reactive;

    w.state = .CLEAN;
    swap_sources(w);
    w.saved = r.current;
    r.current = w;
}

watch_end :: (w: *Watch) {
    r := w.reactive;

    r.current = w.saved;
    finish_tracking(w);
}

adopt :: (r: *Reactive, cell: *Cell, kind: Cell_Kind, name: string) {
    cell.kind = kind;
    cell.reactive = r;
    cell.name = name;
    allocator := pool_allocator(*r.pool);

    cell.owned.allocator = allocator;
    cell.cleanups.allocator = allocator;
    cell.sources.allocator = allocator;
    cell.previous.allocator = allocator;
    cell.observers.allocator = allocator;
    cell.owner = owner_of(r);
    cell.depth = cell.owner.depth + 1;
    array_add(*cell.owner.owned, cell);
}

owner_of :: (r: *Reactive) -> *Cell {
    if r.owner return r.owner;

    r.root.reactive = r;
    return *r.root;
}

assign :: (target: *$T, value: T) {
    #if T == string {
        old := target.data;

        target.* = copy_string(value); // before the free: `value` may be a part of the old string
        free(old);
    } else {
        target.* = value;
    }
}

same :: (a: $T, b: T) -> bool {
    #if T == string {
        return a == b;
    } else {
        return memcmp(*a, *b, size_of(T)) == 0;
    }
}

memo_step :: (m: *Memo($T)) -> bool {
    value := m.fn(m.data);

    if same(m.value, value) return false;

    assign(*m.value, value);
    return true;
}

dispose_cell :: (cell: *Cell) {
    if !cell return;

    r := cell.reactive;

    assert(!cell.running, "a computation cannot be freed while it runs");

    dispose_contents(cell);

    for cell.sources remove_value(*it.observers, cell);

    for cell.observers remove_value(*it.sources, cell);

    if cell.queued remove_value(*r.queue, cell);

    if cell.owner remove_value(*cell.owner.owned, cell);

    if cell.release cell.release(cell);

    array_free(cell.owned);
    array_free(cell.cleanups);
    array_free(cell.sources);
    array_free(cell.observers);
    array_free(cell.previous);
    if !cell.embedded pool_free(cell);
}

dispose_contents :: (cell: *Cell) {
    while cell.owned.count {
        child := pop(*cell.owned);
        child.owner = null;
        dispose_cell(child);
    }

    while cell.cleanups.count {
        item := pop(*cell.cleanups);
        item.proc(item.data);
    }
}

remove_value :: (array: *[..] *Cell, item: *Cell) {
    for array.* {
        if it == item {
            array_ordered_remove_by_index(array, it_index);
            return;
        }
    }
}

track :: (r: *Reactive, source: *Cell) {
    reader := r.current;

    if !reader || reader == source return;

    for reader.sources if it == source return;

    array_add(*reader.sources, source);

    for reader.previous if it == source return;

    array_add(*source.observers, reader);
}

finish_tracking :: (cell: *Cell) {
    for old: cell.previous {
        if !array_find(cell.sources, old) remove_value(*old.observers, cell);
    }

    array_reset_keeping_memory(*cell.previous);
}

mark :: (r: *Reactive, cell: *Cell, state: Cell_State) {
    if cell.state >= state return;

    was_clean := cell.state == .CLEAN;

    cell.state = state;

    if !was_clean return;

    if cell.kind == .EFFECT || cell.kind == .WATCH {
        enqueue(r, cell);
    } else if cell.kind == .MEMO {
        for cell.observers mark(r, it, .CHECK);
    }
}

enqueue :: (r: *Reactive, cell: *Cell) {
    if cell.queued return;

    cell.queued = true;

    at := r.queue.count;
    while at > 0 && r.queue[at - 1].depth > cell.depth at -= 1;

    array_insert_at(*r.queue, cell, at);
}

update_if_necessary :: (r: *Reactive, cell: *Cell) {
    if cell.state == .CHECK {
        for source: cell.sources {
            if source.kind != .MEMO continue;

            update_if_necessary(r, source);
            if cell.state == .DIRTY break;
        }
    }

    if cell.state == .DIRTY recompute(r, cell);
    else cell.state = .CLEAN;
}

recompute :: (r: *Reactive, cell: *Cell) {
    cell.state = .CLEAN;

    if cell.flush_id != r.flush_id {
        cell.flush_id = r.flush_id;
        cell.runs_in_flush = 0;
    }

    if cell.kind == .EFFECT && cell.runs_in_flush >= EFFECT_RUN_LIMIT {
        if !cell.reported {
            cell.reported = true;
            report(r, .EFFECT_LOOP, tprint("effect \"%\" made itself stale % times in one flush; it is stopped until its inputs change again", describe(cell), EFFECT_RUN_LIMIT));
        }

        return;
    }

    cell.reported = false;
    cell.runs_in_flush += 1;
    r.computations += 1;

    if cell.kind == .WATCH {
        watch := cast(*Watch) cell;
        watch.fn(watch.data);
        return;
    }

    dispose_contents(cell);

    swap_sources(cell);

    outer_current := r.current;
    outer_owner := r.owner;

    array_add(*r.stack, cell);
    r.current = cell;
    r.owner = cell;
    cell.running = true;

    changed := cell.compute(cell);

    cell.running = false;
    r.current = outer_current;
    r.owner = outer_owner;
    pop(*r.stack);

    finish_tracking(cell);

    if changed {
        for cell.observers {
            if it.state == .CHECK it.state = .DIRTY;
        }
    }
}

describe :: (cell: *Cell) -> string {
    if cell.name.count return cell.name;
    if cell.kind == .MEMO return "unnamed memo";
    if cell.kind == .EFFECT return "unnamed effect";
    return "unnamed";
}

report_cycle :: (r: *Reactive, target: *Cell) {
    builder: String_Builder;

    append(*builder, "memo cycle: ");

    started := false;

    for r.stack {
        if it == target started = true;
        if !started continue;

        append(*builder, describe(it));
        append(*builder, " -> ");
    }

    append(*builder, describe(target));

    report(r, .MEMO_CYCLE, builder_to_string(*builder,, temp));
}

report :: (r: *Reactive, kind: Reactive_Error_Kind, message: string) {
    array_add(*r.errors, .{ kind = kind, message = copy_string(message) });

    if r.quiet return;

    text := tprint("UI: %\n", message);
    context.logger(text, context.logger_data, Log_Info.{ common_flags = .WARNING });
}
