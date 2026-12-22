// The scene of the particles demo: a camp fire (flames, smoke and sparks) and a fountain on a
// lawn, all made of procedural shapes and particles.

#import "Basic";
#import "Extensions/Linear";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Engine_Math";

Demo :: struct {
    fire: Entity;
    smoke: Entity;
    sparks: Entity;
    fountain: Entity;
}

// Builds the lawn, the camp fire and the fountain. Returns the emitters so the demo can drive them.
build_particles_demo :: (game: *Game) -> Demo {
    demo: Demo;

    spawn_camera(game, .{ 0, 2.4, 6.5 }, look_at = .{ 0, 1, 0 });
    spawn_sun(game, .{ -0.5, -1, -0.4 }, intensity = 0.8, color = .{ 0.6, 0.7, 1, 1 });
    spawn_shape(game, .PLANE, color = .{ 0.12, 0.2, 0.12, 1 }, roughness = 0.95, scale = .{ 4, 1, 4 });

    // The camp fire at the left: a ring of stones, two logs and a flickering light.
    fire_place := Vec3.{ -3, 0, 0 };

    for 0..7 {
        angle := cast(float) it / 8 * 2 * PI;
        stone := spawn_shape(game, .SPHERE, fire_place + Vec3.{ cos(angle) * 0.8, 0.12, sin(angle) * 0.8 }, color = .{ 0.35, 0.35, 0.37, 1 }, roughness = 0.9, scale = .{ 0.4, 0.26, 0.4 });
        transform(game, stone).rotation = quat_axis_angle(.{ 0, 1, 0 }, angle);
    }

    for 0..1 {
        log := spawn_shape(game, .CYLINDER, fire_place + Vec3.{ 0, 0.14, 0 }, color = .{ 0.28, 0.17, 0.09, 1 }, roughness = 0.9, scale = .{ 0.18, 1.1, 0.18 });
        tilt := quat_axis_angle(.{ 0, 0, 1 }, PI / 2);
        turn := quat_axis_angle(.{ 0, 1, 0 }, cast(float) it * PI / 2 + 0.4);
        transform(game, log).rotation = turn * tilt;
    }

    demo.fire = spawn_particles(game, .FIRE, fire_place + Vec3.{ 0, 0.25, 0 });
    set_name(game, demo.fire, "fire");

    smoke := particle_preset(.SMOKE);
    smoke.space = .WORLD;
    smoke.seed = 5;
    demo.smoke = spawn_with(*game.world, Transform.{ position = fire_place + Vec3.{ 0, 1, 0 } }, smoke, Name.{ intern("smoke") });

    sparks := particle_preset(.SPARKS);
    sparks.seed = 9;
    demo.sparks = spawn_with(*game.world, Transform.{ position = fire_place + Vec3.{ 0, 0.5, 0 } }, sparks, Name.{ intern("sparks") });

    glow := spawn_light(game, fire_place + Vec3.{ 0, 0.9, 0 }, color = .{ 1, 0.5, 0.2, 1 }, intensity = 8, range = 9);

    add(*game.world, glow, Behaviour.{ update = (game: *Game, e: Entity, dt: float) {
        t := cast(float) game.time.time;
        light := get(*game.world, e, Light);
        light.intensity = 8 + sin(t * 17) * 1.2 + sin(t * 7.3 + 1) * 1.5 + sin(t * 31) * 0.6;
    } });

    // The fountain at the right: a basin, a pillar and the water.
    water_place := Vec3.{ 3, 0, 0 };

    spawn_shape(game, .CYLINDER, water_place + Vec3.{ 0, 0.15, 0 }, color = .{ 0.55, 0.55, 0.58, 1 }, roughness = 0.6, scale = .{ 2.6, 0.3, 2.6 });
    spawn_shape(game, .CYLINDER, water_place + Vec3.{ 0, 0.6, 0 }, color = .{ 0.55, 0.55, 0.58, 1 }, roughness = 0.6, scale = .{ 0.3, 1.2, 0.3 });

    water := particle_preset(.FOUNTAIN);
    water.collision_plane_y = 0.3;
    water.seed = 21;
    demo.fountain = spawn_with(*game.world, Transform.{ position = water_place + Vec3.{ 0, 1.25, 0 } }, water, Name.{ intern("fountain") });

    spawn_text(game, "WASD/arrows or sticks: move   Esc/View: quit   P/Menu: pause   R/Y: restart\n1-4: fire, smoke, sparks, fountain on/off   B or A button: burst of sparks", .{ 16, 16, 0 });

    return demo;
}

// Keys: 1-4 switch an effect, B (controller A) bursts sparks, R (Y) restarts every effect, P (Menu)
// pauses.
drive_particles_demo :: (game: *Game, demo: Demo) {
    input := *game.input;

    effects := Entity.[demo.fire, demo.smoke, demo.sparks, demo.fountain];
    keys := Key.[._1, ._2, ._3, ._4];

    for key, i: keys {
        if !key_pressed(input, key) continue;

        emitter := get(*game.world, effects[i], Particle_Emitter);
        emitter.playing = !emitter.playing;
    }

    if key_pressed(input, .B) || key_pressed(input, .PAD_A) emit_burst(game, demo.sparks, 60);
    if key_pressed(input, .R) || key_pressed(input, .PAD_Y) for effects restart_particles(game, it);
    if key_pressed(input, .P) || key_pressed(input, .PAD_START) game.state = ifx game.state == .PLAYING then Play_State.PAUSED else .PLAYING;
}
