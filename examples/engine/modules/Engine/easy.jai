// Short ways to build a scene from code. Each returns the new entity, which can be changed further
// with `get(*game.world, e, Component)` or `transform(game, e)`.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// spawn_camera(game, .{ 0, 2, 6 }, look_at = .{ 0, 0, 0 });
// spawn_sun(game, .{ -1, -2, -1 });
// box := spawn_shape(game, .BOX, .{ 0, 0.5, 0 }, color = .{ 0.9, 0.2, 0.2, 1 });
// assert(has(*game.world, box, Mesh_Renderer));
// ```

// The shapes `spawn_shape` makes, each one unit across.
Shape :: enum u8 {
    BOX;
    SPHERE;
    CAPSULE;
    CYLINDER;
    PLANE; // 10 by 10, facing up
    TORUS;
}

// A camera at `position`, facing `look_at`. It becomes the main camera unless one has a higher
// priority.
spawn_camera :: (game: *Game, position: Vec3, look_at := Vec3.{ 0, 0, 0 }, fov := 60.0) -> Entity {
    rotation := facing(look_at - position);
    return spawn_with(*game.world, Transform.{ position = position, rotation = rotation }, Camera.{ fov = fov }, Audio_Listener.{});
}

// A sun: a directional light shining along `direction`, casting shadows.
spawn_sun :: (game: *Game, direction := Vec3.{ -0.4, -1, -0.3 }, intensity := 3.0, color := Color.{ 1, 0.96, 0.9, 1 }) -> Entity {
    return spawn_with(*game.world, Transform.{ rotation = facing(direction) }, Light.{ kind = .DIRECTIONAL, intensity = intensity, color = color });
}

// A point light at `position`, reaching `range` metres.
spawn_light :: (game: *Game, position: Vec3, color := Color.{ 1, 1, 1, 1 }, intensity := 3.0, range := 10.0) -> Entity {
    return spawn_with(*game.world, Transform.{ position = position }, Light.{ kind = .POINT, color = color, intensity = intensity, range = range, cast_shadows = false });
}

// A built-in shape with a plain material. Meshes are shared between shapes of the same kind, and
// materials between shapes of the same colour and finish.
spawn_shape :: (game: *Game, shape: Shape, position := Vec3.{}, color := Color.{ 0.8, 0.8, 0.8, 1 }, roughness := 0.5, metallic := 0.0, scale := Vec3.{ 1, 1, 1 }) -> Entity {
    mesh := shape_mesh(game, shape);
    material := plain_material(game, color, roughness, metallic);
    return spawn_mesh(game, mesh, material, position, scale);
}

// An entity drawing `mesh` with `material`.
spawn_mesh :: (game: *Game, mesh: Mesh_Handle, material: Material_Handle, position := Vec3.{}, scale := Vec3.{ 1, 1, 1 }) -> Entity {
    return spawn_with(*game.world, Transform.{ position = position, scale = scale }, Mesh_Renderer.{ mesh = mesh, material = material });
}

// A sprite. With `screen_space`, `position` and `size` are in pixels from the top left; otherwise
// in world units.
spawn_sprite :: (game: *Game, texture: Texture_Handle, position: Vec3, size := Vec2.{ 1, 1 }, color := Color.{ 1, 1, 1, 1 }, screen_space := false, layer: s32 = 0) -> Entity {
    return spawn_with(*game.world, Transform.{ position = position }, Sprite.{ texture = texture, size = size, color = color, screen_space = screen_space, layer = layer });
}

// Text. With `screen_space` (the default), `position` is in pixels from the top left.
spawn_text :: (game: *Game, text: string, position: Vec3, size := 16.0, color := Color.{ 1, 1, 1, 1 }, screen_space := true) -> Entity {
    return spawn_with(*game.world, Transform.{ position = position }, Text_Label.{ text = intern(text), size = size, color = color, screen_space = screen_space });
}

// Gives an entity a name, shown in the editor and found with `find_named`.
set_name :: (game: *Game, e: Entity, name: string) {
    add(*game.world, e, Name.{ text = intern(name) });
}

// The first entity with this name, or NO_ENTITY.
find_named :: (game: *Game, name: string) -> Entity {
    for view: query(*game.world, .[Name]) {
        names := column(view, Name);
        for names if it.text == name return entities(view)[it_index];
    }

    return NO_ENTITY;
}

// A material with only a colour and a finish, shared by every caller asking for the same one.
plain_material :: (game: *Game, color: Color, roughness := 0.5, metallic := 0.0) -> Material_Handle {
    name := tprint("plain %,%,%,%/%/%", color.r, color.g, color.b, color.a, roughness, metallic);
    found := find(*game.assets.materials, name);
    if is_valid(found) return found;

    return add_material(*game.assets, .{ base_color = color, roughness = roughness, metallic = metallic, alpha_mode = ifx color.a < 1 then .BLEND else .OPAQUE }, name);
}

// The shared mesh of a built-in shape.
shape_mesh :: (game: *Game, shape: Shape) -> Mesh_Handle {
    name := tprint("shape %", shape);
    found := find(*game.assets.meshes, name);

    if is_valid(found) return found;

    mesh: Mesh;

    if shape == {
        case .BOX; mesh = make_box();
        case .SPHERE; mesh = make_sphere();
        case .CAPSULE; mesh = make_capsule();
        case .CYLINDER; mesh = make_cylinder();
        case .PLANE; mesh = make_plane();
        case .TORUS; mesh = make_torus();
    }

    return add_mesh(*game.assets, mesh, name);
}

// The rotation that turns the forward axis (-z) to face `direction`.
facing :: (direction: Vec3) -> Quat {
    return quat_look(normalize_or_zero(direction));
}
