// The player: WASD or the arrow keys walk, Space jumps. Pickups (pickup.jai) raise `score`.
Player :: struct @Script {
    speed: float = 4; @range(0,20)
    jump_speed: float = 6; @range(0,20)
    gravity: float = 15; @range(0,50)
    ground: float = 0.5; // the height of the player's centre when standing
    score: s32;
    fall: float; // upward speed, negative while falling
}

update :: (player: *Player, entity: Entity, game: *Game, dt: float) {
    input := *game.input;
    body := transform(game, entity);

    walk := wasd(input) + Vec2.{ axis(input, .LEFT, .RIGHT), axis(input, .DOWN, .UP) };

    if length_squared(walk) > 1 walk = normalize_or_zero(walk);

    body.position += Vec3.{ walk.x, 0, -walk.y } * (player.speed * dt);

    standing := body.position.y <= player.ground + 0.001;
    if standing && key_pressed(input, .SPACE) player.fall = player.jump_speed;

    player.fall -= player.gravity * dt;
    body.position.y += player.fall * dt;

    if body.position.y < player.ground {
        body.position.y = player.ground;
        player.fall = 0;
    }
}
