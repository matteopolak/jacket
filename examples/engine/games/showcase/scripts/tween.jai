// Moves the entity up and down, or scales it, with any of Extensions/Ease's curves. Pick the curve
// in the inspector to compare them: bounce, elastic and back overshoot on purpose.
Tween_Kind :: enum u8 {
    LINEAR;
    IN_OUT_CUBIC;
    OUT_BOUNCE;
    OUT_ELASTIC;
    OUT_BACK;
    IN_OUT_SINE;
}

Tween :: struct @Script {
    kind: Tween_Kind = .OUT_BOUNCE;
    rise: float = 2; @range(0,10) // metres
    seconds: float = 1.6; @range(0.1,10) // one way
    clock: float; // seconds into the trip
    home: float; // where it rests, taken from the entity when play starts
}

start :: (tween: *Tween, entity: Entity, game: *Game) {
    tween.home = transform(game, entity).position.y;
    tween.clock = 0;
}

update :: (tween: *Tween, entity: Entity, game: *Game, dt: float) {
    tween.clock += dt;
    if tween.clock >= tween.seconds * 2 tween.clock -= tween.seconds * 2;

    // Up for `seconds`, then down for `seconds`: `trip` runs 0 to 1 and back.
    leg := tween.clock / tween.seconds;
    trip := ifx leg < 1 then leg else 2 - leg;

    easing: Ease.Easing = Ease.linear;

    if #complete tween.kind == {
        case .LINEAR;
        case .IN_OUT_CUBIC; easing = Ease.in_out_cubic;
        case .OUT_BOUNCE; easing = Ease.out_bounce;
        case .OUT_ELASTIC; easing = Ease.out_elastic;
        case .OUT_BACK; easing = Ease.out_back;
        case .IN_OUT_SINE; easing = Ease.in_out_sine;
    }

    transform(game, entity).position.y = Ease.tween(tween.home, tween.home + tween.rise, trip, easing);
}

#scope_file

Ease :: #import "Extensions/Ease";
