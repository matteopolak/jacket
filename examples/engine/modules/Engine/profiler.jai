// The profiler: timed zones on the CPU and GPU, and counters of work per frame.
//
// A zone is opened with `profile_zone("name")` (closed at the end of the scope) and recorded into
// the current frame. Counters are named integers a system adds to during a frame (`count(.DRAWS,
// 1)`); at `end_frame` the frame's values go into a ring of history the editor graphs. Counters are
// the honest measure of the engine's speed: draws issued, entities updated, allocations, triangles,
// physics pairs tested. Timings vary from run to run; counts do not, so tests assert on counts.

// What a counter counts. Values are summed over a frame.
Counter :: enum u8 {
    ENTITIES_UPDATED;
    DRAWS;
    INSTANCES;
    TRIANGLES;
    PIPELINE_SWITCHES;
    BUFFER_UPLOAD_BYTES;
    LIGHTS_VISIBLE;
    CULLED_CPU;
    CULLED_GPU;
    SHADOW_DRAWS;
    ALLOCATIONS;
    ALLOCATED_BYTES;
    FRAME_ARENA_BYTES;
    PHYSICS_BODIES_AWAKE;
    PHYSICS_PAIRS_TESTED;
    PHYSICS_CONTACTS;
    ANIMATION_BONES;
    JOB_BATCHES;
    NET_BYTES_SENT;
    NET_BYTES_RECEIVED;
    NET_ENTITIES_REPLICATED;
    INSTRUCTIONS;
    PARTICLES_ALIVE;
    PARTICLES_SPAWNED;
    PARTICLES_SIMULATED;
    PARTICLES_DRAWN;
    PARTICLE_DRAWS;
}

// How many frames of history the profiler keeps.
PROFILER_HISTORY :: 240;

// The most zones one frame records; more are counted as dropped.
MAX_ZONES_PER_FRAME :: 512;

// A timed span of one frame.
Zone :: struct {
    name: string;
    depth: s32;
    gpu: bool;
    start: float64; // seconds since the frame began
    duration: float64;
}

