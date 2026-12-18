// A platformer hero for the 2D physics world: A and D (or the arrows) run, Space jumps. The body
// never rotates; a ray straight down says whether there is ground to push off from. Coins (coin.jai)
// add to `score`.
Hero_2D :: struct @Script {
    run_speed: float = 6; @range(0,20)
    jump_speed: float = 11; @range(0,30)
    score: s32;
    grounded: bool; @transient
}

update :: (hero: *Hero_2D, entity: Entity, game: *Game, dt: float) {
    input := *game.input;
    here := body_position_2d(game, entity);

    // Just under the feet. The hero's own body is ignored by starting the ray inside its bottom edge.
    ground := raycast_2d(game, here + Vec2.{ 0, -0.45 }, Vec2.{ 0, -0.2 });

    hero.grounded = ground.hit && ground.entity != entity;

    velocity := linear_velocity_2d(game, entity);
    velocity.x = (axis(input, .A, .D) + axis(input, .LEFT, .RIGHT)) * hero.run_speed;

    if hero.grounded && key_pressed(input, .SPACE) velocity.y = hero.jump_speed;

    set_linear_velocity_2d(game, entity, velocity);
}
