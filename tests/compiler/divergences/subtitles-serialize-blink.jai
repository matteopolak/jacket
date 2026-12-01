// serialize and load round-trip: an event loaded without a parameter is written without one.

#import "Basic";
#import "Subtitles";
#import "String";

main :: () {
    text := "[1]\n:scene\n= Bob 2.5\nHello there.\n+ blink\n"; // `+ blink` has no parameter
    ok, subs := load_subtitles_from_memory(text, "t");

    print("loaded %\n", ok);
    assert(ok);
    out := serialize(*subs);

    print("serialized:\n%\n", out);
    ok2, subs2 := load_subtitles_from_memory(out, "t2");

    print("reloaded %\n", ok2);
    assert(ok2);
    no_parameter := true;

    for sec: subs2.all_sections for ev : sec.events {
        print("event name='%' parameter='%' (want empty parameter)\n", ev.name, ev.parameter);
        if ev.parameter.count != 0 no_parameter = false;
    }

    invented := find_index_from_left(out, "+ blink 2.5") >= 0;

    print("every parameter empty: % (want true)\n", no_parameter);
    print("serialized text has \"+ blink 2.5\": % (want false)\n", invented);
    assert(no_parameter);
    assert(!invented); // no invented parameter
    print("ok\n");
}
