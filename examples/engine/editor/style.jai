// The editor's look shared by its panes: icon tints by kind, the icon an entity shows, and text
// elided to fit.

TINT_LIGHT :: Color.{ 1.0, 0.784, 0.341, 1 };
TINT_CAMERA :: Color.{ 0.604, 0.722, 1.0, 1 };
TINT_MESH :: Color.{ 0.561, 0.827, 1.0, 1 };
TINT_PHYSICS :: Color.{ 0.494, 0.878, 0.541, 1 };
TINT_AUDIO :: Color.{ 0.949, 0.612, 0.816, 1 };
TINT_PARTICLES :: Color.{ 1.0, 0.624, 0.42, 1 };
TINT_NAV :: Color.{ 0.42, 0.89, 0.824, 1 };
TINT_SCRIPT :: Color.{ 0.788, 0.627, 1.0, 1 };
TINT_PREFAB :: Color.{ 0.357, 0.608, 1.0, 1 };
TINT_FOLDER :: Color.{ 0.914, 0.769, 0.416, 1 };

// The icon for what an entity mostly is, and its tint (alpha 0: the theme's muted text).
entity_icon :: (game: *Game, e: Entity) -> Icon, Color {
    world := *game.world;

    if has(world, e, Camera) return .CAMERA, TINT_CAMERA;

    light := get(world, e, Light);
    if light {
        if #complete light.kind == {
            case .DIRECTIONAL; return .SUN, TINT_LIGHT;
            case .SPOT; return .SPOT_LIGHT, TINT_LIGHT;
            case .POINT; return .LIGHT, TINT_LIGHT;
        }
    }

    if has(world, e, Particle_Emitter) return .PARTICLES, TINT_PARTICLES;
    if has(world, e, Nav_Agent) return .NAV_AGENT, TINT_NAV;
    if has(world, e, Nav_Obstacle) return .NAV_OBSTACLE, TINT_NAV;
    if has(world, e, Nav_Link) return .OFFMESH_LINK, TINT_NAV;

    renderer := get(world, e, Mesh_Renderer);
    if renderer {
        icon := Icon.MESH;
        name := to_lower_copy(name_of(*game.assets.meshes, renderer.mesh),, temp);

        if contains(name, "sphere") || contains(name, "ball") icon = .SPHERE;
        else if contains(name, "box") || contains(name, "cube") icon = .CUBE;
        else if contains(name, "plane") || contains(name, "floor") icon = .PLANE;
        else if contains(name, "capsule") icon = .CAPSULE;
        else if contains(name, "cylinder") icon = .CYLINDER;
        else if contains(name, "cone") icon = .CONE;
        else if contains(name, "torus") icon = .TORUS;

        if has(world, e, Prefab_Instance) return icon, TINT_PREFAB;

        return icon, TINT_MESH;
    }

    if has(world, e, Prefab_Instance) return .PREFAB, TINT_PREFAB;
    if has(world, e, Sprite) return .SPRITE, TINT_MESH;
    if has(world, e, Text_Label) return .TEXT_UI, TINT_MESH;
    if has(world, e, Character_Controller) return .CHARACTER, TINT_PHYSICS;
    if has(world, e, Rigid_Body) return .RIGID_BODY, TINT_PHYSICS;
    if has(world, e, Collider) return .COLLIDER, TINT_PHYSICS;
    if has(world, e, Audio_Source) return .AUDIO, TINT_AUDIO;
    if has(world, e, Audio_Listener) return .AUDIO_LISTENER, TINT_AUDIO;
    if has(world, e, Animator) return .ANIMATOR, TINT_SCRIPT;
    if has(world, e, Behaviour) return .SCRIPT, TINT_SCRIPT;

    return .EMPTY, .{};
}

// `text` cut to fit `width` points with "…" at the end, in temporary storage (or `text` itself when
// it fits).
elide :: (ui: *UI_State, text: string, style: Text_Style, width: float) -> string {
    if width <= 0 return "";
    if text_width(*ui.text, text, style) <= width return text;

    ELLIPSIS :: "…";
    room := width - text_width(*ui.text, ELLIPSIS, style);

    if room <= 0 return "";

    // Longest prefix that fits, stepping back to a character boundary.
    low := 0;
    high := text.count;

    while low < high {
        middle := (low + high + 1) / 2;
        if text_width(*ui.text, .{ middle, text.data }, style) <= room low = middle;
        else high = middle - 1;
    }

    while low > 0 && (text[low] & 0xC0) == 0x80 low -= 1;

    return tprint("%1%2", string.{ low, text.data }, ELLIPSIS);
}

// A colour with its alpha scaled by `alpha`.
faded :: (color: Color, alpha: float) -> Color {
    return .{ color.r, color.g, color.b, color.a * alpha };
}
