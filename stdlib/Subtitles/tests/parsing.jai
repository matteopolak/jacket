// test: args("$TEMP")
#import "Basic";
S :: #import "Subtitles";
H :: #import "Hash_Table";
F :: #import "File";

errors: int;

capture :: (message: string, data: *void, info: Log_Info) {
    assert(message.count > 0 && data == null && (info.common_flags & .ERROR) != 0);
    errors += 1;
}

main :: () {
    args := get_command_line_arguments();

    assert(args.count == 2);
    input := copy_string("[77]\n# ignored\n:: scene embedded\n+ intro p 0 1\n= ALICE 1.25\nHello <b>raw</b> # tail\n++ gently\n= ALICE 2\nSecond \"line\"\n+ flash bright\n= _\nsilence\n: outro\n= BOB\nBye\n");

    defer free(input);
    ok, subs := S.parse_subtitles(input, "original");

    assert(ok && !subs.data_owned && subs.data.data == input.data);
    assert(subs.all_sections.count == 2);
    section := *subs.all_sections[0];

    assert(section.name == "scene" && section.embed == "embedded" && (section.flags & .FINALIZED) != 0);
    assert(section.instants.count == 3 && section.instants[0].time == 1.25);
    assert(section.instants[0].lines[0].text == "Hello <b>raw</b>");
    assert(section.instants[0].lines[1].type == .DIRECTION);
    assert(section.events.count == 2 && section.events[0].instant_index == -1);
    assert(section.events[1].instant_index == 1 && section.events[1].time_begin == 2);
    found, by_name := H.table_find(*subs.sections_by_name, "scene");

    assert(found && by_name == section);
    path := sprint("%/subtitles-ü.txt", args[1]);

    defer free(path);
    assert(F.write_entire_file(path, input));
    file_ok, owned := S.load_subtitles_from_file(path);

    assert(file_ok && owned.data_owned && owned.data.data != input.data);
    S.release_subtitles(*owned);
    assert(owned.data.data == null && owned.all_sections.count == 0);

    push_context {
        context.logger = capture;
        context.logger_data = null;
        bad_ok, bad := S.parse_subtitles("[1]\n: x\ntext\n", "no-instant");

        assert(!bad_ok && bad.all_sections.count == 0);
        bad_ok, bad = S.parse_subtitles("[1]\n: x\n: x\n", "duplicate");
        assert(!bad_ok && bad.all_sections.count == 0);
        bad_ok, bad = S.parse_subtitles("[1]\n: x\n+ e p\n", "untimed-event");
        assert(!bad_ok && bad.all_sections.count == 0);
        bad_ok, bad = S.parse_subtitles("[1]\n: x\n= a invalid\n", "bad-float");
        assert(!bad_ok && bad.all_sections.count == 0);
        bad_ok, bad = S.parse_subtitles("[1]\n: x\n++ direction\n", "no-direction-instant");
        assert(!bad_ok && bad.all_sections.count == 0);
        bad_ok, bad = S.parse_subtitles("wrong\n: x\n", "header");
        assert(!bad_ok && bad.data.data == null);
    }

    assert(errors == 6);
    empty_ok, empty := S.parse_subtitles("[1]\n# no sections\n", "empty");

    assert(empty_ok && empty.all_sections.count == 0);
    S.release_subtitles(*empty);
    unusual_ok, unusual := S.parse_subtitles("[3]\r\n: café\r\n+ backwards p 5 2\r\n= A -3\r\nwords\r\n= A -5\r\n++ aside\r\n", "unusual");

    assert(unusual_ok && unusual.all_sections[0].name == "café");
    assert(unusual.all_sections[0].events[0].time_begin == 5 && unusual.all_sections[0].events[0].time_end == 2);
    assert(unusual.all_sections[0].instants[0].time == -3 && unusual.all_sections[0].instants[1].time == -5);
    S.release_subtitles(*unusual);
    ambiguous_ok, ambiguous := S.parse_subtitles("[1]\n: s\n+ fade 1.5 2.0\n= A\nspoken\n", "positional");

    assert(ambiguous_ok && ambiguous.all_sections[0].events[0].parameter == "1.5");
    assert(ambiguous.all_sections[0].events[0].time_begin == 2 && ambiguous.all_sections[0].events[0].time_end == -1);
    S.release_subtitles(*ambiguous);
    S.release_subtitles(*subs);
    assert(input[0] == 91 && subs.all_sections.count == 0);
    print("ok\n");
}

// Cites: [@jblow-stream-2025-07-28-sometimes-you-just-got-set-up, 0:00:00], [@jblow-stream-2024-10-06-vr-christian-stream, 0:09:07]
//= exit 0
