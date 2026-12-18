// Gives the entity a built-in shape with a plain colour. Scene files name meshes and materials that
// must already be loaded; a Look makes its own, so this game needs no asset files. It runs in the
// editor's scene view too (@Edit_Mode), so the shapes show while editing.
Look :: struct @Script @Edit_Mode {
    shape: Shape;
    color: Color = .{ 0.8, 0.8, 0.8, 1 };
    roughness: float = 0.5; @range(0,1)
}

update :: (look: *Look, entity: Entity, game: *Game, dt: float) {
    mesh := shape_mesh(game, look.shape);
    material := plain_material(game, look.color, look.roughness);

    renderer := get(*game.world, entity, Mesh_Renderer);

    if !renderer {
        add(*game.world, entity, Mesh_Renderer.{ mesh = mesh, material = material });
        return;
    }

    renderer.mesh = mesh;
    renderer.material = material;
}
