#import "Basic";
#import "Compiler";

main :: () {
    using Compiler_Message.Kind;

    message: Compiler_Message;
    message.kind = COMPLETE;
    assert(message.kind == Message.Kind.COMPLETE);

    pointer: *Message = *message;

    assert((cast(*Compiler_Message) pointer).kind == COMPLETE);
    print("ok\n");
}
