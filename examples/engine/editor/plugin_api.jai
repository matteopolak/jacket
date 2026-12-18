// What editor plugins call (see plugins.jai). Every procedure here that changes the scene is recorded for undo
// without the plugin doing anything: a command, a hook and a tool's stroke are each one undo step, and what a button or
// slider handler changes is one step per frame. A change made behind the API's back (writing through a component
// pointer, calling the engine's `add`) is not recorded.
//
// Reading: `selected_entities`, `get_component`, `entity_name`, `raycast_scene`, `find_mesh`, `find_material`, `find_texture`.
// Changing: `select_entities`, `spawn_entity`, `destroy_entity`, `clone_entity`, `set_name`, `reparent_entity`, `set_component`,
// `set_field`, `remove_component`, `open_scene`, `save_scene_as`. Console: `log` writes to the Console pane. Drawing:
// the panes use Extensions/UI; a tool draws with `canvas_line`, `canvas_circle` and `canvas_text` on its canvas.

// --- Selection ---

// The selected entities, the primary one last. In temporary storage.
selected_entities :: (ed: *Editor) -> [] Entity {
    list: [..] Entity;
    list.allocator = temp;

    for ed.selection if it != ed.primary array_add(*list, it);
    if is_valid(ed.primary) && is_selected(ed, ed.primary) array_add(*list, ed.primary);

    return list;
}

// Selects exactly these entities (dead ones are skipped); the last one becomes the primary one.
select_entities :: (ed: *Editor, entities: [] Entity) {
    clear_selection(ed);

    for entities if alive(*ed.game.world, it) select_add(ed, it);
}

// --- Entities ---

// Makes an entity of a kind at a position (under `parent`, or at the top), selects it and returns it.
spawn_entity :: (ed: *Editor, kind := Create_Kind.EMPTY, position := Vec3.{}, parent := NO_ENTITY) -> Entity {
    open_implicit_group(ed);
    return create_entity(ed, kind, position, parent);
}

// Deletes an entity and what is under it. Returns false when it is already gone.
destroy_entity :: (ed: *Editor, entity: Entity) -> bool {
    open_implicit_group(ed);
    return delete_entity(ed, entity);
}

// Copies an entity and what is under it, returning the copy (NO_ENTITY when `entity` is dead).
clone_entity :: (ed: *Editor, entity: Entity) -> Entity {
    open_implicit_group(ed);
    return duplicate_entity(ed, entity);
}

// The name the hierarchy shows for an entity.
entity_name :: (ed: *Editor, entity: Entity) -> string {
    return name_of(*ed.game.world, entity);
}

// Renames an entity.
set_name :: (ed: *Editor, entity: Entity, name: string) -> bool {
    open_implicit_group(ed);
    return rename_entity(ed, entity, name);
}

// Makes `entity` a child of `parent` (NO_ENTITY: a root); it stays where it is in the world.
reparent_entity :: (ed: *Editor, entity: Entity, parent: Entity) -> bool {
    open_implicit_group(ed);
    return reparent(ed, entity, parent);
}

// --- Components ---

// A copy of an entity's component, and whether it has one. Change it with `set_component` or `set_field`.
get_component :: (ed: *Editor, entity: Entity, $T: Type) -> T, bool {
    found := get(*ed.game.world, entity, T);
    if !found return .{}, false;

    return found.*, true;
}

// Gives an entity the component, or changes it when it has one. Returns false for a dead entity.
set_component :: (ed: *Editor, entity: Entity, value: $T) -> bool {
    world := *ed.game.world;
    if !alive(world, entity) return false;

    open_implicit_group(ed);

    info := component_info(T);

    if !has_raw(world, entity, info.id) add_component_cmd(ed, entity, info);

    // One field with no name that spans the component: the history names the step after the component.
    whole := Field.{ kind = .HEADER, offset = 0, size = size_of(T) };
    copy := value;

    set_field_bytes(ed, component_target(entity, info.id), whole, bytes_of(*copy));

    return true;
}

