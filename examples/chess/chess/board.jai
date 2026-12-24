// The board, pieces and moves. Squares are 0 to 63, with a1 = 0 and h8 = 63.

Color :: enum u8 {
    WHITE;
    BLACK;
}

Kind :: enum u8 {
    NONE;
    PAWN;
    KNIGHT;
    BISHOP;
    ROOK;
    QUEEN;
    KING;
}

Piece :: struct {
    kind: Kind;
    color: Color;
}

// The castlings still allowed, one bit each.
Castle :: enum_flags u8 {
    WHITE_SHORT;
    WHITE_LONG;
    BLACK_SHORT;
    BLACK_LONG;
}

Move_Flag :: enum u8 {
    QUIET;
    CAPTURE;
    DOUBLE; // a pawn's first step of two
    EN_PASSANT;
    CASTLE;
}

Move :: struct {
    from, to: u8;
    promotion: Kind;
    flag: Move_Flag;
}

operator == :: (a: Move, b: Move) -> bool {
    return a.from == b.from && a.to == b.to && a.promotion == b.promotion;
}

NO_SQUARE :: -1;

// Small enough to copy, so a move makes a new position and nothing has to be undone.
Position :: struct {
    squares: [64] Piece;
    side: Color;
    castles: Castle;
    en_passant: s8 = NO_SQUARE; // the square a pawn has just stepped over
    halfmove: int; // moves since a capture or a pawn move
    fullmove: int = 1;
    key: u64; // a Zobrist hash of all but the two counters
}

// One random number for every fact about a position. A position's key is the XOR of the numbers
// of its facts.
Zobrist :: struct {
    pieces: [2][7][64] u64;
    side: u64;
    castles: [16] u64;
    en_passant: [65] u64;
}

// Runs while the program compiles, from a fixed seed, so keys are the same in every build.
make_zobrist :: () -> Zobrist {
    next :: (state: *u64) -> u64 {
        state.* ^= state.* << 13;
        state.* ^= state.* >> 7;
        state.* ^= state.* << 17;

        return state.*;
    }

    state: u64 = 0x9E3779B97F4A7C15;
    z: Zobrist;

    for *color: z.pieces for *kind : color.* for *square : kind.* square.* = next(*state);

    z.side = next(*state);

    for *z.castles it.* = next(*state);
    for *z.en_passant it.* = next(*state);

    return z;
}

ZOBRIST :: #run make_zobrist();

other :: inline (color: Color) -> Color {
    return ifx color == .WHITE then Color.BLACK else .WHITE;
}

file_of :: inline (square: int) -> int {
    return square & 7;
}

rank_of :: inline (square: int) -> int {
    return square >> 3;
}

hash :: (p: Position) -> u64 {
    key: u64;

    for p.squares if it.kind != .NONE {
        key ^= ZOBRIST.pieces[cast(int) it.color][cast(int) it.kind][it_index];
    }

    if p.side == .BLACK key ^= ZOBRIST.side;

    key ^= ZOBRIST.castles[cast(int) p.castles];
    key ^= ZOBRIST.en_passant[p.en_passant + 1];

    return key;
}

PIECE_LETTERS :: ".PNBRQK";

