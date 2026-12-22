// Circles a point at a steady pace, always looking at it. Hold the left mouse button and drag to
// take over; scroll to move closer. A controller's right stick takes over the same way. It carries on from wherever you left it.
Orbit_Camera :: struct @Script {
    target: Vec3 = .{ 0, 1, 0 };
    radius: float = 14; @range(2,100)
    height: float = 6; @range(-20,60)
    speed: float = 8; @range(-90,90) // degrees per second
    angle: float = 0.6; // radians
}

update :: (orbit: *Orbit_Camera, entity: Entity, game: *Game, dt: float) {
    input := *game.input;

    if key_down(input, .MOUSE_LEFT) {
        orbit.angle -= input.mouse_delta.x * 0.006;
        orbit.height = clamp(orbit.height + input.mouse_delta.y * 0.05, -20, 60);
    } else if input.pad.right_stick.x != 0 || input.pad.right_stick.y != 0 {
        orbit.angle -= input.pad.right_stick.x * 2 * dt;
        orbit.height = clamp(orbit.height - input.pad.right_stick.y * 12 * dt, -20, 60);
    } else {
        orbit.angle += orbit.speed * PI / 180 * dt;
    }

    orbit.radius = clamp(orbit.radius - input.wheel, 2, 100);

    body := transform(game, entity);
    body.position = orbit.target + Vec3.{ cos(orbit.angle) * orbit.radius, orbit.height, sin(orbit.angle) * orbit.radius };
    body.rotation = facing(orbit.target - body.position);
}
