// Bidirectional text (UAX #9, Unicode 17): the embedding level of each character, and the order in
// which a line shows its characters.

// The base direction of a paragraph. `AUTO` takes it from the first strong character (rules P2 and P3).
Text_Direction :: enum u8 {
    AUTO;
    LEFT_TO_RIGHT;
    RIGHT_TO_LEFT;
}

// A paragraph of a [Bidi_Levels]: the bytes `start` to `end`, ending after its paragraph separator if it
// has one. `level` is 0 for a left to right paragraph and 1 for a right to left one.
Bidi_Paragraph :: struct {
    start: int;
    end: int;
    level: u8;
}

// The embedding levels of a text, before line breaking: `levels` has one level per byte, and characters
// with odd levels run right to left. Free it with [free].
Bidi_Levels :: struct {
    text: string; // borrowed from the caller
    levels: [] u8;
    paragraphs: [] Bidi_Paragraph;
}

// The bytes `start` to `end` of a line, all at one embedding level. They read right to left when
// `level` is odd.
Bidi_Run :: struct {
    start: int;
    end: int;
    level: u8;
}

// Resolves the embedding levels of `text` (rules P1 to I2), splitting it into paragraphs at paragraph
// separators. The result borrows `text` and allocates from the context allocator.
//
// ```jai
// levels, error := bidi_levels("abc \xd7\x90\xd7\x91", .AUTO);
// defer free(*levels);
// assert(error.kind == .NONE && levels.paragraphs[0].level == 0);
// assert(levels.levels[0] == 0 && levels.levels[4] == 1);
// ```
bidi_levels :: (text: string, direction: Text_Direction, options: Unicode_Options = .{}) -> Bidi_Levels, Unicode_Error {
    if cast(int) direction > 2 return .{}, .{ .INVALID_ARGUMENT, "invalid text direction", 0 };
    if options.max_size < 0 return .{}, .{ .INVALID_ARGUMENT, "negative limit", 0 };
    if text.count > options.max_size return .{}, .{ .LIMIT, "input exceeds max_size", options.max_size };

    work, error := read_bidi_text(text);

    defer free_bidi_work(*work);
    if error.kind != .NONE return .{}, error;

    result: Bidi_Levels;
    result.text = text;
    result.levels = NewArray(text.count, u8, initialize = false);
    paragraphs: [..] Bidi_Paragraph;

    start := 0;

    while start < work.count {
        end := start;
        while end < work.count && work.initial[end] != .B end += 1;
        if end < work.count end += 1;

        level := resolve_paragraph(*work, start, end, direction);

        array_add(*paragraphs, .{ work.offsets[start], work.offsets[end], level });
        start = end;
    }

    for i: 0..work.count - 1 {
        for work.offsets[i]..work.offsets[i + 1] - 1 result.levels[it] = work.levels[i];
    }

    result.paragraphs = paragraphs;

    return result, .{};
}

// Frees the levels and paragraphs of `levels`; it does not free the text.
free :: (levels: *Bidi_Levels) {
    array_free(levels.levels);
    array_free(levels.paragraphs);
    levels.* = .{};
}

