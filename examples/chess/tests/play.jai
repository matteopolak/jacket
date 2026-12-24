// The opponent, the ways a game ends and reading a position.

#import "Basic";
#import "Extensions/Testing";
#import,dir "../chess";

at :: (fen: string) -> Position {
    position, ok := from_fen(fen);

    assert(ok, fen);

    return position;
}

finds_mate_in_one :: (t: *Test) {
    result := best_move(at("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1"), 3);

    expect_equal(move_name(result.best), "a1a8");
} @test

threads_do_not_change_the_answer :: (t: *Test) {
    // The Italian Game: some captures to order, not enough of them to make the test slow.
    position := at("r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3");
    alone := best_move(position, 2);
    together := best_move(position, 2, 4);

    expect(alone.best == together.best);
    expect_equal(alone.score, together.score);
    expect_equal(alone.nodes, together.nodes);
} @test

endings_are_recognised :: (t: *Test) {
    Ending :: struct {
        fen: string;
        state: State;
    }

    endings := Ending.[
        .{ "R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1", .CHECKMATE },
        .{ "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", .STALEMATE },
        .{ "7k/8/6K1/8/8/8/8/8 b - - 0 1", .MATERIAL },
        .{ "7k/8/6K1/8/8/8/8/R7 b - - 100 80", .FIFTY_MOVES },
    ];

    for endings {
        game: Game;

        start_game(*game, at(it.fen));
        expect_equal(state(*game), it.state, it.fen);
        end_game(*game);
    }
} @test

a_repeated_position_ends_the_game_until_taken_back :: (t: *Test) {
    game: Game;

    start_game(*game, at(START_FEN));
    defer end_game(*game);

    for 1..2 for string.["g1f3", "g8f6", "f3g1", "f6g8"] {
        move, found := find_move(current(*game), it);

        require(found, it);
        play_move(*game, move);
    }

    expect_equal(state(*game), State.REPETITION);
    expect(take_back(*game));
    expect_equal(state(*game), State.PLAYING);
} @test

keys_do_not_depend_on_the_order_of_moves :: (t: *Test) {
    play :: (moves: [] string) -> u64 {
        position := at(START_FEN);

        for moves {
            move, found := find_move(*position, it);

            assert(found, it);
            position = apply(position, move);
        }

        return position.key;
    }

    expect_equal(play(.["g1f3", "g8f6", "b1c3"]), play(.["b1c3", "g8f6", "g1f3"]));
} @test

a_board_without_a_king_is_refused :: (t: *Test) {
    _, ok := from_fen("8/8/8/8/8/8/8/K7 w - - 0 1");

    expect(!ok);
} @test

rights_the_pieces_do_not_back_are_dropped :: (t: *Test) {
    // Every castling claimed, with no king or rook at home for White and no rook for Black.
    position := at("4k3/8/8/8/8/8/8/3K3R w KQkq - 0 1");

    expect(position.castles == 0);

    // A square to take en passant with no pawn beyond it would remove some other piece.
    expect_equal(at("4k3/8/8/8/8/8/8/4K3 w - d6 0 1").en_passant, NO_SQUARE);
    expect_equal(at("4k3/8/8/3p4/8/8/8/4K3 w - d6 0 1").en_passant, 43);
    expect_equal(at("4k3/8/8/8/3P4/8/8/4K3 b - d3 0 1").en_passant, 19);
    expect_equal(at("4k3/8/8/3p4/8/8/8/4K3 b - d6 0 1").en_passant, NO_SQUARE);
} @test
