// A pattern that is a short list of literals (`cat|dog`, `(?i)colou?r`) needs no automaton to
// find: the search jumps to each place a match could start and tries the literals there, in the
// pattern's order of preference. Each position of a literal is a set of bytes, so letters of
// either case do not multiply the list.

#scope_module

// Sets of bytes a literal matches one after another, as bits.
Literal_Set :: struct {
    positions: [][32] u8; // every literal's sets, back to back
    ends: [] u32; // ends[i] is where literal i's sets end; empty when the pattern is not such a list
    // Bit i of starting[k][b]: literal i can have byte b at position k. A literal shorter than
    // that keeps its bit for every byte. One AND of these rules out most places at once.
    starting: [][256] u64;
}

// The literals `program` matches, in the order the pattern prefers them; none if it matches
// anything else: looks, loops, the empty string, or more than the limits below.
literals_of :: (program: *Program) -> Literal_Set {
    if program.has_looks return .{};

    auto_release_temp();

    path: [..][32] u8;
    path.allocator = temp;
    positions: [..][32] u8;
    positions.allocator = temp;
    ends: [..] u32;
    ends.allocator = temp;
    // Threads still to try, the preferred one last.
    stack: [..] Thread;
    stack.allocator = temp;
    array_add(*stack, .{ at = program.start });
    steps := 0;

    while stack.count {
        thread := pop(*stack);

        steps += 1;
        if steps > MAX_LITERAL_STEPS return .{};

        if thread.depth {
            path.count = thread.depth - 1;
            array_add(*path, thread.byte);
        } else {
            path.count = 0;
        }

        inst := *program.insts[thread.at];
        depth := cast(u32) path.count;

        if inst.kind == {
            case .MATCH;
                if !depth || ends.count == MAX_LITERALS || positions.count + depth > MAX_LITERAL_POSITIONS return .{};
                for path array_add(*positions, it);

                array_add(*ends, cast(u32) positions.count);
            case .SAVE;
                array_add(*stack, resume(inst.next, path));
            case .SPLIT;
                array_add(*stack, resume(inst.alt, path));
                array_add(*stack, resume(inst.next, path));
            case .RANGES;
                if depth >= MAX_LITERAL_LENGTH return .{};

                // One thread per instruction the bytes lead to; no byte leads to two.
                first := stack.count;

                for t: 0..cast(s64) inst.alt - 1 {
                    tr := *program.transitions[inst.next + t];
                    into := -1;

                    for first..stack.count - 1 if stack[it].at == tr.next into = it;

                    if into < 0 {
                        into = stack.count;
                        array_add(*stack, .{ at = tr.next, depth = depth + 1 });
                    }

                    for b: cast(int) tr.lo..cast(int) tr.hi stack[into].byte[b >> 3] |= cast(u8) (1 << (b & 7));
                }
            case;
                return .{};
        }
    }

    set: Literal_Set;
    set.positions = array_copy(positions);
    set.ends = array_copy(ends);
    set.starting = NewArray(FILTER_DEPTH, [256] u64);
    first: u32 = 0;

    bit: u64 = 1;

    for end: set.ends {
        for k: 0..FILTER_DEPTH - 1 for b : 0..255 {
            if first + cast(u32) k >= end || set.positions[first + cast(u32) k][b >> 3] & (1 << (b & 7)) set.starting[k][b] |= bit;
        }

        bit <<= 1;
        first = end;
    }

    return set;
}

// The end of the first literal in the list that is at `at` in `text`, or -1.
literal_at :: inline (set: *Literal_Set, text: string, at: int) -> int {
    // Which literals the first bytes still allow. Past the end of the text, any: the length
    // check below settles it.
    live := set.starting[0][text[at]];

    if at + FILTER_DEPTH <= text.count {
        live &= set.starting[1][text[at + 1]] & set.starting[2][text[at + 2]];
    }

    // The lowest bit is the preferred literal.
    while live {
        literal := bit_scan_forward(live) - 1;

        live &= live - 1;

        first: u32 = ifx literal then set.ends[literal - 1] else 0;
        end := set.ends[literal];
        length := cast(int) (end - first);

        if at + length > text.count continue;

        matched := true;

        for k: 0..length - 1 {
            b := text[at + k];

            if !(set.positions[first + k][b >> 3] & (1 << (b & 7))) {
                matched = false;
                break;
            }
        }

        if matched return at + length;
    }

    return -1;
}

#scope_file

MAX_LITERALS :: 64;
MAX_LITERAL_LENGTH :: 64;
MAX_LITERAL_POSITIONS :: 512;
MAX_LITERAL_STEPS :: 4096;
FILTER_DEPTH :: 3;

// Where a walk through the program goes on: the instruction, the sets before it (the last one
// being `byte`) and how many there were before `byte`.
Thread :: struct {
    at: u32;
    depth: u32;
    byte: [32] u8;
}

// The thread that goes on at `at` with the path as it is.
resume :: (at: u32, path: [][32] u8) -> Thread {
    thread: Thread;
    thread.at = at;
    thread.depth = cast(u32) path.count;
    if path.count thread.byte = path[path.count - 1];

    return thread;
}
