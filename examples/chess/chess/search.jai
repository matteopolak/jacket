// Alpha-beta search, one ply deeper each round, with a table of the positions already seen and a
// search of the captures at the leaves. The first moves are shared out between threads.

MATE :: 30000;

VALUES :: int.[0, 100, 320, 330, 500, 900, 0]; // by `Kind`

Result :: struct {
    found: bool; // false when there is no legal move
    best: Move;
    score: int; // for the side to move, in hundredths of a pawn
    nodes: int; // positions looked at
}

// The best move `depth` plies deep. `threads` of 0 searches on the calling thread. The result does
// not depend on the number of threads: each first move has a table of its own.
best_move :: (position: Position, depth: int, threads := 0) -> Result {
    p := position;
    list: Move_List;

    legal_moves(*p, *list);

    result: Result;

    if list.count == 0 return result;

    work: [..] Root_Work;

    defer array_free(work);

    for list array_add(*work, .{ position = p, move = it, depth = max(depth, 1) });

    if threads > 0 {
        group: Thread_Group;

        group.logging = false;
        init(*group, cast(s32) threads, search_root_move);
        start(*group);

        for *work add_work(*group, it);

        done := 0;

        while done < work.count {
            completed := get_completed_work(*group);
            done += completed.count;
            sleep_milliseconds(1);
        }

        shutdown(*group);
    } else {
        for *work search_root_move(null, null, it);
    }

    result.score = -MATE - 1;

    for work {
        result.nodes += it.nodes;

        if it.score > result.score {
            result.score = it.score;
            result.best = it.move;
            result.found = true;
        }
    }

    return result;
}

// Positive favours the side to move: material, with a bonus for standing near the centre and for
// advanced pawns.
evaluate :: (p: *Position) -> int {
    score := 0;

    for p.squares {
        if it.kind == .NONE continue;

        value := VALUES[cast(int) it.kind];
        off_centre := abs(2 * file_of(it_index) - 7) + abs(2 * rank_of(it_index) - 7);
        centre := 6 - off_centre / 2;

        if it.kind == {
            case .PAWN;
                advanced := ifx it.color == .WHITE then rank_of(it_index) - 1 else 6 - rank_of(it_index);

                value += advanced * 6 + centre * 2;
            case .KNIGHT;
                #through;
            case .BISHOP;
                value += centre * 6;
            case .KING;
                value -= centre * 8;
            case;
                value += centre;
        }

        score += ifx it.color == p.side then value else -value;
    }

    return score;
}

#scope_file

// Whether a stored score is the position's value or only a limit on it.
Bound :: enum u8 {
    EXACT;
    LOWER;
    UPPER;
}

Entry :: struct {
    depth: int;
    bound: Bound;
    score: int;
    best: Move;
}

Searcher :: struct {
    seen: Table(u64, Entry);
    nodes: int;
}

Root_Work :: struct {
    position: Position;
    move: Move;
    depth: int;
    score: int;
    nodes: int;
}

search_root_move :: (group: *Thread_Group, thread: *Thread, work: *void) -> Thread_Continue_Status {
    w := cast(*Root_Work) work;
    s: Searcher;

    defer deinit(*s.seen);

    after := apply(w.position, w.move);

    // The shallow rounds fill the table with good first guesses for the deep one.
    for depth: 0..w.depth - 1 w.score = -negamax(*s, *after, depth, 1, -MATE, MATE);

    w.nodes = s.nodes;

    return .CONTINUE;
}

// Alpha-beta cuts most when the best move comes first: the table's move, then captures of dear
// pieces by cheap ones.
order :: (p: *Position, list: *Move_List, first: Move) {
    weight :: (p: *Position, move: Move, first: Move) -> int {
        if move == first return 100_000;

        total := 0;

        if move.flag == .CAPTURE {
            taken := VALUES[cast(int) p.squares[move.to].kind];
            taker := VALUES[cast(int) p.squares[move.from].kind];
            total = 10_000 + 10 * taken - taker;
        }

        if move.promotion != .NONE total += VALUES[cast(int) move.promotion];

        return total;
    }

    weights: [256] int;

    for 0..list.count - 1 weights[it] = weight(p, list.moves[it], first);

    // An insertion sort: the lists are short and mostly of equal weights.
    for i: 1..list.count - 1 {
        move := list.moves[i];
        heavy := weights[i];
        j := i - 1;

        while j >= 0 && weights[j] < heavy {
            list.moves[j + 1] = list.moves[j];
            weights[j + 1] = weights[j];
            j -= 1;
        }

        list.moves[j + 1] = move;
        weights[j + 1] = heavy;
    }
}

// Plays out captures before judging a position, so that a half-finished exchange is not counted.
quiesce :: (s: *Searcher, p: *Position, alpha: int, beta: int) -> int {
    s.nodes += 1;
    best := evaluate(p);

    if best >= beta return best;

    alpha = max(alpha, best);
    list: Move_List;

    legal_moves(p, *list);
    order(p, *list, .{});

    for list {
        if it.flag != .CAPTURE continue;

        after := apply(p.*, it);
        score := -quiesce(s, *after, -beta, -alpha);

        best = max(best, score);
        alpha = max(alpha, score);

        if alpha >= beta break;
    }

    return best;
}

negamax :: (s: *Searcher, p: *Position, depth: int, ply: int, alpha: int, beta: int) -> int {
    if p.halfmove >= 100 return 0;

    list: Move_List;

    legal_moves(p, *list);

    // A nearer mate scores higher.
    if list.count == 0 return ifx in_check(p, p.side) then -MATE + ply else 0;
    if depth == 0 return quiesce(s, p, alpha, beta);

    s.nodes += 1;
    first: Move;
    original := alpha;
    found, entry := table_find(*s.seen, p.key);

    if found {
        first = entry.best;

        // Mate scores count plies from the root, so they are not reused.
        if entry.depth >= depth && abs(entry.score) < MATE - 100 {
            if entry.bound == {
                case .EXACT;
                    return entry.score;
                case .LOWER;
                    alpha = max(alpha, entry.score);
                case .UPPER;
                    beta = min(beta, entry.score);
            }

            if alpha >= beta return entry.score;
        }
    }

    order(p, *list, first);

    best := -MATE - 1;
    best_so_far := list.moves[0];

    for list {
        after := apply(p.*, it);
        score := -negamax(s, *after, depth - 1, ply + 1, -beta, -alpha);

        if score > best {
            best = score;
            best_so_far = it;
        }

        alpha = max(alpha, score);

        if alpha >= beta break;
    }

    bound := Bound.EXACT;

    if best <= original bound = .UPPER;
    else if best >= beta bound = .LOWER;

    table_set(*s.seen, p.key, .{ depth, bound, best, best_so_far });

    return best;
}
