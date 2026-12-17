// The JSONTestSuite cases the suite and differential tests read: the `json-conformance` folder of the output directory,
// made by tools/conformance/json/fetch.py (nst/JSONTestSuite, MIT; the licence is kept beside `cases.txt`). Each line
// is a name and the case's bytes in hex.

#import "File";
#import "Extensions/System";

Suite_Case :: struct {
    name: string;
    text: string;
}

suite_hex_digit :: (c: u8) -> u8 {
    if c >= #char "a" return c - #char "a" + 10;
    return c - #char "0";
}

// The cases of `relative` below the output directory (`json-conformance/cases.txt`; the test names it so that `jacket test`
// knows to fetch it), in file order. Stops the program with the command that fetches them when the file is missing.
load_suite_cases :: (relative: string) -> [] Suite_Case {
    file, ok := read_entire_file(output_path(relative));

    if !ok {
        print("FAIL: the JSONTestSuite cases are not fetched; run PYTHONPATH=tools python3 tools/portable/build_portable.py data\n");
        exit(1);
    }

    cases: [..] Suite_Case;
    start := 0;

    for byte, position: file {
        if byte != #char "\n" continue;

        line := string.{ position - start, file.data + start };

        start = position + 1;

        space := 0;

        for character, offset: line {
            if character == #char " " {
                space = offset;
                break;
            }
        }

        hex := string.{ line.count - space - 1, line.data + space + 1 };
        text: string;

        if hex != "-" {
            text.count = hex.count / 2;
            text.data = alloc(text.count);

            for 0..text.count - 1 text.data[it] = suite_hex_digit(hex[it * 2]) * 16 + suite_hex_digit(hex[it * 2 + 1]);
        }

        array_add(*cases, .{ string.{ space, line.data }, text });
    }

    return cases;
}
