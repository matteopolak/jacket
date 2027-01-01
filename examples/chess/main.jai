// Chess against the computer, in a terminal. See README.md.

#import "Basic";
Args :: #import "Extensions/Args";
F :: #import "Extensions/File";

#import,dir "chess";

Options :: struct {
    depth := 4; @Arg(short="d", range(1, 8))
    threads := 4; @Arg(short="t", range(0, 64))
    fen := START_FEN;
    self_play: int;
    colour := "white";
}

HELP :: Args.Help(Options).{
    about = "Chess against the computer.",
    depth = "Plies the computer looks ahead",
    threads = "Search threads; 0 searches on the main thread",
    fen = "Position to start from, in Forsyth-Edwards notation",
    self_play = "Let the computer play both sides for this many moves, then stop",
    colour = "The side you play: white or black",
};

main :: () {
    options, _ := Args.parse(Options, HELP);
    position, ok := from_fen(options.fen);

    if !ok {
        log_error("Not a position: %", options.fen);
        exit(1);
    }

    game: Game;

    start_game(*game, position);
    defer end_game(*game);

    if options.self_play > 0 self_play(*game, options);
    else play(*game, options);
}

self_play :: (game: *Game, options: Options) {
    for 1..options.self_play {
        if state(game) != .PLAYING break;

        result := best_move(current(game).*, options.depth, options.threads);

        print("% % (%, % positions)\n", current(game).side, move_name(result.best), result.score, result.nodes);
        play_move(game, result.best);
        reset_temporary_storage();
    }

    print("%", board_text(current(game).*));
    print("%\n", state(game));
}

play :: (game: *Game, options: Options) {
    input, failure := F.standard_input();

    if F.failed(failure) {
        log_error("Cannot read the keyboard: %. Try --self-play.", F.describe(failure));
        exit(1);
    }

    defer F.close(*input);

    human := ifx options.colour == "black" then Color.BLACK else .WHITE;

    while true {
        reset_temporary_storage();
        print("\n%", board_text(current(game).*));

        now := state(game);

        if now != .PLAYING {
            print("Game over: %\n", now);
            break;
        }

        if current(game).side != human {
            result := best_move(current(game).*, options.depth, options.threads);

            print("I play %\n", move_name(result.best));
            play_move(game, result.best);
            continue;
        }

        print("Your move (like e2e4), 'undo', 'hint' or 'quit': ");

        line, more := F.read_line(*input);

        if !more || line == "quit" break;

        if line == "undo" {
            // The computer's move, then yours.
            if take_back(game) take_back(game);
        } else if line == "hint" {
            hint := best_move(current(game).*, options.depth, options.threads);

            print("Try %\n", move_name(hint.best));
        } else {
            move, found := find_move(current(game), line);

            if found play_move(game, move);
            else print("% is not a legal move.\n", line);
        }
    }
}
