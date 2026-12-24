// Picks a matcher for each search: the lazy DFAs find where a match ends and starts, then the
// one-pass table (patterns that have one), the backtracker (short matches) or the Pike VM fills
// in captures. The Pike VM also takes over when a DFA grows too big.

#scope_module

// Everything a compiled [Regex] searches with: the programs, the forward and reverse DFAs and the
// one-pass table.
Engine :: struct {
    pattern: string;
    program: Program;
    reverse: Program;
    forward: Dfa;
    backward: Dfa;
    onepass: OnePass; // the one-pass capture table, if the pattern has one (onepass.ok)
    fixed_length := -1; // every match is this many bytes long: no need to look for the start
    literals: Literal_Set; // the matches, when the pattern is a short list of literals
    pool: *Memory_Pool.Pool; // holds the parse tree, the programs and this struct; null for an engine built at compile time
    // Copies (`copy_engine`) copy the programs and the one-pass table by value, which shares what they point to, and have DFAs of their own.
    origin: *Engine; // for a copy: the engine whose pool holds the shared parts; null for an engine from `compile`
    refs: s64; // on the origin: the origin itself plus its live copies; the last one to be freed releases the pool
    frozen: bool; // built at compile time: both DFAs are complete and the programs are constants
    owner: *Static_Engines; // for a static pattern built at run time: where the engine goes back to after a search
    next_idle: *Engine;
}

// Builds the engine for `pattern`. The parse tree, the programs and the engine itself are allocated from a pool of their own
// (`Engine.pool`), so `free` can give them all back at once.
build_engine :: (pattern: string, options: Regex_Options) -> *Engine, bool, Regex_Error {
    pool := New(Memory_Pool.Pool);

    Memory_Pool.set_allocators(pool);

    engine, ok, error := build_programs(pool, pattern, options);
    if !ok {
        // The message may live in the pool: copy it out before the pool goes.
        error.message = copy_temporary_string(error.message);
        Memory_Pool.release(pool);
        free(pool);

        return null, false, error;
    }

    engine.pool = pool;
    engine.refs = 1;

    dfa_init(*engine.forward, *engine.program, false);
    dfa_init(*engine.backward, *engine.reverse, true);
    engine.onepass = onepass_build(*engine.program, ONEPASS_STATE_LIMIT);
    engine.fixed_length = fixed_length(*engine.program);
    push_allocator(Memory_Pool.pool_allocator_proc, pool);
    engine.literals = literals_of(*engine.program);

    return engine, true, .{};
}

// An engine that shares the programs of `origin`, whose `refs` already counts it, and has search tables of its own.
copy_engine :: (origin: *Engine) -> *Engine {
    engine := New(Engine);
    engine.pattern = origin.pattern;
    engine.program = origin.program;
    engine.reverse = origin.reverse;
    engine.onepass = origin.onepass;
    engine.fixed_length = origin.fixed_length;
    engine.literals = origin.literals;
    engine.origin = origin;

    dfa_init(*engine.forward, *engine.program, false);
    dfa_init(*engine.backward, *engine.reverse, true);

    return engine;
}

// Parses the pattern and compiles both programs into an engine, allocating all of it from `pool`.
build_programs :: (pool: *Memory_Pool.Pool, pattern: string, options: Regex_Options) -> *Engine, bool, Regex_Error {
    scratch := context.allocator;

    push_allocator(Memory_Pool.pool_allocator_proc, pool);

    parsed := parse_pattern(pattern, options);
    if !parsed.ok return null, false, .{ parsed.kind, parsed.error, parsed.offset };

    engine := New(Engine);
    engine.pattern = pattern;
    ok: bool;
    message: string;
    engine.program, ok, message = compile_program(*parsed, false, scratch);
    if !ok return null, false, .{ .TOO_LARGE, message, 0 };

    engine.reverse, ok, message = compile_program(*parsed, true, scratch);
    if !ok return null, false, .{ .TOO_LARGE, message, 0 };

    return engine, true, .{};
}

// The leftmost-first match at or after `start`: its start and end, or end -1. An empty match never
// splits a UTF-8 character. `earliest` only
// promises to say whether there is one (the end may be early and the start is not computed).
find_span :: (engine: *Engine, text: string, start: int, earliest := false) -> start: int, end: int {
    from := start;

    while true {
        s, e := find_bytes_span(engine, text, from, earliest);
        // With `earliest`, `s` is not known: the whole match has to be, to tell an empty one.
        if earliest && e >= 0 && !is_boundary(text, e) s, e = find_bytes_span(engine, text, from);
        if e < 0 || s != e || is_boundary(text, e) return s, e;

        from = e + 1;
    }

    return -1, -1;
}

