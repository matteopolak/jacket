// A character controller: a capsule moved by collide-and-slide, with step-up, a slope limit,
// ground detection, light pushing of dynamic bodies and riding on kinematic platforms. The
// character is not a body; it moves itself through the world with shape casts.

// A capsule character. Make one with `create_character`, move it with `move_character`.
Character :: struct {
    position: Vec3; // the center of the capsule
    velocity: Vec3; // how it actually moved last call, per second
    on_ground: bool;
    ground_normal: Vec3;
    ground_body: Body_Id;
    radius: float;
    half_height: float; // of the straight part; the capsule is `2 * (half_height + radius)` tall
    max_slope: float = 0.8; // steepest walkable ground, radians
    step_height: float = 0.35;
    skin: float = 0.01;
    push_strength: float = 1;
    filter: Query_Filter; // what the character collides with
    shape: Shape_Id;
}

// Makes a character whose capsule is `height` tall in all, standing with its center at `position`.
//
// ```jai
// hero := create_character(world, .{ 0, 2, 0 }, 0.3, 1.8);
// move_character(world, *hero, .{ 2, -9.81, 0 }, 1.0 / 60);
// ```
create_character :: (world: *Physics_World, position: Vec3, radius: float, height: float) -> Character {
    c: Character;
    c.position = position;
    c.radius = radius;
    c.half_height = max(height * 0.5 - radius, 0);
    c.shape = create_shape_capsule(world, radius, c.half_height);

    return c;
}

// Casts the character's capsule from `from` along unit `dir`.
character_cast :: (world: *Physics_World, c: *Character, from: Vec3, dir: Vec3, distance: float) -> Cast_Hit {
    if distance <= 0 return .{};
    return shape_cast(world, c.shape, .{ position = from }, dir, distance, c.filter);
}

// Moves the character by `desired_velocity * dt`, sliding along what it hits, stepping up small
// ledges and following the ground down. Gravity is the caller's to add to the velocity.
move_character :: (world: *Physics_World, c: *Character, desired_velocity: Vec3, dt: float) {
    start := c.position;
    walk_cos := dcos(c.max_slope);
    was_grounded := c.on_ground;
    delta := desired_velocity * dt;

    // On walkable ground, walk along the ground rather than into it; the ground probe below
    // keeps the character on the surface.
    if was_grounded && desired_velocity.y <= 0.0001 {
        flat := Vec3.{ delta.x, 0, delta.z };
        flat_length := vlen(flat);

        if flat_length > 0 {
            along := reject(flat, c.ground_normal);
            along_length := vlen(along);
            delta = ifx along_length > EPSILON then along * (flat_length / along_length) else flat;
        } else {
            delta = .{};
        }
    }

    // Ride the platform underneath.
    carry := Vec3.{};
    gi := dense_index(world, c.ground_body);

    if was_grounded && gi >= 0 && world.bodies.kind[gi] == .KINEMATIC {
        s := *world.bodies;
        carry = (s.lin_vel[gi] + cross(s.ang_vel[gi], c.position - s.com[gi])) * dt;
    }

    pos := c.position;

    if vlen2(carry) > 0 {
        h := character_cast(world, c, pos, vnorm(carry), vlen(carry) + c.skin);
        if h.hit pos += vnorm(carry) * max(h.distance - c.skin, 0);
        else pos += carry;
    }

    remaining := delta;
    up := Vec3.{ 0, 1, 0 };

    for 0..3 {
        len := vlen(remaining);
        if len < 0.00001 break;

        dir := remaining * (1 / len);
        hit := character_cast(world, c, pos, dir, len + c.skin);

        if !hit.hit {
            pos += remaining;
            break;
        }

        move := max(hit.distance - c.skin, 0);
        if move > len move = len;

        pos += dir * move;
        remaining = remaining - dir * move;
        n := hit.normal;

        // Push light dynamic bodies.
        bi := dense_index(world, hit.body);

        if bi >= 0 && world.bodies.kind[bi] == .DYNAMIC {
            push_dir := -n;
            speed := max(dot(desired_velocity, push_dir), 0);
            rel := dot(world.bodies.lin_vel[bi], push_dir);

            if speed > rel {
                mass := 1 / max(world.bodies.inv_mass[bi], 0.0001);
                apply_impulse_at(world, hit.body, push_dir * ((speed - rel) * mass * 0.5 * c.push_strength), hit.point);
            }
        }

        walkable := n.y >= walk_cos;
        horizontal := Vec3.{ remaining.x, 0, remaining.z };

        // A wall in the way of a grounded character: try to climb it.
        if !walkable && was_grounded && vlen2(horizontal) > 0.000001 && c.step_height > 0 {
            stepped, new_pos := try_step_up(world, c, pos, horizontal, walk_cos);

            if stepped {
                pos = new_pos;
                remaining = Vec3.{ 0, min(remaining.y, 0), 0 };
                continue;
            }
        }

        // Slide: drop the part of the motion into the surface. On steep ground do not slide uphill.
        remaining = remaining - n * dot(remaining, n);
        if !walkable && remaining.y > 0 remaining.y = 0;
    }

    // Ground check, following the ground down a little when we were standing.
    probe := c.skin * 3;
    if was_grounded && desired_velocity.y <= 0.0001 probe += c.step_height;

    ground := character_cast(world, c, pos, .{ 0, -1, 0 }, probe);

    // The capsule may have touched a corner first; look straight down from under its rim too.
    if !ground.hit || ground.normal.y < walk_cos {
        base := pos - Vec3.{ 0, c.half_height, 0 };
        reach := c.radius + probe;
        best := FLT_BIG;
        offsets := Vec3.[.{ 0, 0, 0 }, .{ 1, 0, 0 }, .{ -1, 0, 0 }, .{ 0, 0, 1 }, .{ 0, 0, -1 }];

        for o: offsets {
            r := raycast(world, .{ base + o * c.radius, .{ 0, -1, 0 } }, reach, c.filter);

            if r.hit && r.normal.y >= walk_cos && r.distance < best {
                best = r.distance;
                ground = .{ hit = true, body = r.body, point = r.point, normal = r.normal, distance = r.distance - c.radius };
            }
        }
    }

    c.on_ground = false;
    c.ground_normal = up;
    c.ground_body = .{};

    if ground.hit && ground.normal.y >= walk_cos {
        c.on_ground = true;
        c.ground_normal = ground.normal;
        c.ground_body = ground.body;

        // Settle onto the ground, keeping a skin of air.
        drop := ground.distance - c.skin;
        if drop > 0 && (was_grounded || drop <= c.skin * 2) pos.y -= drop;
        else if drop < 0 pos.y -= drop;
    }

    c.position = pos;
    if dt > 0 c.velocity = (pos - start) * (1 / dt);
}

