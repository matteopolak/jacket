// Animation graphs: what a designer authors.
//
// A graph has parameters (floats, bools, triggers), motions (a clip, or a blend tree over other
// motions), and layers. Each layer is a state machine: states play a motion, transitions between
// them fire on parameter conditions and/or when the state has played far enough, and crossfade
// from one state to the next. The base layer (0) sets the pose; later layers override it or add to
// it, with a weight and an optional joint mask.
//
// ```jai
// graph: Animation_Graph;
// defer release_asset(*graph);
// speed := add_param(*graph, "speed", .FLOAT);
// idle := add_state(*graph, "idle", add_clip_motion(*graph, .{}));
// run := add_state(*graph, "run", add_clip_motion(*graph, .{}));
// t := add_transition(*graph, idle, run, duration = 0.2);
// add_condition(*graph, t, "speed", .GREATER, 0.1);
// assert(speed == 0 && graph.states.count == 2 && graph.transitions[t].condition_count == 1);
// ```
//
// The runtime state of a playing graph lives in the `Animator_Instance` (animator.jai); a graph
// is shared, read-only data.

Graph_Handle :: Handle(Animation_Graph);

// The most children a blend tree has.
MAX_BLEND_CHILDREN :: 12;

// The most conditions one transition has (all must hold).
MAX_CONDITIONS :: 4;

// The most pose buffers a graph evaluation uses at once (nested blend trees, crossfades, layers).
SCRATCH_SLOTS :: 16;

// What a parameter holds.
Param_Kind :: enum u8 {
    FLOAT;
    BOOL;
    TRIGGER; // true until a transition consumes it
}

// A named value the game sets and transitions and blend trees read.
Graph_Param :: struct {
    name: string;
    kind: Param_Kind;
    default: float;
}

// What a motion plays.
Motion_Kind :: enum u8 {
    CLIP;
    BLEND_1D; // children placed along one parameter
    BLEND_2D; // children placed in the plane of two parameters, freeform
}

// One child of a blend tree: another motion, and where it sits (`threshold` in 1D, `position` in 2D).
Motion_Child :: struct {
    motion: s32;
    threshold: float;
    position: Vec2;
}

// A clip or a blend tree of other motions.
Motion :: struct {
    kind: Motion_Kind;
    clip: Clip_Handle;
    param_x: s32 = -1;
    param_y: s32 = -1;
    child_count: s32;
    children: [MAX_BLEND_CHILDREN] Motion_Child;
}

// A state of a layer's machine.
Graph_State :: struct {
    name: string;
    layer: s32;
    motion: s32;
    speed: float = 1;
    looping := true;
}

// How a condition compares its parameter.
Cond_Op :: enum u8 {
    GREATER;
    LESS;
    IS_TRUE;
    IS_FALSE;
    TRIGGER; // the trigger is set; firing the transition resets it
}

// One test of a parameter.
Condition :: struct {
    param: s32;
    op: Cond_Op;
    value: float;
}

// A way out of a state. It fires when every condition holds and, if `exit_time` is not negative,
// the state has played `exit_time` of its length (1 = once through). With neither conditions nor an
// exit time it never fires. `from` -1 means any state of the layer.
Transition :: struct {
    layer: s32;
    from: s32;
    to: s32;
    duration: float; // crossfade seconds; 0 switches at once
    exit_time: float = -1;
    condition_count: s32;
    conditions: [MAX_CONDITIONS] Condition;
}

// How a layer combines with the layers below it.
Layer_Mode :: enum u8 {
    OVERRIDE; // blend towards this layer's pose
    ADDITIVE; // add this layer's difference from its reference pose
}

// One state machine and how its pose joins the others.
Graph_Layer :: struct {
    name: string;
    mode: Layer_Mode;
    weight: float = 1;
    mask: s32 = -1; // index into `masks`, or none
    entry_state: s32 = -1;
    reference: Clip_Handle; // additive: the pose differences are taken from (time 0); none: the bind pose
}

// The authored data of an animator.
Animation_Graph :: struct {
    params: [..] Graph_Param;
    motions: [..] Motion;
    states: [..] Graph_State;
    transitions: [..] Transition;
    layers: [..] Graph_Layer;
    masks: [..] Joint_Mask;
}

// Frees what a graph owns.
release_asset :: (graph: *Animation_Graph) {
    array_free(graph.params);
    array_free(graph.motions);
    array_free(graph.states);
    array_free(graph.transitions);
    array_free(graph.layers);
    for *graph.masks release_mask(it);

    array_free(graph.masks);
    graph.* = .{};
}

// Adds a parameter and returns its index.
add_param :: (graph: *Animation_Graph, name: string, kind: Param_Kind, default: float = 0) -> s32 {
    array_add(*graph.params, .{ intern(name), kind, default });
    return cast(s32) (graph.params.count - 1);
}

