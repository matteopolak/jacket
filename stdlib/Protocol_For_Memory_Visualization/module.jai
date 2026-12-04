// Wire records that Basic's memory debugger sends to a separate memory viewer.
//
// Each message starts with a [Vis_Protocol_Tag]. The debugger opens with [Memory_Debugger_Version_Info],
// defines strings ([String_Info]), procedures ([Packed_Stack_Trace_Procedure_Info]) and stack traces
// ([Single_Stack_Trace_Info]) once, then sends [Summary_Info] followed by its live, allocated and freed
// records. Records are sent as raw bytes, so their layout (and the width of address fields, which follows
// the target's pointer size) is part of the protocol; [VIS_PROTOCOL_VERSION] changes when it does.

#scope_file
#load "memory-protocol.jai";