// [find_span] over bytes, where an empty match may be inside a character.
find_bytes_span :: (engine: *Engine, text: string, start: int, earliest := false) -> start: int, end: int {
    if start < 0 || start > text.count return -1, -1;

    program := *engine.program;
    if program.anchored && start > 0 return -1, -1;

    if engine.literals.ends.count {
        found, s, e := literal_search(engine, text, start);
        if found return s, e;
    }

    end, gave_up := dfa_find_end(*engine.forward, text, start, program.anchored, earliest);
    if !gave_up {
        if end < 0 return -1, -1;
        if earliest return -1, end;
        if program.anchored return start, end; // nothing before `start` to search backward through
        if engine.fixed_length >= 0 return end - engine.fixed_length, end;

        s, gave_up_backward := dfa_find_start(*engine.backward, text, start, end);
        if !gave_up_backward return s, end;
    }

    slots: [2] int;
    if !pike_search(program, text, start, text.count, program.anchored, slots) return -1, -1;

    return slots[0], slots[1];
}

// The leftmost literal at or after `start`: found is false if the DFA has no way to jump
// between the places one could start, and the search has to go through the DFA instead.
literal_search :: (engine: *Engine, text: string, start: int) -> found: bool, start: int, end: int {
    d := *engine.forward;
    // Without looks, every side has the same start state and the same skip.
    index := START_INDEX(CONTEXT_EDGE, false);
    skip := *d.skips[index];

    if !skip.computed {
        if dfa_start(d, CONTEXT_EDGE, false) == UNKNOWN return false, -1, -1;
        skip = dfa_skip(d, index);
    }

    if skip.state == UNKNOWN || skip.kind == .REQUIRED return false, -1, -1;

    fence := -1;
    i := start;

    while i < text.count {
        at := skip_to(skip, text, i, *fence, checked = false);
        if at < 0 break;

        end := literal_at(*engine.literals, text, at);
        if end >= 0 return true, at, end;

        i = at + 1;
    }

    return true, -1, -1;
}

// The length every match has, or -1 if they differ (or the program is too big to tell).
fixed_length :: (program: *Program) -> int {
    if program.insts.count > MAX_FIXED_LENGTH_INSTS return -1;
    lengths := NewArray(program.insts.count, int,, temp);
    for *lengths it.* = UNSEEN;
    return length_from(program, lengths, program.start);
}

// The leftmost match at or after `start` and its captures, with newly allocated slots.
first_captures :: (engine: *Engine, text: string, start: int) -> Regex_Captures, bool {
    program := *engine.program;

    // An anchored one-pass pattern needs one walk over the text, and no DFA.
    if start == 0 && program.anchored && engine.onepass.ok && program.slot_count <= PREFIX_SLOTS {
        slots, stopped: [PREFIX_SLOTS] int = ---;
        found: [] int = .{ program.slot_count, slots.data };

        if !onepass_prefix(*engine.onepass, text, found, .{ program.slot_count, stopped.data }) return .{}, false;

        caps: Regex_Captures;
        caps.text = text;
        caps.names = program.names;
        caps.slots = NewArray(program.slot_count, int, initialize = false);
        memcpy(caps.slots.data, found.data, found.count * size_of(int));

        return caps, true;
    }

    s, e := find_span(engine, text, start);
    if e < 0 return .{}, false;

    return captures_of(engine, text, s, e), true;
}

// Slots `first_captures` can hold on the stack; patterns with more groups take the general way.
PREFIX_SLOTS :: 64;

// The captures of the match at `s..e` of `text`, with newly allocated slots.
captures_of :: (engine: *Engine, text: string, s: int, e: int) -> Regex_Captures {
    caps: Regex_Captures;
    caps.text = text;
    caps.names = engine.program.names;
    caps.slots = NewArray(engine.program.slot_count, int);
    fill_slots(engine, text, s, e, caps.slots);

    return caps;
}

// Where each group of the match text[s .. e] is.
fill_slots :: (engine: *Engine, text: string, s: int, e: int, slots: [] int) {
    program := *engine.program;
    found: bool;

    if engine.onepass.ok found = onepass_search(*engine.onepass, text, s, e, slots);
    else if backtrack_fits(program, e - s) found = backtrack_search(program, text, s, e, slots);
    else found = pike_search(program, text, s, e, true, slots);

    assert(found && slots[0] == s && slots[1] == e, "Regex: the matchers disagree on `%` in `%`: %..% vs %", engine.pattern, text, s, e, slots);
}

