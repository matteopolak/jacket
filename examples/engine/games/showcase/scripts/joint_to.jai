// Joins the entity's rigid body to another one with a physics joint, once both bodies exist.
// A hinge swings, a ball turns every way, a slider slides, a distance joint is a rope, fixed
// holds still. `anchor` is where the joint sits, in this entity's own space.
Joint_Kind :: enum u8 {
    HINGE;
    BALL;
    FIXED;
    SLIDER;
    ROPE;
}

Joint_To :: struct @Script {
    other: Entity;
    kind: Joint_Kind;
    anchor: Vec3;
    axis: Vec3 = .{ 0, 0, 1 }; // hinge and slider
    limit: float; @range(0,180) // hinge: swing either side of where it starts, degrees (0: free)
    joint: Phys.Joint_Id; @transient
}

update :: (link: *Joint_To, entity: Entity, game: *Game, dt: float) {
    service := physics(game);
    if !service || !alive(*game.world, link.other) return;

    // Joints belong to the physics world, which is rebuilt when play restarts.
    if Phys.joint_index(service.world, link.joint) >= 0 return;

    a, found_a := body_id(service, game, entity);
    b, found_b := body_id(service, game, link.other);

    if !found_a || !found_b return;

    place := world_transform(*game.world, entity);
    anchor := place.position + place.rotation * (place.scale * link.anchor);

    desc: Phys.Joint_Desc;

    if link.kind == {
        case .HINGE;
            desc = Phys.joint_hinge(a, b, anchor, place.rotation * link.axis);
            desc.limit_enabled = link.limit > 0;
            desc.lower = -link.limit * PI / 180;
            desc.upper = link.limit * PI / 180;
        case .BALL; desc = Phys.joint_ball(a, b, anchor);
        case .FIXED; desc = Phys.joint_fixed(a, b, anchor);
        case .SLIDER; desc = Phys.joint_slider(a, b, anchor, place.rotation * link.axis);
        case .ROPE;
            far := world_position(*game.world, link.other);
            length := length(anchor - far);

            desc = Phys.joint_distance(a, b, anchor, far, 0, length);
    }

    link.joint = Phys.add_joint(service.world, desc);
}

#scope_file

// The physics body of an entity, once the world has made it. The engine has no joint component
// yet, so a script reads the id the world left in `Rigid_Body.handle` (index, then generation).
body_id :: (service: *Physics_Service, game: *Game, e: Entity) -> Phys.Body_Id, bool {
    body := get(*game.world, e, Rigid_Body);
    if !body || !body.handle return .{}, false;

    id := Phys.Body_Id.{ cast(u32) (body.handle & 0xFFFF_FFFF), cast(u32) (body.handle >> 32) };

    return id, Phys.is_valid(service.world, id);
}
