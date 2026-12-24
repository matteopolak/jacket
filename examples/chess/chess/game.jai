// A game: every position so far, so that a move can be taken back and a repetition seen.

Game :: struct {
    history: [..] Position; // the last one is the board now
}

State :: enum {
    PLAYING;
    CHECKMATE;
    STALEMATE;
    FIFTY_MOVES;
    REPETITION;
    MATERIAL; // too few pieces left for a mate
}

start_game :: (game: *Game, position: Position) {
    array_add(*game.history, position);
}

end_game :: (game: *Game) {
    array_free(game.history);
}

current :: (game: *Game) -> *Position {
    return *game.history[game.history.count - 1];
}

play_move :: (game: *Game, move: Move) {
    next := apply(current(game).*, move);

    array_add(*game.history, next);
}

// False at the start of the game.
take_back :: (game: *Game) -> bool {
    if game.history.count < 2 return false;

    game.history.count -= 1;

    return true;
}

// The legal move written as `text`.
find_move :: (p: *Position, text: string) -> Move, found: bool {
    list: Move_List;

    legal_moves(p, *list);

    for list if move_name(it) == text return it, true;

    return .{}, false;
}

state :: (game: *Game) -> State {
    p := current(game);
    list: Move_List;

    legal_moves(p, *list);

    if !list.count return ifx in_check(p, p.side) then State.CHECKMATE else .STALEMATE;
    if p.halfmove >= 100 return .FIFTY_MOVES;

    seen := 0;

    for game.history if it.key == p.key seen += 1;

    if seen >= 3 return .REPETITION;

    others := 0;
    minor := 0;

    for p.squares {
        if it.kind == .KNIGHT || it.kind == .BISHOP minor += 1;
        else if it.kind != .NONE && it.kind != .KING others += 1;
    }

    if !others && minor <= 1 return .MATERIAL;

    return .PLAYING;
}