// Changes one field of an entity's component ("fov", or "stats.health" inside a nested struct). Returns false when
// there is no such component or field, or the value is not the field's type.
set_field :: (ed: *Editor, entity: Entity, $T: Type, name: string, value: $V) -> bool {
    world := *ed.game.world;
    info := component_info(T);

    if !alive(world, entity) || !has_raw(world, entity, info.id) return false;

    field := find_field(struct_fields(info.info,, temp), name);

    if !field || field.size != size_of(V) {
        log("set_field: % has no field '%' of %", info.name, name, V, level = .ERROR);
        return false;
    }

    open_implicit_group(ed);

    // A slider's moves while the button is down are one edit.
    if ed.ui && ed.ui.pressed && !ed.undo.drag_token {
        begin_drag(ed);
        ed.plugins.api_drag = true;
    }

    copy := value;

    return set_field_bytes(ed, component_target(entity, info.id), field.*, bytes_of(*copy));
}

// Takes a component off an entity. Returns false when it has none.
remove_component :: (ed: *Editor, entity: Entity, $T: Type) -> bool {
    open_implicit_group(ed);
    return remove_component_cmd(ed, entity, component_info(T));
}

// Draws the editor's own widget for one field of the entity's component, so a custom inspector can put its
// widgets between the default ones.
default_field :: (ed: *Editor, entity: Entity, $T: Type, name: string) {
    info := component_info(T);
    field := find_field(struct_fields(info.info,, temp), name);

    if !field {
        log("default_field: % has no field '%'", info.name, name, level = .ERROR);
        return;
    }

    one: [..] Field;
    one.allocator = temp;
    array_add(*one, field.*);

    struct_editor(ed, component_target(entity, info.id), one);
}

// --- Scenes and assets ---

// Replaces the scene with the one in a file. Returns false, leaving the scene as it was, when it cannot be read.
open_scene :: (ed: *Editor, path: string) -> bool {
    return editor_open_scene(ed, path);
}

// Writes the scene to a file and remembers the path.
save_scene_as :: (ed: *Editor, path: string) -> bool {
    return editor_save_scene(ed, path);
}

// The open scene's file, or "" for a scene that was never saved.
scene_path :: (ed: *Editor) -> string {
    return ed.scene_path;
}

// The mesh with this name (a name it was added under, or the file it came from), or an invalid handle.
find_mesh :: (ed: *Editor, name: string) -> Mesh_Handle {
    return find(*ed.game.assets.meshes, name);
}

// The material with this name, or an invalid handle.
find_material :: (ed: *Editor, name: string) -> Material_Handle {
    return find(*ed.game.assets.materials, name);
}

// The texture with this name, or an invalid handle.
find_texture :: (ed: *Editor, name: string) -> Texture_Handle {
    return find(*ed.game.assets.textures, name);
}

// --- Looking at the scene ---

// What a ray found in the scene.
Scene_Hit :: struct {
    hit: bool;
    entity: Entity;
    distance: float; // along the ray, in the world
    point: Vec3;
    normal: Vec3;
}

// The nearest surface of the scene's meshes the ray touches (the editor-only helpers are skipped). An entity with a
// mesh is hit on its triangles; one without (a light, an empty) on its small pick box.
raycast_scene :: (ed: *Editor, ray: Ray3, max_distance: float = 10000) -> Scene_Hit {
    game := ed.game;
    world := *game.world;
    best: Scene_Hit;
    best.distance = max_distance;

    for view: query(world, .[Transform, World_Matrix], .[Editor_Only]) {
        matrices := column(view, World_Matrix);
        list := entities(view);

        for matrix, i: matrices {
            placed := matrix.transform;
            local := Ray3.{ to_local_point(placed, ray.origin), to_local_direction(placed, ray.direction) };

            _, near := raycast(local, pick_bounds(game, list[i]), best.distance);

            if !near continue;

            renderer := get(world, list[i], Mesh_Renderer);
            mesh := ifx renderer then get(*game.assets.meshes, renderer.mesh) else null;

            if !mesh || !mesh.indices.count {
                hit, ok := raycast(local, pick_bounds(game, list[i]), best.distance);

                if ok && hit.distance < best.distance {
                    best = .{ true, list[i], hit.distance, transform_point(placed, hit.point), normalize(transform_direction(placed, hit.normal)) };
                }

                continue;
            }

            triangle := 0;

            while triangle + 2 < mesh.indices.count {
                a := mesh.vertices[mesh.indices[triangle]].position;
                b := mesh.vertices[mesh.indices[triangle + 1]].position;
                c := mesh.vertices[mesh.indices[triangle + 2]].position;

                hit, ok := raycast(local, Triangle3.{ a, b, c }, best.distance);

                if ok && hit.distance < best.distance {
                    best = .{ true, list[i], hit.distance, transform_point(placed, hit.point), normalize(transform_direction(placed, hit.normal)) };
                }

                triangle += 3;
            }
        }
    }

    return best;
}

