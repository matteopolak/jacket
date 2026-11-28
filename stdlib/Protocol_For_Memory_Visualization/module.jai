// Wire records that Basic's memory debugger sends to a separate memory viewer.
//
// Each message starts with a [Vis_Protocol_Tag]. The debugger opens with [Memory_Debugger_Version_Info],
// defines strings ([String_Info]), procedures ([Packed_Stack_Trace_Procedure_Info]) and stack traces
// ([Single_Stack_Trace_Info]) once, then sends [Summary_Info] followed by its live, allocated and freed
// records. Records are sent as raw bytes, so their layout (and the width of address fields, which follows
// the target's pointer size) is part of the protocol; [VIS_PROTOCOL_VERSION] changes when it does.

VIS_PROTOCOL_VERSION :: Impl.VIS_PROTOCOL_VERSION;
MEMORY_VISUALIZATION_CHANNEL_NAME :: Impl.MEMORY_VISUALIZATION_CHANNEL_NAME;
Vis_Protocol_Tag :: Impl.Vis_Protocol_Tag;
Memory_Debugger_Version_Info :: Impl.Memory_Debugger_Version_Info;
String_Index :: Impl.String_Index;
String_Info :: Impl.String_Info;
Packed_Stack_Trace_Procedure_Info :: Impl.Packed_Stack_Trace_Procedure_Info;
Single_Stack_Trace_Info :: Impl.Single_Stack_Trace_Info;
Packed_Packed_Stack_Trace :: Impl.Packed_Packed_Stack_Trace;
Summary_Info :: Impl.Summary_Info;
Summary_Common :: Impl.Summary_Common;
Packed_Summary :: Impl.Packed_Summary;
Allocs_This_Frame :: Impl.Allocs_This_Frame;
Frees_This_Frame :: Impl.Frees_This_Frame;
Alloc_And_Free_Traces :: Impl.Alloc_And_Free_Traces;
compare_alloc_and_free_traces :: Impl.compare_alloc_and_free_traces;

#scope_file
Impl :: #import "internal/debug/memory-protocol";