// Appends the runs of the line from byte `start` to byte `end` to `runs`, in the order they show from
// left to right (rules L1 and L2). The line must lie in one paragraph and start and end on characters.
//
// ```jai
// levels := bidi_levels("abc \xd7\x90\xd7\x91", .AUTO);
// defer free(*levels);
// runs: [..] Bidi_Run;
// defer array_free(runs);
// assert(bidi_runs(levels, 0, 8, *runs).kind == .NONE);
// assert(runs.count == 2 && runs[1].start == 4 && runs[1].level == 1);
// ```
bidi_runs :: (levels: Bidi_Levels, start: int, end: int, runs: *[..] Bidi_Run) -> Unicode_Error {
    text := levels.text;
    if start < 0 || end > text.count || start > end return .{ .INVALID_ARGUMENT, "line out of range", start };

    paragraph: Bidi_Paragraph;
    found := false;

    if start == end return .{};

    // Paragraphs follow each other in order, so a line of a long text is found by halving.
    low := 0;
    high := levels.paragraphs.count;

    while low < high {
        middle := (low + high) / 2;
        if levels.paragraphs[middle].end <= start low = middle + 1;
        else high = middle;
    }

    if low < levels.paragraphs.count {
        paragraph = levels.paragraphs[low];
        found = true;
    }

    if !found || end > paragraph.end return .{ .INVALID_ARGUMENT, "line crosses a paragraph", start };
    if !starts_character(text, start) || !starts_character(text, end) return .{ .INVALID_ARGUMENT, "line splits a character", start };

    // A short line is copied to the stack: most lines are.
    buffer: [256] u8 = ---;
    line := [] u8.{ end - start, buffer.data };

    if line.count > buffer.count line = NewArray(end - start, u8, initialize = false);

    defer if line.count > buffer.count array_free(line);
    for start..end - 1 line[it - start] = levels.levels[it];

    error := reset_line_levels(text, start, line, paragraph.level);
    if error.kind != .NONE return error;

    first := runs.count;
    run_start := 0;

    for i: 1..line.count {
        if i < line.count && line[i] == line[run_start] continue;
        array_add(runs, .{ start + run_start, start + i, line[run_start] });
        run_start = i;
    }

    reorder_runs(array_view(runs.*, first, runs.count - first));

    return .{};
}

// The bidirectional class of `cp` from the UCD; `.L` for a value past U+10FFFF.
bidi_class :: (cp: u32) -> Bidi_Class {
    if cp > 0x10FFFF return .L;

    return cast(Bidi_Class) ((layout_property(cp) >> 10) & 31);
}

#scope_module

MAX_BIDI_DEPTH :: 125;

// A paragraph of at most this many characters keeps its level runs and sequences on the stack.
SMALL_PARAGRAPH :: 24;

// The text as the rules see it, one entry per code point.
Bidi_Work :: struct {
    count: int;
    offsets: [] int; // the byte offset of each code point, and the text size after the last
    points: [] u32;
    initial: [] Bidi_Class; // the class from the UCD
    types: [] Bidi_Class; // the class as the rules change it
    levels: [] u8;
    matching: [] int; // the matching PDI of an isolate initiator, the initiator of a PDI, or -1
    sequence_storage: [] int; // the kept characters of a paragraph, grouped by isolating run sequence
    kept: [] int; // the characters of a paragraph that X9 keeps
    run_of: [] int; // the level run of each character of a paragraph
    memory: *void; // the one block that holds the arrays
}

// One entry of the directional status stack (rules X1 to X8).
Bidi_Status :: struct {
    level: u8;
    override: Bidi_Class; // L, R, or ON for none
    isolate: bool;
}

// Sets of classes as masks with one bit for each class, so that a test is one shift whatever the set.
//
// Characters that rule X9 removes: embeddings, overrides and boundary neutrals.
REMOVED_BY_X9 :: (cast(u32) 1 << cast(u32) Bidi_Class.LRE) | (cast(u32) 1 << cast(u32) Bidi_Class.RLE) | (cast(u32) 1 << cast(u32) Bidi_Class.LRO) | (cast(u32) 1 << cast(u32) Bidi_Class.RLO) | (cast(u32) 1 << cast(u32) Bidi_Class.PDF) | (cast(u32) 1 << cast(u32) Bidi_Class.BN);
ISOLATE_INITIATORS :: (cast(u32) 1 << cast(u32) Bidi_Class.LRI) | (cast(u32) 1 << cast(u32) Bidi_Class.RLI) | (cast(u32) 1 << cast(u32) Bidi_Class.FSI);
NEUTRAL_OR_ISOLATE :: (cast(u32) 1 << cast(u32) Bidi_Class.B) | (cast(u32) 1 << cast(u32) Bidi_Class.S) | (cast(u32) 1 << cast(u32) Bidi_Class.WS) | (cast(u32) 1 << cast(u32) Bidi_Class.ON) | ISOLATE_INITIATORS | (cast(u32) 1 << cast(u32) Bidi_Class.PDI);

