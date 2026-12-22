#import "Basic";
#import "calc";

main :: () {
    lines := string.["1 + 2", "depth * 2"];
    failed: string;

    for lines {
        _, error := calculate(it, .[], .[],, allocator = temp);
        if error failed = error;

        reset_temporary_storage();
    }

    if failed print("%\n", failed);
}
