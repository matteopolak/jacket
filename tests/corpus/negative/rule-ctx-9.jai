// A #no_context procedure takes no hidden context, so naming `context` in it is an error.
#import "Basic";

lonely :: () -> u32 #no_context {
    return context.thread_index;
}

main :: () {
    lonely();
}