removed_by_x9 :: (c: Bidi_Class) -> bool {
    return ((REMOVED_BY_X9 >> cast(u32) c) & 1) != 0;
}

isolate_initiator :: (c: Bidi_Class) -> bool {
    return ((ISOLATE_INITIATORS >> cast(u32) c) & 1) != 0;
}

// Neutral and isolate formatting characters, which rules N1 and N2 resolve.
neutral_or_isolate :: (c: Bidi_Class) -> bool {
    return ((NEUTRAL_OR_ISOLATE >> cast(u32) c) & 1) != 0;
}

// The strong direction a resolved class counts as in rules N0 to N2: L, R (numbers count as R), or ON.
strong_direction :: (c: Bidi_Class) -> Bidi_Class {
    if c == .L return .L;
    if c == .R || c == .AL || c == .EN || c == .AN return .R;
    return .ON;
}

direction_of_level :: inline (level: u8) -> Bidi_Class {
    return ifx (level & 1) != 0 then Bidi_Class.R else .L;
}

starts_character :: (text: string, offset: int) -> bool {
    return offset == text.count || (text[offset] & 0xC0) != 0x80;
}

read_bidi_text :: (text: string) -> Bidi_Work, Unicode_Error {
    work: Bidi_Work;
    count := 0;

    // A valid text has one character for each byte that is not a continuation byte; the loop below
    // checks that it is valid, so the text is decoded once.
    for byte: text if (byte & 0xC0) != 0x80 count += 1;

    // One block holds every array, widest elements first so that each stays aligned.
    work.count = count;
    work.memory = alloc((count + 1) * size_of(int) * 5 + count * (size_of(u32) + 3));
    memory := cast(*u8) work.memory;

    work.offsets = take(*memory, count + 1, int);
    work.matching = take(*memory, count + 1, int);
    work.sequence_storage = take(*memory, count + 1, int);
    work.kept = take(*memory, count + 1, int);
    work.run_of = take(*memory, count + 1, int);
    work.points = take(*memory, count, u32);
    work.initial = take(*memory, count, Bidi_Class);
    work.types = take(*memory, count, Bidi_Class);
    work.levels = take(*memory, count, u8);
    memset(work.levels.data, 0, count);

    at := 0;
    i := 0;

    while at < text.count {
        cp: u32 = text.data[at];
        size := 1;
        valid := true;

        if cp >= 0x80 cp, size, valid = decode(text, at);

        if !valid {
            free_bidi_work(*work);
            return .{}, .{ .INVALID_UTF8, "invalid UTF-8", at };
        }

        work.offsets[i] = at;
        work.points[i] = cp;
        work.initial[i] = bidi_class(cp);
        work.types[i] = work.initial[i];
        work.matching[i] = -1;
        at += size;
        i += 1;
    }

    work.offsets[count] = text.count;

    return work, .{};
}

// The next `count` elements of a block, moving `memory` past them.
take :: (memory: **u8, count: int, $T: Type) -> [] T {
    result := [] T.{ count, cast(*T) memory.* };
    memory.* += count * size_of(T);
    return result;
}

free_bidi_work :: (work: *Bidi_Work) {
    free(work.memory);
}

// Resolves the levels of the paragraph `start` to `end` and returns its level.
resolve_paragraph :: (work: *Bidi_Work, start: int, end: int, direction: Text_Direction) -> u8 {
    match_isolates(work, start, end);

    level: u8 = ifx direction == .RIGHT_TO_LEFT then cast(u8) 1 else 0;
    if direction == .AUTO && first_strong(work, start, end) != .L && first_strong(work, start, end) != .ON level = 1;

    explicit_levels(work, start, end, level);

    // The level runs and the sequences have room for one of each per character: on the stack for a short
    // paragraph, and in one block for a long one.
    room := end - start;
    small_runs: [SMALL_PARAGRAPH] Level_Run = ---;
    small_sequences: [SMALL_PARAGRAPH] Bidi_Sequence = ---;
    runs: [] Level_Run = .{ room, small_runs.data };
    sequences: [] Bidi_Sequence = .{ room, small_sequences.data };

    if room > SMALL_PARAGRAPH {
        scratch := alloc(room * (size_of(Level_Run) + size_of(Bidi_Sequence)));

        runs = .{ room, cast(*Level_Run) scratch };
        sequences = .{ room, cast(*Bidi_Sequence) (cast(*u8) scratch + room * size_of(Level_Run)) };
    }

    defer if room > SMALL_PARAGRAPH free(runs.data);

    sequence_count := isolating_run_sequences(work, start, end, level, runs, sequences);

    for 0..sequence_count - 1 resolve_sequence(*sequences[it]);

    // Removed characters take the level of the character before them, so that runs stay whole.
    previous := level;

    for start..end - 1 {
        if removed_by_x9(work.initial[it]) work.levels[it] = previous;
        else previous = work.levels[it];
    }

    return level;
}

