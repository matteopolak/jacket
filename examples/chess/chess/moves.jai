// Legal moves: every move by the way the pieces go, less those that leave the king attacked.

// A fixed array and a count: no position has more than 218 moves, so nothing is allocated.
Move_List :: struct {
    moves: [256] Move;
    count: int;
}

// What `for list` does with a `Move_List`: `it` is a move and `it_index` its place.
for_expansion :: (list: *Move_List, body: Code, flags: For_Flags) #expand {
    #assert !(flags & (.POINTER | .REVERSE));

    for `it_index: 0..list.count - 1 {
        `it := list.moves[it_index];

        #insert body;
    }
}

add :: (list: *Move_List, move: Move) {
    list.moves[list.count] = move;
    list.count += 1;
}

Step :: struct {
    file, rank: int;
}

KNIGHT_STEPS :: Step.[
    .{ 1, 2 }, .{ 2, 1 }, .{ 2, -1 }, .{ 1, -2 }, .{ -1, -2 }, .{ -2, -1 }, .{ -2, 1 }, .{ -1, 2 },
];

BISHOP_STEPS :: Step.[.{ 1, 1 }, .{ 1, -1 }, .{ -1, -1 }, .{ -1, 1 }];
ROOK_STEPS :: Step.[.{ 1, 0 }, .{ 0, -1 }, .{ -1, 0 }, .{ 0, 1 }];

KING_STEPS :: Step.[
    .{ 1, 1 }, .{ 1, -1 }, .{ -1, -1 }, .{ -1, 1 }, .{ 1, 0 }, .{ 0, -1 }, .{ -1, 0 }, .{ 0, 1 },
];

// Whether a piece of colour `by` attacks `square`.
attacked :: (p: *Position, square: int, by: Color) -> bool {
    holds :: (p: *Position, square: int, step: Step, by: Color, kind: Kind) -> bool {
        to, inside := offset(square, step);

        return inside && p.squares[to].kind == kind && p.squares[to].color == by;
    }

    slides :: (p: *Position, square: int, steps: [] Step, by: Color, kind: Kind) -> bool {
        for steps {
            at := square;

            while true {
                to, inside := offset(at, it);

                if !inside break;

                at = to;
                piece := p.squares[at];

                if piece.kind == .NONE continue;
                if piece.color == by && (piece.kind == kind || piece.kind == .QUEEN) return true;

                break;
            }
        }

        return false;
    }

    // A pawn attacks forwards, so the one attacking this square stands behind it.
    behind := ifx by == .WHITE then -1 else 1;

    if holds(p, square, .{ -1, behind }, by, .PAWN) return true;
    if holds(p, square, .{ 1, behind }, by, .PAWN) return true;

    for KNIGHT_STEPS if holds(p, square, it, by, .KNIGHT) return true;
    for KING_STEPS if holds(p, square, it, by, .KING) return true;

    return slides(p, square, BISHOP_STEPS, by, .BISHOP) || slides(p, square, ROOK_STEPS, by, .ROOK);
}

in_check :: (p: *Position, color: Color) -> bool {
    for p.squares if it.kind == .KING && it.color == color return attacked(p, it_index, other(color));

    return false;
}

// The position after `move`.
apply :: (before: Position, move: Move) -> Position {
    p := before;
    piece := p.squares[move.from];

    p.halfmove += 1;

    if piece.kind == .PAWN || move.flag == .CAPTURE p.halfmove = 0;

    p.squares[move.to] = piece;
    p.squares[move.from] = .{};

    if move.promotion != .NONE p.squares[move.to].kind = move.promotion;
    if move.flag == .EN_PASSANT p.squares[rank_of(move.from) * 8 + file_of(move.to)] = .{};

    if move.flag == .CASTLE {
        short := move.to > move.from;
        rook_from := ifx short then move.from + 3 else move.from - 4;
        rook_to := ifx short then move.from + 1 else move.from - 1;
        p.squares[rook_to] = p.squares[rook_from];
        p.squares[rook_from] = .{};
    }

    p.en_passant = NO_SQUARE;

    if move.flag == .DOUBLE p.en_passant = cast(s8) ((move.from + move.to) / 2);

    // Moving a king or a rook, or capturing a rook, ends the castlings that need it.
    lost :: (square: u8) -> Castle {
        if square == {
            case 0;
                return .WHITE_LONG;
            case 4;
                return .WHITE_LONG | .WHITE_SHORT;
            case 7;
                return .WHITE_SHORT;
            case 56;
                return .BLACK_LONG;
            case 60;
                return .BLACK_LONG | .BLACK_SHORT;
            case 63;
                return .BLACK_SHORT;
        }

        return 0;
    }

    p.castles &= ~(lost(move.from) | lost(move.to));

    if p.side == .BLACK p.fullmove += 1;

    p.side = other(p.side);
    p.key = hash(p);

    return p;
}