// The index of the parameter called `name`, or -1.
find_param :: (graph: *Animation_Graph, name: string) -> s32 {
    for graph.params if it.name == name return cast(s32) it_index;
    return -1;
}

// Adds a motion that plays one clip. Returns the motion's index.
add_clip_motion :: (graph: *Animation_Graph, clip: Clip_Handle) -> s32 {
    array_add(*graph.motions, .{ kind = .CLIP, clip = clip });
    return cast(s32) (graph.motions.count - 1);
}

// Adds an empty 1D blend tree over parameter `param`; fill it with `add_blend_child`.
add_blend_1d :: (graph: *Animation_Graph, param: string) -> s32 {
    index := find_param(graph, param);
    assert(index >= 0, "no such parameter: %", param);
    array_add(*graph.motions, .{ kind = .BLEND_1D, param_x = index });
    return cast(s32) (graph.motions.count - 1);
}

// Adds an empty 2D blend tree over two parameters; fill it with `add_blend_child`.
add_blend_2d :: (graph: *Animation_Graph, param_x: string, param_y: string) -> s32 {
    x := find_param(graph, param_x);
    y := find_param(graph, param_y);

    assert(x >= 0 && y >= 0, "no such parameter: % or %", param_x, param_y);
    array_add(*graph.motions, .{ kind = .BLEND_2D, param_x = x, param_y = y });

    return cast(s32) (graph.motions.count - 1);
}

// Puts `child` into a blend tree. 1D trees keep their children sorted by `threshold`.
//
// ```jai
// graph: Animation_Graph;
// defer release_asset(*graph);
// add_param(*graph, "speed", .FLOAT);
// tree := add_blend_1d(*graph, "speed");
// add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), 2);
// add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), 0);
// assert(graph.motions[tree].children[0].threshold == 0);
// ```
add_blend_child :: (graph: *Animation_Graph, tree: s32, child: s32, threshold: float = 0, position := Vec2.{}) {
    motion := *graph.motions[tree];

    assert(motion.child_count < MAX_BLEND_CHILDREN, "a blend tree has at most % children", MAX_BLEND_CHILDREN);

    at := motion.child_count;

    if motion.kind == .BLEND_1D {
        while at > 0 && motion.children[at - 1].threshold > threshold {
            motion.children[at] = motion.children[at - 1];
            at -= 1;
        }
    }

    motion.children[at] = .{ child, threshold, position };
    motion.child_count += 1;
}

// Makes sure `layer` exists (layers below it get default settings).
ensure_layer :: (graph: *Animation_Graph, layer: s32) {
    while graph.layers.count <= layer array_add(*graph.layers, .{});
}

// Adds a state to a layer's machine; the first state of a layer is its entry state.
add_state :: (graph: *Animation_Graph, name: string, motion: s32, layer: s32 = 0, speed: float = 1, looping := true) -> s32 {
    ensure_layer(graph, layer);
    array_add(*graph.states, .{ intern(name), layer, motion, speed, looping });
    index := cast(s32) (graph.states.count - 1);

    if graph.layers[layer].entry_state < 0 graph.layers[layer].entry_state = index;

    return index;
}

// The index of the state called `name` in `layer`, or -1.
find_state :: (graph: *Animation_Graph, name: string, layer: s32 = 0) -> s32 {
    for graph.states if it.layer == layer && it.name == name return cast(s32) it_index;
    return -1;
}

// Adds a transition between two states of one layer (`from` -1: from any state). Returns its index.
add_transition :: (graph: *Animation_Graph, from: s32, to: s32, duration: float = 0.2, exit_time: float = -1) -> s32 {
    layer := graph.states[to].layer;
    array_add(*graph.transitions, .{ layer = layer, from = from, to = to, duration = duration, exit_time = exit_time });
    return cast(s32) (graph.transitions.count - 1);
}

// Adds a condition to a transition; they must all hold. For bools and triggers `value` is unused.
add_condition :: (graph: *Animation_Graph, transition: s32, param: string, op: Cond_Op, value: float = 0) {
    index := find_param(graph, param);

    assert(index >= 0, "no such parameter: %", param);

    t := *graph.transitions[transition];

    assert(t.condition_count < MAX_CONDITIONS, "a transition has at most % conditions", MAX_CONDITIONS);
    t.conditions[t.condition_count] = .{ index, op, value };
    t.condition_count += 1;
}

