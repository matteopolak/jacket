// Scripts written from a model parse back to the same model, whatever the line endings, blank lines
// and `#` comments between the lines, and scripts with bytes changed at random either parse into
// something consistent or fail without leaving anything behind.
#import "Basic";
#import "Random";
S :: #import "Subtitles";
H :: #import "Hash_Table";

Line :: struct {
    direction: bool;
    text: string;
}

Event :: struct {
    name: string;
    parameter: string;
    has_begin: bool;
    begin: float64;
    has_end: bool;
    end: float64;
    instant: s32;
}

Instant :: struct {
    speaker: string;
    has_time: bool;
    time: float64;
    lines: [..] Line;
}

Scene :: struct {
    name: string;
    embed: string;
    finalized: bool;
    instants: [..] Instant;
    events: [..] Event;
}

WORDS :: string.["Hello", "world", "café", "\"quoted\"", "<b>bold</b>", "a-b", "x=1", "1.5", "[1]", "ünï"];
SPEAKERS :: string.["ALICE", "BOB", "_", "narrator"];

errors: int;
accepted: int;
rejected: int;

capture :: (message: string, data: *void, info: Log_Info) {
    errors += 1;
}

pick :: (state: *Random_State, count: int) -> int {
    return cast(int) (random_get(state) % cast(u64) count);
}

// A time that prints and parses back exactly: a multiple of a quarter.
quarter :: (state: *Random_State) -> float64 {
    return (cast(float64) pick(state, 193) - 32) * 0.25;
}

words :: (state: *Random_State) -> string {
    builder: String_Builder;

    for 0..pick(state, 3) {
        if it > 0 append(*builder, " ");
        append(*builder, WORDS[pick(state, WORDS.count)]);
    }

    return builder_to_string(*builder);
}

// One line of the script, with the ending the script uses and now and then a comment or blank
// line before it, which the format skips.
put :: (builder: *String_Builder, state: *Random_State, crlf: bool, line: string) {
    eol := ifx crlf then "\r\n" else "\n";

    if pick(state, 6) == 0 append(builder, eol);
    if pick(state, 6) == 0 print_to_builder(builder, "# note %%", pick(state, 100), eol);

    append(builder, line);
    append(builder, eol);
}

make_scene :: (state: *Random_State, index: int, builder: *String_Builder, crlf: bool) -> Scene {
    scene: Scene;

    scene.name = sprint("scene%", index);
    scene.finalized = pick(state, 3) == 0;
    if pick(state, 2) == 0 scene.embed = sprint("embed%", index);

    header := tprint("%1%2%3", ifx scene.finalized then "::" else ":", scene.name, ifx scene.embed.count > 0 then tprint(" %", scene.embed) else "");

    put(builder, state, crlf, header);

    for 0..pick(state, 5) - 1 {
        if pick(state, 3) == 0 && scene.instants.count > 0 {
            event := Event.{ name = sprint("cue%", it), instant = cast(s32) (scene.instants.count - 1) };
            text := tprint("+ %", event.name);

            // The parameter comes first, so a begin or end time needs one.
            if pick(state, 2) == 0 {
                event.parameter = "p";
                text = tprint("% p", text);

                if pick(state, 2) == 0 {
                    event.has_begin = true;
                    event.begin = quarter(state);
                    text = tprint("% %", text, event.begin);

                    if pick(state, 2) == 0 {
                        event.has_end = true;
                        event.end = quarter(state);
                        text = tprint("% %", text, event.end);
                    }
                }
            }

            array_add(*scene.events, event);
            put(builder, state, crlf, text);
            continue;
        }

        instant := Instant.{ speaker = SPEAKERS[pick(state, SPEAKERS.count)] };
        text := tprint("= %", instant.speaker);

        if pick(state, 3) != 0 {
            instant.has_time = true;
            instant.time = quarter(state);
            text = tprint("% %", text, instant.time);
        }

        put(builder, state, crlf, text);

        for 0..pick(state, 3) - 1 {
            line := Line.{ text = words(state) };

            if pick(state, 3) == 0 {
                line.direction = true;
                put(builder, state, crlf, tprint("++ %", line.text));
            } else {
                put(builder, state, crlf, line.text);
            }

            array_add(*instant.lines, line);
        }

        array_add(*scene.instants, instant);
    }

    return scene;
}