// Pairs isolate initiators with their PDIs (BD9).
match_isolates :: (work: *Bidi_Work, start: int, end: int) {
    open: [..] int;

    defer array_free(open);

    for start..end - 1 {
        c := work.initial[it];

        if isolate_initiator(c) {
            array_add(*open, it);
        } else if c == .PDI && open.count {
            initiator := open[open.count - 1];
            open.count -= 1;
            work.matching[initiator] = it;
            work.matching[it] = initiator;
        }
    }
}

// The first L, R or AL from `start` to `end`, skipping isolates (P2); ON if there is none.
first_strong :: (work: *Bidi_Work, start: int, end: int) -> Bidi_Class {
    i := start;

    while i < end {
        c := work.initial[i];
        if c == .L || c == .R || c == .AL return c;

        if isolate_initiator(c) {
            if work.matching[i] < 0 return .ON;
            i = work.matching[i];
        }

        i += 1;
    }

    return .ON;
}

// Applies the directional status stack (rules X1 to X8).
explicit_levels :: (work: *Bidi_Work, start: int, end: int, paragraph_level: u8) {
    stack: [MAX_BIDI_DEPTH + 2] Bidi_Status = ---; // an entry is written before it is read
    depth := 1;

    stack[0] = .{ paragraph_level, .ON, false };
    overflow_isolates := 0;
    overflow_embeddings := 0;
    valid_isolates := 0;

    for i: start..end - 1 {
        c := work.initial[i];
        top := stack[depth - 1];

        work.levels[i] = top.level;

        if c == .RLE || c == .LRE || c == .RLO || c == .LRO {
            level := next_level(top.level, c == .RLE || c == .RLO);

            if level <= MAX_BIDI_DEPTH && overflow_isolates == 0 && overflow_embeddings == 0 {
                override := ifx c == .RLO then Bidi_Class.R else ifx c == .LRO then Bidi_Class.L else .ON;
                stack[depth] = .{ level, override, false };
                depth += 1;
            } else if overflow_isolates == 0 {
                overflow_embeddings += 1;
            }
        } else if isolate_initiator(c) {
            if top.override != .ON work.types[i] = top.override;

            rtl := c == .RLI;

            if c == .FSI {
                close := ifx work.matching[i] < 0 then end else work.matching[i];
                rtl = first_strong(work, i + 1, close) == .R || first_strong(work, i + 1, close) == .AL;
            }

            level := next_level(top.level, rtl);

            if level <= MAX_BIDI_DEPTH && overflow_isolates == 0 && overflow_embeddings == 0 {
                valid_isolates += 1;
                stack[depth] = .{ level, .ON, true };
                depth += 1;
            } else {
                overflow_isolates += 1;
            }
        } else if c == .PDI {
            if overflow_isolates > 0 {
                overflow_isolates -= 1;
            } else if valid_isolates > 0 {
                overflow_embeddings = 0;
                while !stack[depth - 1].isolate depth -= 1;
                depth -= 1;
                valid_isolates -= 1;
            }

            top = stack[depth - 1];
            work.levels[i] = top.level;
            if top.override != .ON work.types[i] = top.override;
        } else if c == .PDF {
            if overflow_isolates > 0 {} else if overflow_embeddings > 0 {
                overflow_embeddings -= 1;
            } else if !top.isolate && depth >= 2 {
                depth -= 1;
            }
        } else if c == .B {
            work.levels[i] = paragraph_level;
        } else if c != .BN && top.override != .ON {
            work.types[i] = top.override;
        }
    }
}

