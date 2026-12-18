// The Paint tool: drag over the ground to leave small coloured blobs where the pointer touches it. The circle under the
// pointer shows the brush. One drag is one undo step.

Paint_Tool :: struct @Tool("Paint") {
    brush: float = 0.8; // world units
    spacing: float = 0.7; // between blobs
    hovering: bool;
    point: Vec3;
    normal: Vec3;
    last: Vec3;
    painted: s32;
    color: Color = .{ 0.9, 0.35, 0.2, 1 };
}

hover :: (tool: *Paint_Tool, ed: *Ed.Editor, input: Ed.Tool_Input) {
    touch(tool, ed, input);
}

press :: (tool: *Paint_Tool, ed: *Ed.Editor, input: Ed.Tool_Input) {
    touch(tool, ed, input);
    tool.last = Vec3.{ 1.0e9, 1.0e9, 1.0e9 };
    dab(tool, ed);
}

drag :: (tool: *Paint_Tool, ed: *Ed.Editor, input: Ed.Tool_Input) {
    touch(tool, ed, input);
    dab(tool, ed);
}

release :: (tool: *Paint_Tool, ed: *Ed.Editor, input: Ed.Tool_Input) {
    // Rotate the paint through a few colours for the next drag.
    tool.color = .{ tool.color.g, tool.color.b, tool.color.r, 1 };
}

draw :: (tool: *Paint_Tool, ed: *Ed.Editor, canvas: *Ed.Tool_Canvas) {
    if !tool.hovering return;

    Ed.canvas_circle(canvas, tool.point + tool.normal * 0.05, tool.brush, tool.color, tool.normal);
    Ed.canvas_text(canvas, tool.point + tool.normal * (tool.brush + 0.3), tprint("% blobs", tool.painted), .{ 1, 1, 1, 1 });
}

#scope_file

// Finds what the pointer is over.
touch :: (tool: *Paint_Tool, ed: *Ed.Editor, input: Ed.Tool_Input) {
    hit := Ed.raycast_scene(ed, input.ray);

    tool.hovering = hit.hit;
    tool.point = hit.point;
    tool.normal = hit.normal;
}

// Leaves a blob at the pointer unless the last one is close.
dab :: (tool: *Paint_Tool, ed: *Ed.Editor) {
    if !tool.hovering || length(tool.point - tool.last) < tool.spacing return;

    tool.last = tool.point;
    tool.painted += 1;

    blob := Ed.spawn_entity(ed, .SPHERE, tool.point + tool.normal * (tool.brush * 0.25));

    Ed.set_name(ed, blob, "Paint blob");

    placed, _ := Ed.get_component(ed, blob, Transform);
    placed.scale = .{ tool.brush, tool.brush * 0.5, tool.brush };
    Ed.set_component(ed, blob, placed);

    renderer, _ := Ed.get_component(ed, blob, Mesh_Renderer);
    renderer.material = plain_material(ed.game, tool.color, 0.6);
    Ed.set_component(ed, blob, renderer);
}