legal_moves :: (p: *Position, list: *Move_List) {
    all: Move_List;

    pseudo_moves(p, *all);
    list.count = 0;

    for all {
        after := apply(p.*, it);

        if !in_check(*after, p.side) add(list, it);
    }
}

// The number of ways to play `depth` moves. Published counts make it the test of the move
// generator.
perft :: (p: *Position, depth: int) -> int {
    list: Move_List;

    legal_moves(p, *list);

    if depth <= 1 return list.count;

    total := 0;

    for list {
        after := apply(p.*, it);
        total += perft(*after, depth - 1);
    }

    return total;
}

#scope_file

offset :: (square: int, step: Step) -> int, inside: bool {
    file := file_of(square) + step.file;
    rank := rank_of(square) + step.rank;

    if file < 0 || file > 7 || rank < 0 || rank > 7 return 0, false;

    return rank * 8 + file, true;
}

pseudo_moves :: (p: *Position, list: *Move_List) {
    for p.squares {
        from := it_index;

        if it.kind == .NONE || it.color != p.side continue;

        if #complete it.kind == {
            case .NONE;
            case .PAWN;
                pawn_moves(p, list, from);
            case .KNIGHT;
                step_moves(p, list, from, KNIGHT_STEPS);
            case .BISHOP;
                slide_moves(p, list, from, BISHOP_STEPS);
            case .ROOK;
                slide_moves(p, list, from, ROOK_STEPS);
            case .QUEEN;
                slide_moves(p, list, from, BISHOP_STEPS);
                slide_moves(p, list, from, ROOK_STEPS);
            case .KING;
                step_moves(p, list, from, KING_STEPS);
                castle_moves(p, list, from);
        }
    }
}

make :: (from: int, to: int, flag := Move_Flag.QUIET, promotion := Kind.NONE) -> Move {
    return .{ cast(u8) from, cast(u8) to, promotion, flag };
}

step_moves :: (p: *Position, list: *Move_List, from: int, steps: [] Step) {
    for steps {
        to, inside := offset(from, it);

        if !inside continue;

        target := p.squares[to];

        if target.kind == .NONE add(list, make(from, to));
        else if target.color != p.side add(list, make(from, to, .CAPTURE));
    }
}

slide_moves :: (p: *Position, list: *Move_List, from: int, steps: [] Step) {
    for steps {
        at := from;

        while true {
            to, inside := offset(at, it);

            if !inside break;

            at = to;
            target := p.squares[at];

            if target.kind == .NONE {
                add(list, make(from, at));
                continue;
            }

            if target.color != p.side add(list, make(from, at, .CAPTURE));

            break;
        }
    }
}

pawn_moves :: (p: *Position, list: *Move_List, from: int) {
    forward := ifx p.side == .WHITE then 1 else -1;
    start := ifx p.side == .WHITE then 1 else 6;
    last := ifx p.side == .WHITE then 7 else 0;

    add_pawn :: (list: *Move_List, from: int, to: int, flag: Move_Flag, last: int) {
        if rank_of(to) != last {
            add(list, make(from, to, flag));
            return;
        }

        for Kind.[.QUEEN, .ROOK, .BISHOP, .KNIGHT] add(list, make(from, to, flag, it));
    }

    one, inside := offset(from, .{ 0, forward });

    if inside && p.squares[one].kind == .NONE {
        add_pawn(list, from, one, .QUIET, last);

        if rank_of(from) == start {
            two := one + forward * 8;

            if p.squares[two].kind == .NONE add(list, make(from, two, .DOUBLE));
        }
    }

    for side: int.[-1, 1] {
        to, on_board := offset(from, .{ side, forward });

        if !on_board continue;

        if p.squares[to].kind != .NONE && p.squares[to].color != p.side {
            add_pawn(list, from, to, .CAPTURE, last);
        } else if to == p.en_passant {
            add(list, make(from, to, .EN_PASSANT));
        }
    }
}

castle_moves :: (p: *Position, list: *Move_List, from: int) {
    empty :: (p: *Position, squares: ..int) -> bool {
        for squares if p.squares[it].kind != .NONE return false;

        return true;
    }

    // The king may not castle out of, through or into check.
    safe :: (p: *Position, enemy: Color, squares: ..int) -> bool {
        for squares if attacked(p, it, enemy) return false;

        return true;
    }

    home := ifx p.side == .WHITE then 4 else 60;

    if from != home return;

    short := ifx p.side == .WHITE then Castle.WHITE_SHORT else .BLACK_SHORT;
    long := ifx p.side == .WHITE then Castle.WHITE_LONG else .BLACK_LONG;
    enemy := other(p.side);

    if p.castles & short && empty(p, home + 1, home + 2)
        && safe(p, enemy, home, home + 1, home + 2) {
        add(list, make(from, home + 2, .CASTLE));
    }

    if p.castles & long && empty(p, home - 1, home - 2, home - 3)
        && safe(p, enemy, home, home - 1, home - 2) {
        add(list, make(from, home - 2, .CASTLE));
    }
}
