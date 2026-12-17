#placeholder CONFIGURED;

MEMORY_DEBUGGER :: !CONFIGURED;

#import "Basic"()(MEMORY_DEBUGGER = MEMORY_DEBUGGER);

items: [..] s64;

fill :: () -> s64 {
    array_add(*items, 1);
    return items.count;
}

// Compile-time code that does not read the placeholder runs after the metaprogram answered.
#run print("run\n");

main :: () {
    count := #run fill();

    print("%\n", count);
}
// Cites: [@jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time, 0:16:20], [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:42:15]
