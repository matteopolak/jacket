// Walks a character controller with WASD or the arrow keys. The controller is a capsule the
// physics world moves for you: it slides along walls, steps up kerbs and pushes crates.
Walker :: struct @Script {
    speed: float = 4; @range(0,20)
}

update :: (walker: *Walker, entity: Entity, game: *Game, dt: float) {
    body := get(*game.world, entity, Character_Controller);
    if !body return;

    input := *game.input;
    walk := wasd(input) + Vec2.{ axis(input, .LEFT, .RIGHT), axis(input, .DOWN, .UP) };

    if length_squared(walk) > 1 walk = normalize_or_zero(walk);

    body.desired = Vec3.{ walk.x, 0, -walk.y } * walker.speed;
}