// Tries to climb a ledge: look ahead for a walkable surface higher than where we stand (by at most
// the step height), then move up onto it and forward by the motion we have left.
try_step_up :: (world: *Physics_World, c: *Character, pos: Vec3, horizontal: Vec3, walk_cos: float) -> bool, Vec3 {
    up_dist := c.step_height;
    hit_up := character_cast(world, c, pos, .{ 0, 1, 0 }, up_dist + c.skin);

    if hit_up.hit up_dist = max(hit_up.distance - c.skin, 0);
    if up_dist < 0.001 return false, pos;

    len := vlen(horizontal);
    dir := horizontal * (1 / len);

    // Look a little further than this frame's motion, so the capsule's rounded bottom clears the edge.
    probe := max(len, c.radius) + c.skin;
    raised := pos + Vec3.{ 0, up_dist, 0 };
    ahead_hit := character_cast(world, c, raised, dir, probe);
    reach := probe;

    if ahead_hit.hit reach = max(ahead_hit.distance - c.skin, 0);
    if reach < 0.001 return false, pos;

    ahead := raised + dir * reach;
    down := character_cast(world, c, ahead, .{ 0, -1, 0 }, up_dist + c.skin * 2);

    if !down.hit || down.normal.y < walk_cos return false, pos;

    land_y := ahead.y - max(down.distance - c.skin, 0);
    if land_y - pos.y < 0.005 return false, pos;

    // Up onto the ledge, then forward: at least as far as the capsule needs to stand on it, so that the
    // ground check afterwards finds the ledge and not the floor below.
    lifted := Vec3.{ pos.x, land_y, pos.z };
    travel := max(len, reach);
    forward := character_cast(world, c, lifted, dir, travel + c.skin);
    moved := travel;

    if forward.hit moved = max(forward.distance - c.skin, 0);

    return true, lifted + dir * moved;
}