// --- Panes and tools ---

// Asks for the pane that is drawing to be built again every frame. Call it from `draw`. A pane with controls is better
// off with `watch_frames` in the functions of the labels that change.
refresh_every_frame :: (ed: *Editor) {
    if ed.plugins.drawing ed.plugins.drawing.every_frame = true;
}

// Call these inside the function of a `label(data, fn)` (or any widget that reads a value from a function) so the widget
// updates when what it reads changes: `watch_values` for edits to components (a slider, undo), `watch_scene` for
// entities made, deleted, renamed or selected, `watch_frames` for every frame.
watch_values :: (ed: *Editor) {
    get(ed.values_signal);
}

watch_scene :: (ed: *Editor) {
    get(ed.structure_signal);
}

watch_frames :: (ed: *Editor) {
    get(ed.frame_signal);
}

// A line over the viewport, in world positions and `width` pixels wide.
canvas_line :: (canvas: *Tool_Canvas, from: Vec3, to: Vec3, color: Color, width := 2.0) {
    ed := canvas.ed;

    a, a_visible := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, from);
    b, b_visible := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, to);

    if !a_visible || !b_visible return;

    shape := add_tool_shape(ed, .STROKE, color, width);

    add_point(shape, a);
    add_point(shape, b);
}

// A circle over the viewport lying on a plane: `center`, `radius` in world units and the plane's `normal`.
canvas_circle :: (canvas: *Tool_Canvas, center: Vec3, radius: float, color: Color, normal := Vec3.{ 0, 1, 0 }, width := 2.0) {
    ed := canvas.ed;

    // Two axes in the plane.
    up := ifx abs(normal.y) < 0.99 then Vec3.{ 0, 1, 0 } else Vec3.{ 1, 0, 0 };
    u := normalize(cross(normal, up));
    v := cross(normal, u);

    shape := add_tool_shape(ed, .STROKE, color, width);
    steps := 32;

    for step: 0..steps {
        angle := cast(float) step / cast(float) steps * 2 * PI;
        point := center + (u * cos(angle) + v * sin(angle)) * radius;
        pixel, visible := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, point);

        if !visible || shape.count >= GIZMO_MAX_POINTS {
            shape.count = 0;
            return;
        }

        add_point(shape, pixel);
    }
}

// A line of text over the viewport at a world position.
canvas_text :: (canvas: *Tool_Canvas, at: Vec3, words: string, color: Color) {
    ed := canvas.ed;

    pixel, visible := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, at);
    if !visible return;

    array_add(*ed.plugins.texts, .{ pixel, copy_string(words), color });
}

#scope_file

// Makes sure the edits that follow share one undo group when no command, hook or stroke is running: what a button or
// slider handler does is one step. `editor_frame` closes it.
open_implicit_group :: (ed: *Editor) {
    if ed.undo.group_depth > 0 return;

    begin_group(ed);
    ed.plugins.implicit_group = true;
}

add_tool_shape :: (ed: *Editor, kind: Gizmo_Shape_Kind, color: Color, width: float) -> *Gizmo_Shape {
    shape := array_add(*ed.plugins.shapes);
    shape.* = .{ kind = kind, color = color, width = width };

    return shape;
}
