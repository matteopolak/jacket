// The components the engine itself understands. A game adds its own structs next to these; any
// struct can be a component.
//
// `Transform` (from Engine_Math) is an entity's place relative to its parent, or to the world when
// it has no `Parent`. The hierarchy system writes `World_Matrix` from them every frame.

// A display name for the editor's hierarchy and for finding entities from code.
Name :: struct {
    text: string; // interned: never freed, so components stay plain data
}

// The entity this one is attached to. Its `Transform` is then relative to the parent's.
Parent :: struct {
    entity: Entity;
}

// The entity's transform in world space, recomputed every frame from the hierarchy.
World_Matrix :: struct @Transient @Hidden {
    matrix: Mat4 = Mat4.IDENTITY;
    transform: Transform;
}

// How a camera projects.
Projection :: enum u8 {
    PERSPECTIVE;
    ORTHOGRAPHIC;
}

// A point of view. The renderer draws through the active camera with the highest `priority`.
//
// ```jai
// camera := Camera.{ fov = 60 };
// assert(camera.near > 0);
// ```
Camera :: struct {
    projection: Projection;
    fov: float = 60; @Range(10,150) // vertical, degrees
    near: float = 0.1; @Range(0.001,10)
    ortho_size: float = 10; @Range(0.1,1000) // half the visible height, orthographic only
    priority: s32;
    clear_color: Color = .{ 0.06, 0.07, 0.09, 1 };
    exposure: float = 1; @Range(0.01,16)
}

// What kind of light.
Light_Kind :: enum u8 {
    DIRECTIONAL;
    POINT;
    SPOT;
}

// A light. Directional lights shine along the entity's forward axis (-z); point and spot lights
// sit at its position, spot lights also face forward.
Light :: struct {
    kind: Light_Kind;
    color: Color = .{ 1, 0.96, 0.9, 1 };
    intensity: float = 3; @Range(0,100)
    range: float = 10; @Range(0.1,500)
    inner_angle: float = 20; @Range(0,90) // spot: full intensity inside, degrees
    outer_angle: float = 30; @Range(0,90)
    cast_shadows: bool = true;
}

// Draws a mesh with a material.
Mesh_Renderer :: struct {
    mesh: Mesh_Handle; @Assign
    material: Material_Handle;
    cast_shadows: bool = true;
    visible: bool = true;
}

// A textured quad in the 2D layer, drawn after the 3D scene in screen or world space.
Sprite :: struct {
    texture: Texture_Handle;
    region: Vec4 = .{ 0, 0, 1, 1 }; // uv rectangle: x, y, w, h
    color: Color = .{ 1, 1, 1, 1 };
    size: Vec2 = .{ 1, 1 };
    pivot: Vec2 = .{ 0.5, 0.5 };
    layer: s32; // drawn in order of layer, then entity
    flip_x: bool;
    flip_y: bool;
    screen_space: bool;
}

// Text drawn with a real font, sharp at any size: on the screen, at a point in the world, or as a surface
// in the world. The entity's position is the text's anchor; `align` and `vertical` say which side of the
// block it is.
//
// - text: the words, interned. With `rich`, `[b]`, `[i]` and `[color=#rrggbb]` (each closed by `[/b]`,
//   `[/i]` or `[/color]`) style parts of it, and `[[` is a literal `[`.
// - font: a font family, looked for among the project's font files first, then the installed ones. ""
//   is the default font.
// - weight, italic: which face of the family; the nearest one it has is used.
// - size: the font size: pixels, or world units for `in_world` text.
// - box: the area the text lays out in. A width wraps lines, a height limits them; 0 is unbounded.
// - overflow: what happens to text that does not fit the box.
// - line_height: the distance between baselines, as a multiple of the size.
// - letter_spacing: extra space after each character, as a fraction of the size.
// - outline_width, shadow_offset: as fractions of the size.
// - screen_space: `position` is pixels from the top left of the view. Off, the text is drawn at the
//   position's place on the screen at its pixel size, unless `in_world`.
// - in_world: the text is a surface in the scene, hidden by what is in front of it.
// - billboard: `in_world` text turns to face the camera; off, it lies in the entity's XY plane.
Text :: struct {
    text: string; // interned
    font: string; @Font // interned
    weight: s32 = 400; @Range(100,900)
    italic: bool;
    size: float = 16; @Range(1,256)
    color: Color = .{ 1, 1, 1, 1 };
    opacity: float = 1; @Range(0,1)
    align: Text_Align = .START;
    vertical: Text_Vertical;
    box: Vec2;
    overflow: Text_Overflow;
    line_height: float = 1.25; @Range(0.5,4)
    letter_spacing: float; @Range(-0.5,1)
    outline_width: float; @Range(0,0.3)
    outline_color: Color = .{ 0, 0, 0, 1 };
    shadow_offset: Vec2;
    shadow_color: Color = .{ 0, 0, 0, 0.6 };
    rich: bool;
    screen_space: bool = true;
    in_world: bool;
    billboard: bool = true;
}

// Where lines sit across the text's block, and which side of the block the anchor is on. `START` and
// `END` follow the text's direction: a right-to-left paragraph (Arabic, Hebrew) starts on the right.
Text_Align :: enum u8 {
    LEFT;
    CENTER;
    RIGHT;
    START;
    END;
}

