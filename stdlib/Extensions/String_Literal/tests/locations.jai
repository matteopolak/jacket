// Byte locations inside quoted literals and here-strings.
//
//     jaic stdlib/Extensions/String_Literal/tests/locations.jai -interp

#import "Basic";
#import "Compiler";
String_Literal :: #import "Extensions/String_Literal";

where :: (code: Code, byte: int) -> string {
    literal := cast(*Code_Literal) compiler_get_nodes(code);
    location, ok := String_Literal.location_of_byte(literal, byte);
    return tprint("%:%:%", ok, location.line_number, location.character_number);
}

PLAIN_CODE :: #code "SELECT id FROM users";

ESCAPED_CODE :: #code "a\tb\x41\u00e9 \"q\" z";
EIGHT_CODE :: #code "\U0001F600!";

HERE_CODE :: #code #string SQL
SELECT 1
  FROM nowhere
SQL;

PERCENT_CODE :: #code #string,\% END
a\%b
END;

NEXT_CODE :: #code #string /* the name */ // is on the next line
    TAG
ab
TAG;

// A literal made by `#insert` is in no file: the compiler has its text.
#insert #string DONE
INSERTED_CODE :: #code "SELECT id";
DONE

// Where `PLAIN_CODE` starts, for a call the running program makes.
PLAIN_START :: #run -> Source_Code_Location {
    literal := cast(*Code_Literal) compiler_get_nodes(PLAIN_CODE);
    start: Source_Code_Location;
    start.fully_pathed_filename = literal.enclosing_load.fully_pathed_filename;
    start.line_number = literal.l0;
    start.character_number = literal.c0;

    return start;
};

PLAIN :: #run where(PLAIN_CODE, 7);
ESCAPED :: #run where(ESCAPED_CODE, 11);
EIGHT :: #run where(EIGHT_CODE, 4);
END_AT :: #run where(PLAIN_CODE, 20);
HERE :: #run where(HERE_CODE, 12);
PERCENT :: #run where(PERCENT_CODE, 2);
NEXT :: #run where(NEXT_CODE, 1);
OUTSIDE :: #run where(PLAIN_CODE, 99);
INSERTED :: #run where(INSERTED_CODE, 7);

main :: () {
    expect("plain", PLAIN, "true:15:29");
    // a, \t, b, \x41, \u00e9 (two bytes), space, \", q, \", space, z: byte 11 is `z`.
    expect("escaped", ESCAPED, "true:17:45");
    expect("eight", EIGHT, "true:18:32");
    expect("end", END_AT, "true:15:42");
    expect("here", HERE, "true:22:4");
    expect("percent", PERCENT, "true:26:4");
    expect("next line", NEXT, "true:31:2");
    expect("outside", OUTSIDE, "false:15:21");
    expect("inserted", INSERTED, "true:1:32");

    location, ok := String_Literal.location_of_byte(PLAIN_START, "SELECT id FROM users", 7);

    expect("at run time", tprint("%:%:%", ok, location.line_number, location.character_number), "true:15:29");
    if failures exit(1);

    print("ok\n");
}

failures := 0;

expect :: (what: string, got: string, wanted: string) {
    if got == wanted return;
    print("FAIL %: got %, wanted %\n", what, got, wanted);
    failures += 1;
}

//= exit 0