// One finished frame.
Frame_Record :: struct {
    index: s64;
    duration: float64; // seconds, CPU
    gpu_duration: float64;
    counters: [#run enum_highest_value(Counter) + 1] s64;
    zones: [..] Zone; // reused across the ring
}

// The profiler's state. One per game.
Profiler :: struct {
    enabled := true;
    frame_index: s64;
    frame_start: float64;
    current: Frame_Record;
    history: [PROFILER_HISTORY] Frame_Record;
    stack: [32] s32; // open zones, innermost last
    depth: s32;
    dropped_zones: s64;
    paused: bool; // keep the history still (the editor's freeze button)

    // The INSTRUCTIONS counter: user-space instructions the thread running the frames retires
    // (work on job threads is not in it). Opened at the first frame; where the machine has no
    // counter the count stays 0 and `instructions_error` says why.
    instructions: Instructions.Instruction_Counter;
    instructions_opened: bool;
    instructions_error: string;
    instructions_last: s64;
}

// The profiler the current thread's code reports to. Set by the game; tests may set their own.
active_profiler: *Profiler;

// Starts recording a frame.
begin_frame :: (p: *Profiler) {
    p.frame_start = seconds_since_init();
    p.current.index = p.frame_index;
    p.current.duration = 0;
    p.current.gpu_duration = 0;
    p.current.zones.count = 0;
    p.depth = 0;
    for *p.current.counters it.* = 0;

    if !p.instructions_opened {
        p.instructions_opened = true;
        if !Instructions.open_instruction_counter(*p.instructions) p.instructions_error = p.instructions.error;
    }

    Instructions.resume_counting(*p.instructions);
}

// Finishes the frame and files it into the history (unless paused).
end_frame :: (p: *Profiler) {
    Instructions.pause_counting(*p.instructions);
    total := Instructions.instructions_counted(*p.instructions);

    p.current.counters[Counter.INSTRUCTIONS] = total - p.instructions_last;
    p.instructions_last = total;

    p.current.duration = seconds_since_init() - p.frame_start;

    if !p.paused {
        slot := *p.history[p.frame_index % PROFILER_HISTORY];
        zones := slot.zones;
        zones.count = 0;
        for p.current.zones array_add(*zones, it);

        slot.* = p.current;
        slot.zones = zones;
    }

    p.frame_index += 1;
}

// Adds to a counter of the current frame.
//
// ```jai
// p: Profiler;
// active_profiler = *p;
// begin_frame(*p);
// count(.DRAWS, 3);
// count(.DRAWS);
// assert(p.current.counters[Counter.DRAWS] == 4);
// end_frame(*p);
// ```
count :: inline (counter: Counter, amount: s64 = 1) {
    p := active_profiler;
    if p p.current.counters[counter] += amount;
}

// Sets a counter of the current frame (for gauges such as bodies awake).
set_counter :: inline (counter: Counter, value: s64) {
    p := active_profiler;
    if p p.current.counters[counter] = value;
}

// Opens a zone named `name` that closes when the enclosing scope ends.
//
// ```jai
// p: Profiler;
// active_profiler = *p;
// begin_frame(*p);
// {
//     profile_zone("physics");
//     {
//         profile_zone("solve");
//     }
// }
// assert(p.current.zones.count == 2 && p.current.zones[1].depth == 1);
// end_frame(*p);
// ```
profile_zone :: (name: string) #expand {
    zone_index := begin_zone(name);
    `defer end_zone(zone_index);
}

// Opens a zone; `end_zone` closes it. Prefer `profile_zone`.
begin_zone :: (name: string) -> s32 {
    p := active_profiler;
    if !p || !p.enabled return -1;

    if p.current.zones.count >= MAX_ZONES_PER_FRAME {
        p.dropped_zones += 1;
        return -1;
    }

    zone: Zone;
    zone.name = name;
    zone.depth = p.depth;
    zone.start = seconds_since_init() - p.frame_start;
    array_add(*p.current.zones, zone);

    if p.depth < p.stack.count p.stack[p.depth] = cast(s32) (p.current.zones.count - 1);

    p.depth += 1;

    return cast(s32) (p.current.zones.count - 1);
}

// Closes a zone opened by `begin_zone`.
end_zone :: (index: s32) {
    p := active_profiler;
    if !p || index < 0 return;

    zone := *p.current.zones[index];
    zone.duration = seconds_since_init() - p.frame_start - zone.start;
    p.depth -= 1;
}

// Records a GPU zone measured by the renderer's timestamp queries (it arrives a few frames late,
// so it is filed into the frame it belongs to if that frame is still in the history).
add_gpu_zone :: (p: *Profiler, frame: s64, name: string, start: float64, duration: float64) {
    if frame < p.frame_index - PROFILER_HISTORY || frame >= p.frame_index return;

    slot := *p.history[frame % PROFILER_HISTORY];
    if slot.index != frame return;

    array_add(*slot.zones, .{ name = name, gpu = true, start = start, duration = duration });
    if start + duration > slot.gpu_duration slot.gpu_duration = start + duration;
}

// The last `count` frames, oldest first, for graphs. Fewer at startup.
recent_frames :: (p: *Profiler, wanted: s64 = PROFILER_HISTORY) -> [..] *Frame_Record {
    result: [..] *Frame_Record;
    result.allocator = temp;

    n := min(wanted, p.frame_index, PROFILER_HISTORY);
    for i: p.frame_index - n..p.frame_index - 1 array_add(*result, *p.history[i % PROFILER_HISTORY]);

    return result;
}

// The most recent finished frame, or null.
last_frame :: (p: *Profiler) -> *Frame_Record {
    if p.frame_index == 0 return null;
    return *p.history[(p.frame_index - 1) % PROFILER_HISTORY];
}

// Mean, minimum and maximum of a counter over the last `frames` frames.
counter_stats :: (p: *Profiler, counter: Counter, frames: s64 = 60) -> mean: float64, low: s64, high: s64 {
    list := recent_frames(p, frames);
    if !list.count return 0, 0, 0;

    total: s64;
    low: s64 = 0x7FFF_FFFF_FFFF_FFFF;
    high := -low - 1;

    for list {
        v := it.counters[counter];
        total += v;
        low = min(low, v);
        high = max(high, v);
    }

    return cast(float64) total / list.count, low, high;
}

// A readable name for a counter ("draws", "physics pairs tested").
counter_label :: (counter: Counter) -> string {
    name := enum_name_of(counter);
    lowered := copy_string(name,, temp);

    for *lowered {
        c := it.*;
        if c == #char "_" it.* = #char " ";
        else if c >= #char "A" && c <= #char "Z" it.* = c + 32;
    }

    return lowered;
}

// Releases the zone lists.
free :: (p: *Profiler) {
    Instructions.close(*p.instructions);
    array_free(p.current.zones);
    for *p.history array_free(it.zones);
    p.* = .{};
}

#scope_file

enum_name_of :: (value: $T) -> string {
    info := type_info(T);
    for info.values if it == cast(s64) value return info.names[it_index];
    return "";
}