// Where the lines sit in the block's height, and which edge of the block the anchor is on.
Text_Vertical :: enum u8 {
    TOP;
    MIDDLE;
    BOTTOM;
}

// What happens to text that does not fit its box.
Text_Overflow :: enum u8 {
    VISIBLE; // drawn anyway
    CLIP; // cut at the box's edges
    ELLIPSIS; // the last line that fits ends with "…"
    SHRINK; // the size goes down until it fits
}

// A rigid body simulated by the physics world. The body follows the entity's `Transform` when
// kinematic and drives it when dynamic.
Rigid_Body :: struct {
    kind: Body_Kind = .DYNAMIC;
    mass: float = 1; @Range(0.01,1000)
    friction: float = 0.6; @Range(0,2)
    restitution: float = 0.1; @Range(0,1)
    linear_damping: float = 0.02; @Range(0,5)
    angular_damping: float = 0.05; @Range(0,5)
    gravity_scale: float = 1; @Range(-5,5)
    layer: u32 = 1;
    mask: u32 = 0xFFFF_FFFF;
    continuous: bool;
    sensor: bool;
    lock_rotation: bool;
    handle: u64; @Hidden // the physics world's body id, set by the engine
}

// The kind of a rigid body (mirrors the physics module's).
Body_Kind :: enum u8 {
    DYNAMIC;
    KINEMATIC;
    STATIC;
}

// The shape a rigid body collides with, in the entity's space.
Collider :: struct {
    shape: Collider_Shape = .BOX;
    size: Vec3 = .{ 1, 1, 1 }; @Range(0.01,100) // box: full size
    radius: float = 0.5; @Range(0.01,100) // sphere, capsule
    height: float = 1; @Range(0.01,100) // capsule: between the sphere centers
    mesh: Mesh_Handle; // convex hull or triangle mesh
    offset: Vec3;
}

// What a collider is.
Collider_Shape :: enum u8 {
    BOX;
    SPHERE;
    CAPSULE;
    CONVEX_HULL;
    TRIANGLE_MESH;
}

// Plays an audio clip, optionally in 3D from the entity's position.
Audio_Source :: struct {
    clip: Audio_Handle;
    volume: float = 1; @Range(0,4)
    pitch: float = 1; @Range(0.1,4)
    looping: bool;
    spatial: bool = true;
    play_on_start: bool = true;
    min_distance: float = 1; @Range(0.1,100)
    max_distance: float = 50; @Range(1,1000)
    voice: s32 = -1; @Hidden // the mixer's voice while playing
}

// Where the listener of 3D audio stands (usually on the camera).
Audio_Listener :: struct {
    gain: float = 1; @Range(0,4)
}

// Per-entity code without writing a system: `update` runs every frame for each entity that has
// one, with `data` for the procedure's own state.
//
// ```jai
// Bob :: struct {
//     phase: float;
// }
// behaviour := Behaviour.{ update = (game: *Game, e: Entity, dt: float) {} };
// assert(behaviour.update != null);
// ```
Behaviour :: struct @Transient {
    update: (game: *Game, entity: Entity, dt: float);
    data: *void;
}

// Spins an entity about an axis; a tiny built-in behaviour for samples and tests.
Spin :: struct {
    axis: Vec3 = .{ 0, 1, 0 };
    speed: float = 1; @Range(-20,20) // radians per second
}

// Marks entities that are not part of the saved scene (editor gizmos, spawned effects).
Editor_Only :: struct @Transient @Hidden {}

// Interned strings: components hold `string` views of these, which live for the whole program.
intern :: (text: string) -> string {
    for interned if it == text return it;

    copy := copy_string(text,, context.default_allocator);

    if !interned.allocator.proc interned.allocator = context.default_allocator;

    array_add(*interned, copy);

    return copy;
}

// The value of a `@Range(low, high)` note on a struct member, for editor sliders.
//
// ```jai
// member := find_member(type_info(Camera), "fov");
// low, high, ok := member_range(member);
// assert(ok && low == 10 && high == 150);
// ```
member_range :: (member: *Type_Info_Struct_Member) -> low: float, high: float, found: bool {
    range := Reflect.read_note(member.notes, Range_Note,, temp);

    if !range.found || range.problems.count return 0, 0, false;

    return range.value.low, range.value.high, true;
}

// The member of a struct type with this name, or null.
find_member :: (info: *Type_Info_Struct, name: string) -> *Type_Info_Struct_Member {
    for *info.members if it.name == name return it;
    return null;
}

// Whether a struct member carries `@name`, with or without arguments. Case and `_` are not
// looked at.
member_has_note :: (member: *Type_Info_Struct_Member, name: string) -> bool {
    return has_note(member.notes, name);
}

#scope_module

// Whether one of `notes` is named `name`.
has_note :: (notes: [] string, name: string) -> bool {
    for notes {
        note, problem := Reflect.parse_note(it,, temp);

        if !problem && Reflect.same_name(note.name, name) return true;
    }

    return false;
}

interned: [..] string;

#scope_file

Range_Note :: struct {
    low: float; @Positional @Required
    high: float; @Positional @Required
} @Note("Range")

#import "String";
