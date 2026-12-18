#import "String";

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

    wanted := Material.{
        base_color = look.color,
        roughness = max(look.roughness, 0.02),
        metallic = look.metallic,
        emissive = .{ look.color.r, look.color.g, look.color.b, 1 },
        emissive_strength = look.glow,
        alpha_mode = ifx look.color.a < 1 then .BLEND else .OPAQUE,
    };

    // Looks that match share one material, found by what it is, not by its name.
    material: Material_Handle;
    pool := *game.assets.materials;

    for pool.items {
        handle := Material_Handle.{ cast(u32) it_index, pool.generations[it_index] };
        if get(pool, handle) && same_finish(it, wanted) && begins_with(name_of(pool, handle), "Look ") material = handle;
    }

    if !is_valid(material) material = add_material(*game.assets, wanted, look_name(look));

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

// What a Look's material is called in the editor: its colour, roughness and what kind of surface it
// is, such as "Look #ffe39e rough 0.5 metal".
look_name :: (look: *Look) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    hex := to_hex(to_srgb8(Linear_Rgb.{ look.color.r, look.color.g, look.color.b }), temp);

    print_to_builder(*builder, "Look % rough %", hex, formatFloat(look.roughness));

    if look.metallic >= 0.5 append(*builder, " metal");
    if look.color.a < 1 append(*builder, " glass");
    if look.glow > 0 append(*builder, " glow");

    return builder_to_string(*builder, allocator = temp);
}

// Whether two materials have the same colour and finish, the fields a Look sets.
same_finish :: (a: Material, b: Material) -> bool {
    return a.base_color == b.base_color && a.roughness == b.roughness && a.metallic == b.metallic && a.emissive == b.emissive && a.emissive_strength == b.emissive_strength && a.alpha_mode == b.alpha_mode;
}