// The least odd level above `level` when `odd`, else the least even one.
next_level :: (level: u8, odd: bool) -> u8 {
    if (level & 1) != 0 == odd return level + 2;
    return level + 1;
}

// A level run, as positions in the list of characters X9 keeps.
Level_Run :: struct {
    from: int;
    to: int;
}

// Splits the paragraph into isolating run sequences (BD13): level runs of the characters X9 keeps,
// with each run that ends in an isolate initiator joined to the run that starts with its PDI. The
// sequences view `work.sequence_storage`. `runs` and `sequences` have room for one entry for each
// character of the paragraph, which is more than there can be; the result is how many sequences were
// written to `sequences`.
isolating_run_sequences :: (work: *Bidi_Work, start: int, end: int, paragraph_level: u8, runs: [] Level_Run, sequences: [] Bidi_Sequence) -> int {
    kept := work.kept;
    run_of := work.run_of;
    run_count := 0;
    count := 0;

    for start..end - 1 {
        if removed_by_x9(work.initial[it]) continue;

        if !run_count || work.levels[kept[count - 1]] != work.levels[it] {
            runs[run_count] = .{ count, count };
            run_count += 1;
        }

        kept[count] = it;
        count += 1;
        runs[run_count - 1].to = count;
        run_of[it - start] = run_count - 1;
    }

    sequence_count := 0;
    filled := 0;

    for run_index: 0..run_count - 1 {
        run := runs[run_index];
        first := kept[run.from];

        if work.initial[first] == .PDI && work.matching[first] >= 0 continue;

        begin := filled;
        current := run;

        while true {
            for current.from..current.to - 1 {
                work.sequence_storage[filled] = kept[it];
                filled += 1;
            }

            last := kept[current.to - 1];
            close := work.matching[last];

            if !isolate_initiator(work.initial[last]) || close < 0 break;

            current = runs[run_of[close - start]];
        }

        // Rule X10 reads the explicit levels, so each sequence takes its sos and eos before any resolves.
        indices := array_view(work.sequence_storage, begin, filled - begin);

        sequences[sequence_count] = prepare_sequence(work, indices, start, end, paragraph_level);
        sequence_count += 1;
    }

    return sequence_count;
}

// The level of the kept character before `index` in the paragraph, or the paragraph level.
level_before :: (work: *Bidi_Work, index: int, start: int, paragraph_level: u8) -> u8 {
    i := index - 1;
    while i >= start && removed_by_x9(work.initial[i]) i -= 1;
    return ifx i >= start then work.levels[i] else paragraph_level;
}

level_after :: (work: *Bidi_Work, index: int, end: int, paragraph_level: u8) -> u8 {
    i := index + 1;
    while i < end && removed_by_x9(work.initial[i]) i += 1;
    return ifx i < end then work.levels[i] else paragraph_level;
}

// One isolating run sequence while rules W1 to I2 resolve it.
Bidi_Sequence :: struct {
    work: *Bidi_Work;
    indices: [] int;
    level: u8;
    sos: Bidi_Class;
    eos: Bidi_Class;
}

type_at :: inline (s: *Bidi_Sequence, k: int) -> Bidi_Class {
    return s.work.types[s.indices[k]];
}

set_type :: inline (s: *Bidi_Sequence, k: int, c: Bidi_Class) {
    s.work.types[s.indices[k]] = c;
}

prepare_sequence :: (work: *Bidi_Work, indices: [] int, start: int, end: int, paragraph_level: u8) -> Bidi_Sequence {
    s: Bidi_Sequence;
    s.work = work;
    s.indices = indices;
    s.level = work.levels[indices[0]];

    last := indices[indices.count - 1];
    before := level_before(work, indices[0], start, paragraph_level);
    after := ifx isolate_initiator(work.initial[last]) then paragraph_level else level_after(work, last, end, paragraph_level);

    s.sos = direction_of_level(max(s.level, before));
    s.eos = direction_of_level(max(s.level, after));

    return s;
}

