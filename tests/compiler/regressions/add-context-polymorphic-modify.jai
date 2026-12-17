// An `#add_context` pointer to a polymorphic struct whose `#modify` runs compile-time code. A
// pointer member does not need the pointee's layout, so the `#modify` check waits until `Context`
// is complete instead of asking for a `Context` that is still being laid out.
#import "Basic";

Action :: enum {
    JUMP;
    RUN;
    DUCK;
}

Buffer :: struct($ACTION: Type)
#modify {
    info := cast(*Type_Info_Enum) ACTION;
    if info.type != .ENUM then return false, "Action Type must be an enum";
    return true;
} {
    COUNT :: #run -> int {
        info := cast(*Type_Info_Enum) ACTION;
        return info.values.count;
    }
    pressed: [COUNT] bool;
}

#add_context buffer: *Buffer(Action);

main :: () {
    context.buffer = New(Buffer(Action));
    context.buffer.pressed[2] = true;
    assert(Buffer(Action).COUNT == 3);
    assert(context.buffer.pressed[2]);
    assert(!context.buffer.pressed[0]);
}
// Cites: [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 0:59:26], [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 1:50:04]