// Runs `body` for each match with `s` and `e` set, following find_all's rules for empty matches.
for_matches :: (the_engine: *Engine, text: string, body: Code) #expand {
    `engine := the_engine;
    pos := 0;
    last_end := -1;

    while pos <= text.count {
        `s, `e := find_span(engine, text, pos);
        if e < 0 break;

        if s == e && s == last_end {
            // Not allowed here: look again one character on.
            pos = s + next_char_size(text, s);
            continue;
        }

        #insert body;
        last_end = e;
        pos = e;
    }
}

// Whether `pos` is at the start of a UTF-8 character or at either end of `text`.
is_boundary :: (text: string, pos: int) -> bool {
    if pos == 0 || pos >= text.count return true;
    return (text[pos] & 0xC0) != 0x80;
}

// The byte length of the character at `pos`; 1 at the end or for invalid UTF-8.
next_char_size :: (text: string, pos: int) -> int {
    if pos >= text.count return 1;
    _, size := decode_utf8(text, pos);
    return size;
}

// Whether `c` has a meaning in a pattern and needs a backslash to match itself.
is_meta :: (c: u8) -> bool {
    if c == {
        case #char "\\"; #through;
        case #char "."; #through;
        case #char "+"; #through;
        case #char "*"; #through;
        case #char "?"; #through;
        case #char "("; #through;
        case #char ")"; #through;
        case #char "|"; #through;
        case #char "["; #through;
        case #char "]"; #through;
        case #char "{"; #through;
        case #char "}"; #through;
        case #char "^"; #through;
        case #char "$"; #through;
        case #char "#"; #through;
        case #char "&"; #through;
        case #char "-"; #through;
        case #char "~";
            return true;
    }

    return false;
}

// Appends `replacement` to `builder` with `$n`, `${name}` and `$$` replaced from `caps`.
expand_replacement :: (builder: *String_Builder, caps: Regex_Captures, replacement: string) {
    i := 0;
    while i < replacement.count {
        c := replacement[i];
        if c != #char "$" || i + 1 >= replacement.count {
            append(builder, c);
            i += 1;
            continue;
        }

        next := replacement[i + 1];
        if next == #char "$" {
            append(builder, #char "$");
            i += 2;
            continue;
        }

        name: string;

        if next == #char "{" {
            close := find_index_from_left(replacement, #char "}", i + 2);
            if close < 0 {
                append(builder, c);
                i += 1;
                continue;
            }

            name = slice(replacement, i + 2, close - i - 2);
            i = close + 1;
        } else {
            end := i + 1;
            while end < replacement.count && (is_word_byte(replacement[end])) end += 1;

            if end == i + 1 {
                append(builder, c);
                i += 1;
                continue;
            }

            name = slice(replacement, i + 1, end - i - 1);
            i = end;
        }

        number, is_number := parse_group_number(name);
        text: string;

        // A group that did not take part expands to nothing.
        if is_number {
            text, _ = group(caps, number);
        } else {
            text, _ = group(caps, name);
        }

        append(builder, text);
    }
}

// Reads `name` as a decimal group number; false when it is not one or too long.
parse_group_number :: (name: string) -> int, bool {
    if name.count == 0 || name.count > MAX_GROUP_NUMBER_DIGITS return 0, false;

    value := 0;

    for name {
        c := it;
        if c < #char "0" || c > #char "9" return 0, false;
        value = value * 10 + cast(int) (c - #char "0");
    }

    return value, true;
}

#scope_file

MAX_FIXED_LENGTH_INSTS :: 10_000;
MAX_GROUP_NUMBER_DIGITS :: 9;

UNSEEN :: -2;
VISITING :: -3;
VARIES :: -1;

// The bytes consumed from `start` to the match, or VARIES. Walks the program depth first with
// its own stack, since a long pattern nests deeper than a wasm call stack allows.
length_from :: (program: *Program, lengths: [] int, start: u32) -> int {
    Step :: struct {
        at: u32;
        done: bool;
    }

    stack: [..] Step;
    stack.allocator = temp;
    array_add(*stack, .{ start, false });

    while stack.count {
        step := pop(*stack);
        inst := *program.insts[step.at];

        if !step.done {
            if lengths[step.at] != UNSEEN continue;

            lengths[step.at] = VISITING;
            array_add(*stack, .{ step.at, true });

            if inst.kind == {
                case .SAVE; #through;
                case .LOOK; array_add(*stack, .{ inst.next, false });
                case .SPLIT;
                    array_add(*stack, .{ inst.alt, false });
                    array_add(*stack, .{ inst.next, false });
                case .RANGES;
                    for t: 0..cast(s64) inst.alt - 1 array_add(*stack, .{ program.transitions[inst.next + t].next, false });
                case; // Other members deliberately do nothing.
            }

            continue;
        }

        result := VARIES;

        if inst.kind == {
            case .MATCH; result = 0;
            case .SAVE; #through;
            case .LOOK; result = known(lengths, inst.next);
            case .SPLIT;
                a := known(lengths, inst.next);
                if a == known(lengths, inst.alt) result = a;
            case .RANGES;
                for t: 0..cast(s64) inst.alt - 1 {
                    n := known(lengths, program.transitions[inst.next + t].next);
                    if n == VARIES || (t > 0 && n + 1 != result) {
                        result = VARIES;
                        break;
                    }

                    result = n + 1;
                }
            case; // Other members deliberately do nothing.
        }

        lengths[step.at] = result;
    }

    return known(lengths, start);
}

// A finished length, or VARIES for one still being walked (a loop back to it).
known :: (lengths: [] int, at: u32) -> int {
    return ifx lengths[at] >= 0 then lengths[at] else VARIES;
}
