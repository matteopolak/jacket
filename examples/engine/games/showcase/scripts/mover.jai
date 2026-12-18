// Slides the entity back and forth along an axis. Put it on a kinematic body (3D or 2D) and the
// physics world carries whatever stands on it, and pushes whatever is in the way.
Mover :: struct @Script {
    axis: Vec3 = .{ 0, 1, 0 };
    distance: float = 2; @range(0,50) // each way from where it starts
    seconds: float = 4; @range(0.1,60) // a full there-and-back
    clock: float;
    home: Vec3; @transient
}

start :: (mover: *Mover, entity: Entity, game: *Game) {
    mover.home = transform(game, entity).position;
}

update :: (mover: *Mover, entity: Entity, game: *Game, dt: float) {
    mover.clock += dt;
    transform(game, entity).position = mover.home + mover.axis * (sin(mover.clock * 2 * PI / mover.seconds) * mover.distance);
}
