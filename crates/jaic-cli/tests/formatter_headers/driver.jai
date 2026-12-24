// Prints where jaifmt ends each return list (`-> int, bool`) of the files named in the list file
// given as the argument, one path per line. For each file: `file <path>`, then `<arrow> <end>`
// byte offsets, -1 for an end it cannot read. Used by ../native/formatter_headers.rs.

#import "Basic";
#import "File";
#import "String";

#load "../../../../stdlib/Extensions/Jai_Format/module.jai";

main :: () {
    args := get_command_line_arguments();

    defer free(args.data);

    list, listed := read_entire_file(args[1]);

    assert(listed);

    for split(list, "\n") {
        if !it continue;

        source, ok := read_entire_file(it);

        assert(ok);
        print("file %\n", it);

        ends := return_list_ends(source);
        for end: ends print("% %\n", end.arrow, end.end);
    }
}