// Rules W1 to I2 for one isolating run sequence.
resolve_sequence :: (s: *Bidi_Sequence) {
    resolve_weak_types(s);
    resolve_brackets(s);
    resolve_neutrals(s);

    work := s.work;

    for s.indices {
        c := work.types[it];

        if (work.levels[it] & 1) != 0 {
            if c == .L || c == .EN || c == .AN work.levels[it] += 1;
        } else if c == .R {
            work.levels[it] += 1;
        } else if c == .AN || c == .EN {
            work.levels[it] += 2;
        }
    }
}

// Rules W1 to W7.
resolve_weak_types :: (s: *Bidi_Sequence) {
    n := s.indices.count;
    previous := s.sos;
    strong := s.sos;

    for k: 0..n - 1 {
        c := type_at(s, k);

        // W1.
        if c == .NSM {
            c = ifx isolate_initiator(previous) || previous == .PDI then Bidi_Class.ON else previous;
            set_type(s, k, c);
        }

        // W2, W3.
        if c == .L || c == .R || c == .AL strong = c;
        if c == .EN && strong == .AL set_type(s, k, .AN);
        if c == .AL set_type(s, k, .R);

        previous = c;
    }

    // W4.
    for k: 1..n - 2 {
        c := type_at(s, k);
        a := type_at(s, k - 1);
        b := type_at(s, k + 1);

        if c == .ES && a == .EN && b == .EN set_type(s, k, .EN);
        if c == .CS && a == b && (a == .EN || a == .AN) set_type(s, k, a);
    }

    // W5.
    k := 0;

    while k < n {
        if type_at(s, k) != .ET {
            k += 1;
            continue;
        }

        run_end := k;
        while run_end < n && type_at(s, run_end) == .ET run_end += 1;

        if (k > 0 && type_at(s, k - 1) == .EN) || (run_end < n && type_at(s, run_end) == .EN) {
            for k..run_end - 1 set_type(s, it, .EN);
        }

        k = run_end;
    }

    // W6, W7.
    strong = s.sos;

    for k: 0..n - 1 {
        c := type_at(s, k);
        if c == .ES || c == .ET || c == .CS set_type(s, k, .ON);
        if c == .L || c == .R strong = c;
        if c == .EN && strong == .L set_type(s, k, .L);
    }
}

MAX_BRACKET_DEPTH :: 63;

Bracket_Pair :: struct {
    open: int;
    close: int;
}

// The bracket `cp` is, as the canonical form of its opening bracket, and whether it closes; 0 if none.
bracket_of :: (cp: u32) -> u32, closes: bool {
    low := 0;
    high := bracket_points.count;

    while low < high {
        middle := (low + high) / 2;
        if bracket_points[middle] < cp low = middle + 1;
        else high = middle;
    }

    if low == bracket_points.count || bracket_points[low] != cp return 0, false;

    return bracket_openings[low], bracket_closes[low] != 0;
}

// Rule N0, with the pairs BD16 finds.
resolve_brackets :: (s: *Bidi_Sequence) {
    pairs := bracket_pairs(s);

    defer array_free(pairs);

    embedding := direction_of_level(s.level);
    opposite := ifx embedding == .L then Bidi_Class.R else .L;

    for pair: pairs {
        found_embedding := false;
        found_opposite := false;

        for pair.open + 1..pair.close - 1 {
            d := strong_direction(type_at(s, it));
            if d == embedding found_embedding = true;
            if d == opposite found_opposite = true;
        }

        if !found_embedding && !found_opposite continue;

        direction := embedding;

        if !found_embedding {
            outside := s.sos;

            k := pair.open - 1;

            while k >= 0 && strong_direction(type_at(s, k)) == .ON k -= 1;
            if k >= 0 outside = strong_direction(type_at(s, k));

            if outside == opposite direction = opposite;
        }

        set_bracket(s, pair.open, direction);
        set_bracket(s, pair.close, direction);
    }
}