matches :: (scene: Scene, parsed: S.Records.Scene) -> bool {
    if parsed.name != scene.name || parsed.embed != scene.embed return false;
    if (parsed.flags & .FINALIZED) != 0 != scene.finalized return false;
    if parsed.instants.count != scene.instants.count || parsed.events.count != scene.events.count return false;

    for scene.instants {
        got := parsed.instants[it_index];
        want_speaker := ifx it.speaker == "_" then "" else it.speaker;

        if got.speaker != want_speaker || got.time != ifx it.has_time then it.time else -1.0 return false;
        if got.lines.count != it.lines.count return false;

        for it.lines {
            kind := ifx it.direction then S.Records.Dialogue_Line.type.DIRECTION else .SPOKEN;
            if got.lines[it_index].type != kind || got.lines[it_index].text != it.text return false;
        }
    }

    for scene.events {
        got := parsed.events[it_index];

        // An event with no begin time starts when its instant does.
        begin := ifx it.has_begin then it.begin else scene.instants[it.instant].time;

        if !it.has_begin && !scene.instants[it.instant].has_time begin = -1;

        if got.name != it.name || got.parameter != it.parameter || got.instant_index != it.instant return false;
        if got.time_begin != begin || got.time_end != ifx it.has_end then it.end else -1.0 return false;
    }

    return true;
}

// What every parse that succeeds promises, however odd the input was.
consistent :: (subtitles: S.Subtitles) -> bool {
    for subtitles.all_sections {
        found, by_name := H.table_find(*subtitles.sections_by_name, it.name);
        if !found || by_name != *subtitles.all_sections[it_index] return false;

        for earlier: 0..it_index - 1 if subtitles.all_sections[earlier].name == it.name return false;

        for instant: it.instants {
            for line: instant.lines if line.type != .SPOKEN && line.type != .DIRECTION return false;
        }

        for event: it.events {
            if event.instant_index < -1 || event.instant_index >= it.instants.count return false;
        }
    }

    return true;
}

mutate :: (state: *Random_State, text: string) -> string {
    ALPHABET :: ":=+#[]\n\r .-09aZ_";
    bytes := cast([] u8) copy_string(text);

    for 0..pick(state, 4) {
        if bytes.count == 0 break;

        at := pick(state, bytes.count);

        if pick(state, 3) == 0 {
            // Cut the rest of the line, joining the next one to the cut.
            bytes[at] = #char "\n";
        } else {
            bytes[at] = ALPHABET[pick(state, ALPHABET.count)];
        }
    }

    return cast(string) bytes;
}

main :: () {
    state: Random_State;

    random_seed(*state, cast(u64) 20260101);

    push_context {
        context.logger = capture;
        context.logger_data = null;

        for round: 0..299 {
            builder: String_Builder;
            crlf := pick(*state, 2) == 0;
            scenes: [..] Scene;

            put(*builder, *state, crlf, "[1]");

            for 0..pick(*state, 4) - 1 array_add(*scenes, make_scene(*state, it, *builder, crlf));

            text := builder_to_string(*builder);
            ok, parsed := S.parse_subtitles(text, "generated");

            assert(ok, "round %: the script did not parse: %", round, text);
            assert(parsed.all_sections.count == scenes.count, "round %", round);

            for scenes assert(matches(it, parsed.all_sections[it_index]), "round %, scene %: %", round, it_index, text);

            assert(consistent(parsed), "round %", round);
            S.release_subtitles(*parsed);
            assert(parsed.all_sections.count == 0 && parsed.data.data == null);

            for 0..9 {
                changed := mutate(*state, text);
                before := errors;
                parsed_ok, odd := S.parse_subtitles(changed, "mutated");

                if parsed_ok {
                    accepted += 1;
                    assert(consistent(odd), "mutated script: %", changed);
                    S.release_subtitles(*odd);
                } else {
                    rejected += 1;
                    assert(errors == before + 1, "a failed parse reports once: %", changed);
                    assert(odd.all_sections.count == 0 && odd.data.data == null);
                }

                free(changed);
            }
        }
    }

    // The changes must reach both outcomes, or the checks above would be idle.
    assert(accepted > 100 && rejected > 100, "accepted %, rejected %", accepted, rejected);
    print("ok\n");
}

// Cites: [@jblow-stream-2025-07-28-sometimes-you-just-got-set-up, 0:00:00]
//= stdout
//| ok
