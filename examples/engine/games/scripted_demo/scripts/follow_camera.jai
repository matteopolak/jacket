// Keeps the camera behind and above the player, catching up smoothly.
Follow_Camera :: struct @Script {
    distance: float = 7; @range(1,50)
    height: float = 4; @range(0,50)
    sharpness: float = 4; @range(0.1,30) // how quickly it catches up
}

update :: (follow: *Follow_Camera, entity: Entity, game: *Game, dt: float) {
    for view: query(*game.world, .[Player, Transform]) {
        places := column(view, Transform);
        if !places.count continue;

        target := places[0].position;
        camera := transform(game, entity);
        wanted := target + Vec3.{ 0, follow.height, follow.distance };

        camera.position = Ease.damp(camera.position, wanted, follow.sharpness, dt);
        camera.rotation = facing(target - camera.position);

        return;
    }
}

Ease :: #import "Extensions/Ease";