// `e4`, in temporary storage.
square_name :: (square: int) -> string {
    return tprint("%1%2", one_letter(#char "a" + file_of(square)), rank_of(square) + 1);
}

// A move as typed at the prompt: `e2e4`, or `e7e8q` for a promotion. In temporary storage.
move_name :: (move: Move) -> string {
    suffix := "";

    if move.promotion != .NONE suffix = one_letter(PIECE_LETTERS[cast(int) move.promotion] + 32);

    return tprint("%1%2%3", square_name(move.from), square_name(move.to), suffix);
}

START_FEN :: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

// Reads Forsyth-Edwards notation. `ok` is false when `fen` is not a position.
//
// ```jai
// position, ok := from_fen(START_FEN);
// assert(ok && position.side == .WHITE);
// ```
from_fen :: (fen: string) -> Position, ok: bool {
    p: Position;
    fields := split(fen, " ",, temp);

    if fields.count < 4 return p, false;

    rank := 7;
    file := 0;

    for fields[0] {
        if it == #char "/" {
            rank -= 1;
            file = 0;
        } else if it >= #char "1" && it <= #char "8" {
            file += it - #char "0";
        } else {
            letter := to_upper(it);
            kind := Kind.NONE;

            for candidate: PIECE_LETTERS if candidate == letter kind = cast(Kind) it_index;

            if kind == .NONE || file > 7 || rank < 0 return p, false;

            p.squares[rank * 8 + file] = .{ kind, ifx it == letter then Color.WHITE else .BLACK };
            file += 1;
        }
    }

    if fields[1] == "b" p.side = .BLACK;

    for fields[2] {
        if it == {
            case #char "K";
                p.castles |= .WHITE_SHORT;
            case #char "Q";
                p.castles |= .WHITE_LONG;
            case #char "k";
                p.castles |= .BLACK_SHORT;
            case #char "q";
                p.castles |= .BLACK_LONG;
        }
    }

    passed := fields[3];

    if passed != "-" {
        if passed.count != 2 return p, false;
        if passed[0] < #char "a" || passed[0] > #char "h" return p, false;
        if passed[1] < #char "1" || passed[1] > #char "8" return p, false;

        p.en_passant = cast(s8) ((passed[1] - #char "1") * 8 + passed[0] - #char "a");
    }

    // Move generation expects one king a side.
    kings: [2] int;

    for p.squares if it.kind == .KING kings[cast(int) it.color] += 1;

    if kings[0] != 1 || kings[1] != 1 return p, false;

    drop_unbacked_rights(*p);

    if fields.count > 4 p.halfmove = string_to_int(fields[4]);
    if fields.count > 5 p.fullmove = string_to_int(fields[5]);

    p.key = hash(p);

    return p, true;
}

// The board as text, White at the bottom. In temporary storage.
board_text :: (p: Position) -> string {
    builder: String_Builder;

    builder.allocator = temp;

    for < rank: 0..7 {
        print_to_builder(*builder, "% ", rank + 1);

        for file: 0..7 {
            piece := p.squares[rank * 8 + file];
            letter := PIECE_LETTERS[cast(int) piece.kind];

            if piece.color == .BLACK && piece.kind != .NONE letter += 32;

            print_to_builder(*builder, " %", one_letter(letter));
        }

        append(*builder, "\n");
    }

    append(*builder, "   a b c d e f g h\n");

    return builder_to_string(*builder,, temp);
}

#scope_file

// A position typed by hand can claim a castling or an en passant capture that its pieces do not
// allow. Playing one would move an empty square or remove the wrong piece.
drop_unbacked_rights :: (p: *Position) {
    stands :: (p: *Position, square: int, kind: Kind, color: Color) -> bool {
        return p.squares[square].kind == kind && p.squares[square].color == color;
    }

    if !stands(p, 4, .KING, .WHITE) p.castles &= ~(Castle.WHITE_SHORT | .WHITE_LONG);
    if !stands(p, 7, .ROOK, .WHITE) p.castles &= ~Castle.WHITE_SHORT;
    if !stands(p, 0, .ROOK, .WHITE) p.castles &= ~Castle.WHITE_LONG;
    if !stands(p, 60, .KING, .BLACK) p.castles &= ~(Castle.BLACK_SHORT | .BLACK_LONG);
    if !stands(p, 63, .ROOK, .BLACK) p.castles &= ~Castle.BLACK_SHORT;
    if !stands(p, 56, .ROOK, .BLACK) p.castles &= ~Castle.BLACK_LONG;

    if p.en_passant == NO_SQUARE return;

    // The pawn that has just gone two steps stands one beyond the square, seen from the mover.
    white := p.side == .WHITE;
    passed_rank := ifx white then 5 else 2;
    pawn := p.en_passant + ifx white then -8 else 8;

    if rank_of(p.en_passant) != passed_rank || p.squares[p.en_passant].kind != .NONE
        || !stands(p, pawn, .PAWN, other(p.side)) {
        p.en_passant = NO_SQUARE;
    }
}

one_letter :: (letter: int) -> string {
    text := talloc_string(1);

    text[0] = cast(u8) letter;

    return text;
}