// Sets the bracket at `k` and the marks that follow it to `direction`.
set_bracket :: (s: *Bidi_Sequence, k: int, direction: Bidi_Class) {
    set_type(s, k, direction);

    for k + 1..s.indices.count - 1 {
        if s.work.initial[s.indices[it]] != .NSM break;
        set_type(s, it, direction);
    }
}

bracket_pairs :: (s: *Bidi_Sequence) -> [..] Bracket_Pair {
    pairs: [..] Bracket_Pair;
    stack: [MAX_BRACKET_DEPTH] Bracket_Pair = ---; // `open` holds the opening bracket, `close` its place; written before read
    depth := 0;

    for index, k: s.indices {
        if s.work.types[index] != .ON continue;

        opening, closes := bracket_of(s.work.points[index]);
        if !opening continue;

        if !closes {
            if depth == MAX_BRACKET_DEPTH break;
            stack[depth] = .{ cast(int) opening, k };
            depth += 1;
            continue;
        }

        d := depth - 1;
        while d >= 0 && stack[d].open != cast(int) opening d -= 1;

        if d >= 0 {
            array_add(*pairs, .{ stack[d].close, k });
            depth = d;
        }
    }

    // Order by the opening bracket.
    for i: 1..pairs.count - 1 {
        pair := pairs[i];
        j := i;

        while j > 0 && pairs[j - 1].open > pair.open {
            pairs[j] = pairs[j - 1];
            j -= 1;
        }

        pairs[j] = pair;
    }

    return pairs;
}

// Rules N1 and N2.
resolve_neutrals :: (s: *Bidi_Sequence) {
    n := s.indices.count;
    embedding := direction_of_level(s.level);
    k := 0;

    while k < n {
        if !neutral_or_isolate(type_at(s, k)) {
            k += 1;
            continue;
        }

        run_end := k;
        while run_end < n && neutral_or_isolate(type_at(s, run_end)) run_end += 1;

        before := ifx k > 0 then strong_direction(type_at(s, k - 1)) else s.sos;
        after := ifx run_end < n then strong_direction(type_at(s, run_end)) else s.eos;
        direction := ifx before == after then before else embedding;

        for k..run_end - 1 set_type(s, it, direction);

        k = run_end;
    }
}

// Rule L1: separators, and the whitespace before them and at the end of the line, take the paragraph
// level. `levels` holds one level per byte of the line that starts at byte `start`.
reset_line_levels :: (text: string, start: int, levels: [] u8, paragraph_level: u8) -> Unicode_Error {
    trailing := -1; // where the whitespace before the current character starts, or -1
    at := 0;

    while at < levels.count {
        cp, size, valid := decode(text, start + at);
        if !valid return .{ .INVALID_UTF8, "invalid UTF-8", start + at };

        c := bidi_class(cp);

        if c == .S || c == .B {
            from := ifx trailing >= 0 then trailing else at;
            for from..at + size - 1 levels[it] = paragraph_level;
            trailing = -1;
        } else if c == .WS || isolate_initiator(c) || c == .PDI || removed_by_x9(c) {
            if trailing < 0 trailing = at;
        } else {
            trailing = -1;
        }

        at += size;
    }

    if trailing >= 0 for trailing..levels.count - 1 levels[it] = paragraph_level;

    return .{};
}

// Rule L2: from the highest level down to the lowest odd one, reverses each stretch of runs at that
// level or higher.
reorder_runs :: (runs: [] Bidi_Run) {
    if !runs.count return;

    highest: u8 = 0;
    lowest_odd: u8 = 255;

    for runs {
        highest = max(highest, it.level);
        if (it.level & 1) != 0 lowest_odd = min(lowest_odd, it.level);
    }

    level := highest;

    while level >= lowest_odd && level > 0 {
        i := 0;

        while i < runs.count {
            if runs[i].level < level {
                i += 1;
                continue;
            }

            j := i;
            while j < runs.count && runs[j].level >= level j += 1;

            for 0..(j - i) / 2 - 1 swap(*runs[i + it], *runs[j - 1 - it]);

            i = j;
        }

        level -= 1;
    }
}
