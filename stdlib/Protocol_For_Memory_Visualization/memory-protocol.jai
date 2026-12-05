// The version of this protocol, sent to the viewer in [Memory_Debugger_Version_Info.version].
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:78]
VIS_PROTOCOL_VERSION :: 2;
// The name of the channel the debugger and the viewer connect through.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:329]
MEMORY_VISUALIZATION_CHANNEL_NAME :: "Jai Memory Visualization";

// Identifies the kind of record a message starts with.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:45]
Vis_Protocol_Tag :: enum u32 {
    ERROR :: 0;
    RESET_AND_TELL_VERSION :: 1;
    ADD_STACK_TRACE :: 2;
    ADD_PROCEDURE_INFO :: 3;
    ADD_STRING :: 4;
    UPDATE_USAGE :: 5;
}

// The first message of a session: tells the viewer to reset its state and which protocol and default
// allocator the program uses.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:75]
Memory_Debugger_Version_Info :: struct {
    tag: Vis_Protocol_Tag;
    _unused: u32;
    version: u64;
    default_allocator_proc: Allocator_Proc;
}

#scope_module
// Identifies a string previously defined with [String_Info]; indices are assigned by the sender.
String_Index :: #type,isa s32;
#scope_export

// Defines the string `index`. The `count` bytes of text follow the record in the same message.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:118]
String_Info :: struct {
    tag: Vis_Protocol_Tag;
    index: String_Index;
    count: s32;
}

// Describes a procedure that appears in stack traces: its name and file (as [String_Index] values), source
// position and address in the sending program.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:824]
Packed_Stack_Trace_Procedure_Info :: struct {
    tag: Vis_Protocol_Tag;
    name: String_Index;
    filename: String_Index;
    line_number: s32;
    character_number: s32;
    remote_address: *void;
}

// Starts the definition of one stack trace: `num_nodes` stack trace nodes follow the record in the same
// message.
//
// `hash` is the hash of the first node, or 0 for an empty trace, and `address` is the trace's identity in
// the sending program, which later records use to refer to it.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:91]
Single_Stack_Trace_Info :: struct {
    tag: Vis_Protocol_Tag;
    num_nodes: s32;
    hash: u64;
    address: *void;
}

// A stack trace paired with its nodes: the [Single_Stack_Trace_Info] header and the nodes it describes.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:1072]
Packed_Packed_Stack_Trace :: struct {
    info: Single_Stack_Trace_Info;
    nodes: [] Stack_Trace_Node;
}

// Starts a usage update: the counts of [Packed_Summary], [Allocs_This_Frame] and [Frees_This_Frame] records
// that follow, in that order.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:137]
Summary_Info :: struct {
    tag: Vis_Protocol_Tag;
    num_live: s32;
    num_allocs_this_frame: s32;
    num_frees_this_frame: s32;
}

// The fields shared by the usage records: how many allocations and bytes, the trace of the allocation site
// (`address` of a [Single_Stack_Trace_Info]) and the allocator procedure that made them.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:4]
Summary_Common :: struct {
    count: s64;
    bytes: s64;
    alloc_site_trace: *void;
    allocator_proc: Allocator_Proc;
}

// Live allocations from one allocation site, with the amount allocated since the viewer's last update.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:7]
Packed_Summary :: struct {
    using #as common: Summary_Common;
    allocations_since_last_visualizer_update: s64;
    bytes_allocated_since_last_visualizer_update: s64;
    grouped_from_this_many_stack_traces: s32;
    root_nodes_in_common: s32;
    leaf_nodes_in_common: s32;
}

// An allocation made since the previous usage update.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:8]
Allocs_This_Frame :: struct {
    using #as common: Summary_Common;
}

// An allocation released since the previous usage update, with the trace of the place that freed it.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:162]
Frees_This_Frame :: struct {
    using #as common: Summary_Common;
    free_site_trace: *void;
}

// The pair of allocation-site and free-site traces that identifies where an allocation was made and
// released.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:583]
Alloc_And_Free_Traces :: struct {
    alloc_site_trace: *void;
    free_site_trace: *void;
}

// Returns whether `a` and `b` have the same allocation-site and free-site trace pointers.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:1074]
compare_alloc_and_free_traces :: (a: Alloc_And_Free_Traces, b: Alloc_And_Free_Traces) -> bool {
    return a.alloc_site_trace == b.alloc_site_trace && a.free_site_trace == b.free_site_trace;
}
