#import "Basic";
#import "Extensions/Testing";
#import "calc";

VARIABLES :: Variable.[.{ "width", 12 }, .{ "height", 5 }];

one_line :: (b: *Bench) {
    line := "max(width, height) * 2 - width ^ 2";

    set_bytes(b, line.count);

    for b {
        value := calculate(black_box(line), VARIABLES, .[],, allocator = temp);
        black_box(value);
        reset_temporary_storage();
    }
} @Bench

long_sum :: (b: *Bench) {
    builder: String_Builder;

    append(*builder, "height");
    for 1..999 append(*builder, " + width");

    line := builder_to_string(*builder);

    defer free(line);
    set_items(b, 1000);

    for b {
        value := calculate(black_box(line), VARIABLES, .[],, allocator = temp);
        black_box(value);
        reset_temporary_storage();
    }
} @Bench @Samples(30)
