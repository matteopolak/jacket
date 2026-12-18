// Gives the entity a built-in shape and a physically based material. Scene files can only name
// meshes and materials that are already loaded, so a Look makes its own and this project needs no
// asset files. It runs in the editor's scene view too (@Edit_Mode), so edits show while editing.
Look :: struct @Script @Edit_Mode {
    shape: Shape;
    color: Color = .{ 0.8, 0.8, 0.8, 1 }; // alpha below 1 makes it glass
    roughness: float = 0.5; @range(0,1)
    metallic: float; @range(0,1)
    glow: float; @range(0,20) // the surface emits its own colour
    applied: Color; @transient // what the material was last made from
    applied_finish: Vec3; @transient
    applied_shape: Shape; @transient
}

update :: (look: *Look, entity: Entity, game: *Game, dt: float) {
    finish := Vec3.{ look.roughness, look.metallic, look.glow };
    renderer := get(*game.world, entity, Mesh_Renderer);

    if renderer && look.applied == look.color && look.applied_finish == finish && look.applied_shape == look.shape return;

    name := tprint("look % % % % % % %", look.color.r, look.color.g, look.color.b, look.color.a, look.roughness, look.metallic, look.glow);
    material := find(*game.assets.materials, name);

    if !is_valid(material) {
        material = add_material(*game.assets, .{
            base_color = look.color,
            roughness = max(look.roughness, 0.02),
            metallic = look.metallic,
            emissive = .{ look.color.r, look.color.g, look.color.b, 1 },
            emissive_strength = look.glow,
            alpha_mode = ifx look.color.a < 1 then .BLEND else .OPAQUE,
        }, name);
    }

    look.applied = look.color;
    look.applied_finish = finish;
    look.applied_shape = look.shape;

    mesh := shape_mesh(game, look.shape);

    if renderer {
        renderer.mesh = mesh;
        renderer.material = material;
    } else {
        add(*game.world, entity, Mesh_Renderer.{ mesh = mesh, material = material });
    }
}
