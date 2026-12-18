// Puts the camera over a named entity, easing toward it so quick jumps do not jerk the view.
Follow_2D :: struct @Script {
    target: string = "Hero";
    sharpness: float = 4; @range(0.1,30)
    lift: float = 1.5; @range(-5,5) // looks a little above the target
}

update :: (follow: *Follow_2D, entity: Entity, game: *Game, dt: float) {
    target := find_named(game, follow.target);
    if !alive(*game.world, target) return;

    wanted := world_position(*game.world, target) + Vec3.{ 0, follow.lift, 0 };
    camera := transform(game, entity);

    wanted.z = camera.position.z;
    camera.position = Ease.damp(camera.position, wanted, follow.sharpness, dt);
}

#scope_file

Ease :: #import "Extensions/Ease";
