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