// Adds a layer above the existing ones. `mask` (optional) limits it to a joint and what hangs
// below it, e.g. "spine" for an upper-body layer; `skeleton` resolves the name.
add_layer :: (graph: *Animation_Graph, name: string, mode: Layer_Mode, weight: float = 1, skeleton: *Skeleton = null, mask_root: string = "") -> s32 {
    if !graph.layers.count ensure_layer(graph, 0);

    layer := Graph_Layer.{ name = intern(name), mode = mode, weight = weight };

    if skeleton && mask_root.count {
        mask: Joint_Mask;
        if make_joint_mask(*mask, skeleton, mask_root) {
            array_add(*graph.masks, mask);
            layer.mask = cast(s32) (graph.masks.count - 1);
        } else {
            release_mask(*mask);
        }
    }

    array_add(*graph.layers, layer);

    return cast(s32) (graph.layers.count - 1);
}

// A graph that loops one clip: one layer, one state.
//
// ```jai
// graph := make_single_clip_graph(.{});
// defer release_asset(*graph);
// assert(graph.states.count == 1 && graph.layers.count == 1);
// ```
make_single_clip_graph :: (clip: Clip_Handle, looping := true) -> Animation_Graph {
    graph: Animation_Graph;
    add_state(*graph, "play", add_clip_motion(*graph, clip), looping = looping);
    return graph;
}

// The default value of every parameter, written into `values`.
reset_params :: (graph: *Animation_Graph, values: [] float) {
    for graph.params if it_index < values.count values[it_index] = it.default;
}

// Whether a condition holds for the parameter values.
condition_met :: (condition: Condition, values: [] float) -> bool {
    v := values[condition.param];

    if condition.op == {
        case .GREATER; return v > condition.value;
        case .LESS; return v < condition.value;
        case .IS_TRUE; return v != 0;
        case .IS_FALSE; return v == 0;
        case .TRIGGER; return v != 0;
    }

    return false;
}

// The weights of the two children of a 1D blend tree that surround `value`: returns the lower
// child's position in `children`, the upper's, and the upper's weight (the lower gets 1 minus it).
// Values outside the thresholds use the end child alone.
//
// ```jai
// graph: Animation_Graph;
// defer release_asset(*graph);
// add_param(*graph, "speed", .FLOAT);
// tree := add_blend_1d(*graph, "speed");
// add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), 0);
// add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), 4);
// lo, hi, w := blend_weights_1d(*graph.motions[tree], 1);
// assert(lo == 0 && hi == 1 && w == 0.25);
// ```
blend_weights_1d :: (motion: *Motion, value: float) -> low: s32, high: s32, weight: float {
    n := motion.child_count;
    if n <= 1 || value <= motion.children[0].threshold return 0, 0, 0;
    if value >= motion.children[n - 1].threshold return n - 1, n - 1, 0;

    for 1..n - 1 {
        upper := motion.children[it].threshold;
        if value > upper continue;

        lower := motion.children[it - 1].threshold;
        span := upper - lower;

        return cast(s32) (it - 1), cast(s32) it, ifx span > 0 then (value - lower) / span else 1.0;
    }

    return n - 1, n - 1, 0;
}

// Weights for a 2D blend tree at `point`: inverse distance to the children (to the fourth power,
// so the nearest dominate), the four strongest kept and normalized. A point on a child gives that
// child weight 1. Returns how many entries of `indices` and `weights` are filled.
//
// ```jai
// graph: Animation_Graph;
// defer release_asset(*graph);
// add_param(*graph, "x", .FLOAT);
// add_param(*graph, "y", .FLOAT);
// tree := add_blend_2d(*graph, "x", "y");
// add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), position = Vec2.{ 0, 0 });
// add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), position = Vec2.{ 1, 0 });
// indices: [4] s32;
// weights: [4] float;
// n := blend_weights_2d(*graph.motions[tree], Vec2.{ 0.5, 0 }, indices, weights);
// assert(n == 2 && approx_equal(weights[0], 0.5, 0.0001) && approx_equal(weights[1], 0.5, 0.0001));
// ```
blend_weights_2d :: (motion: *Motion, point: Vec2, indices: [] s32, weights: [] float) -> s64 {
    n := motion.child_count;
    all: [MAX_BLEND_CHILDREN] float;

    for 0..n - 1 {
        d := point - motion.children[it].position;
        d2 := d.x * d.x + d.y * d.y;

        if d2 < 0.00000001 {
            indices[0] = cast(s32) it;
            weights[0] = 1;
            return 1;
        }

        all[it] = 1 / (d2 * d2);
    }

    // Select the four largest.
    kept: s64;
    total := 0.0;
    taken: [MAX_BLEND_CHILDREN] bool;

    for slot: 0..min(n, 4) - 1 {
        best := -1;
        for 0..n - 1 if !taken[it] && (best < 0 || all[it] > all[best]) best = it;

        taken[best] = true;
        indices[slot] = cast(s32) best;
        weights[slot] = all[best];
        total += all[best];
        kept += 1;
    }

    for 0..kept - 1 weights[it] /= total;

    return kept;
}
