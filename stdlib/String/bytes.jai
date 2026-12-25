// The bytes [trim], [trim_left] and [trim_right] remove by default: space, tab, carriage return and line feed.
// Sources: [@yanchith/editor, src/editor/scope.jai:306], [@valignatev/hitboxer, main.jai:1551], [@lungsin/we-have-splitwise-at-home, splitbill.jai:72]
DEFAULT_SPACES :: " \t\r\n";
// The bytes [parse_token] treats as tokens of their own by default: `;`, `=`, `(` and `)`.
// Sources: [@jblow-stream-value, 0:06:08]
DEFAULT_DELIMITERS :: ";=()";

// The part of `s` that starts at `index` and holds at most `count` bytes; empty when `index` is
// past the end. Both must not be negative: a negative one fails an assert.
//
// ```jai
// assert(slice("hello world", 6, 5) == "world");
// assert(slice("abc", 2, 10) == "c"); // cut short, not an error
// assert(slice("abc", 5, 1) == "");
// ```
// Sources: [@jblow-stream-value, 0:50:13], [@corruptmemory/jai-wayland, src/xml.jai:133], [@dinkelspiel/lavender, src/common/ini.jai:13]
slice :: inline (s: string, index: s64, count: s64) -> string {
    assert(index >= 0 && count >= 0);
    if index >= s.count return "";
    return .{ min(count, s.count - index), s.data + index };
} @UseResult

// Orders two strings byte by byte: -1 when `a` sorts first, 1 when `b` does, 0 when they are equal.
//
// A string that is a prefix of another sorts first. Bytes compare as unsigned numbers, so the order
// is not locale aware and UTF-8 text sorts by code point.
//
// ```jai
// assert(compare("apple", "banana") == -1);
// assert(compare("b", "a") == 1);
// assert(compare("ab", "ab") == 0);
// assert(compare("a", "ab") == -1);
// ```
// Sources: [@jblow-stream-2022-02-18-i-took-today-off-do-something, 2:02:50], [@mimhufford/adventofcode, 2018/04.jai:4], [@tsoding/markut, jai/modules/jaison/generic.jai:191]
compare :: (a: string, b: string) -> int {
    count := min(a.count, b.count);

    // Long common prefixes go to memcmp; for short strings the call costs more than the loop.
    if count >= 32 {
        order := memcmp(a.data, b.data, count);
        if order < 0 return -1;
        if order > 0 return 1;
        return ifx a.count < b.count then -1 else ifx a.count > b.count then 1 else 0;
    }

    for i: 0..count - 1 {
        if a[i] < b[i] return -1;
        if a[i] > b[i] return 1;
    }

    if a.count < b.count return -1;
    if a.count > b.count return 1;

    return 0;
} @UseResult

// Like [compare], but ASCII letters match in either case. Bytes outside `A-Z` and `a-z` compare as they are,
// so this does not fold other scripts.
//
// ```jai
// assert(compare_nocase("Hello", "hELLO") == 0);
// assert(compare_nocase("a", "B") == -1);
// ```
// Sources: [@jblow-stream-value, 0:00:58], [@davidcolson/photon, source/main.jai:1606], [@4iwen/voxerra, engine/ui/asset_browser.jai:542]
compare_nocase :: (a: string, b: string) -> int {
    for i: 0..min(a.count, b.count) - 1 {
        x := to_lower(a[i]);
        y := to_lower(b[i]);
        if x < y return -1;
        if x > y return 1;
    }

    if a.count < b.count return -1;
    if a.count > b.count return 1;

    return 0;
}

// Whether the two strings hold the same bytes. The same as `a == b`.
//
// ```jai
// assert(equal("jai", "jai") && !equal("jai", "Jai"));
// ```
// Sources: [@mimhufford/adventofcode, 2015/05.jai:50], [@tsoding/markut, jai/modules/jaison/module.jai:141], [@superjustin5000/tools_jai, obj.jai:59]
equal :: (a: string, b: string) -> bool {
    return a == b;
} @UseResult

// Whether the two strings are equal when ASCII letters are matched in either case. See [compare_nocase].
//
// ```jai
// assert(equal_nocase("MiXeD", "mixed"));
// assert(!equal_nocase("abc", "abcd"));
// ```
// Sources: [@kujukuju/contiguousjsonjai, module.jai:118], [@superjustin5000/tools_jai, asset_builder.jai:873], [@kujukuju/jaiserializer, module.jai:878]
equal_nocase :: (a: string, b: string) -> bool {
    return compare_nocase(a, b) == 0;
}

// Whether `s` starts with `prefix`. An empty prefix always matches.
//
// ```jai
// assert(begins_with("filename.txt", "file"));
// assert(!begins_with("file", "filename"));
// ```
// Sources: [@corruptmemory/jai-wayland, src/xml.jai:133], [@dinkelspiel/lavender, src/compositor/config.jai:196], [@mimhufford/adventofcode, 2015/06.jai:8]
begins_with :: (s: string, prefix: string) -> bool {
    return s.count >= prefix.count && slice(s, 0, prefix.count) == prefix;
} @UseResult

// Whether `s` ends with `suffix`. An empty suffix always matches.
//
// ```jai
// assert(ends_with("filename.txt", ".txt"));
// assert(!ends_with("txt", "name.txt"));
// ```
// Sources: [@corruptmemory/jai-wayland, src/main.jai:76], [@orangelightning219/jai-format, tests/tests.jai:35], [@konnortimmons1297/code_searcher, code_search.jai:256]
ends_with :: (s: string, suffix: string) -> bool {
    return s.count >= suffix.count && slice(s, s.count - suffix.count, suffix.count) == suffix;
} @UseResult

// Like [begins_with], with ASCII letters matched in either case.
//
// ```jai
// assert(begins_with_nocase("Content-Length: 5", "content-length"));
// ```
// Sources: [@davidcolson/photon, source/command_palette.jai:983], [@kujukuju/contiguousjsonjai, module.jai:105], [@bsalmon842/bs_modules, ImGui_1_9/generate.jai:134]
begins_with_nocase :: (s: string, prefix: string) -> bool {
    return s.count >= prefix.count && equal_nocase(slice(s, 0, prefix.count), prefix);
}

// Like [ends_with], with ASCII letters matched in either case.
//
// ```jai
// assert(ends_with_nocase("PHOTO.JPG", ".jpg"));
// ```
// Sources: [@kujukuju/contiguousjsonjai, module.jai:105], [@tackwin/ground, Win32_Platform.jai:505], [@jai-toolbox/mwe_bsp_loading, src/main.jai:66]
ends_with_nocase :: (s: string, suffix: string) -> bool {
    return s.count >= suffix.count && equal_nocase(slice(s, s.count - suffix.count, suffix.count), suffix);
}

// Whether the byte `c` appears in `chars`.
//
// ```jai
// assert(is_any(#char "b", "abc"));
// assert(!is_any(#char "z", "abc"));
// ```
// Sources: [@segcore/jai-protobuf, generator.jai:1451], [@ivo-balbaert/the_way_to_jai, examples/19/19.2_bytes.jai:13], [@stuart-mouse/imjson, module.jai:422]
is_any :: (c: u8, chars: string) -> bool {
    for byte: chars if byte == c return true;
    return false;
}

// The index of the first `byte` in `s` at or after `start_index`, or -1 when there is none.
//
// A negative `start_index` starts at the beginning. Takes `O(n)` time; past the first few bytes,
// long strings are searched with vector instructions. The last one is [find_index_from_right].
//
// ```jai
// assert(find_index_from_left("a/b/c", #char "/") == 1);
// assert(find_index_from_left("a/b/c", #char "/", 2) == 3);
// assert(find_index_from_left("abc", #char "/") == -1);
// ```
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:31:06], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:15:42], [@valigo-2025-10-15-test-runner-from-scratch-advanced, 2:35:04]
find_index_from_left :: (s: string, byte: u8, start_index := 0) -> s64 #no_abc {
    i := max(start_index, 0);
    probe_end := min(s.count, i + BYTE_PROBE);

    while i < probe_end {
        if s[i] == byte return i;
        i += 1;
    }

    if s.count - i >= VECTOR_MIN return vector_find(s, byte, i);

    while i < s.count {
        if s[i] == byte return i;
        i += 1;
    }

    return -1;
} @UseResult

// The index of the last `byte` in `s`, or -1 when there is none.
//
// ```jai
// assert(find_index_from_right("a/b/c", #char "/") == 3);
// ```
// Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:16:12], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:24:06], [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:40:21]
find_index_from_right :: (s: string, byte: u8) -> s64 #no_abc {
    if s.count >= VECTOR_MIN return vector_find_last(s, byte);
    return scan_last(s, byte);
} @UseResult

// The index of the first byte of `s` that is in `bytes`, or -1 when there is none.
//
// An empty `bytes` never matches.
//
// ```jai
// assert(find_index_of_any_from_left("key=value;", "=;") == 3);
// ```
// Sources: [@jblow-stream-value, 1:15:01], [@creikey/fastcord, src/discord/account.jai:294], [@c4llv07e/jai_projects, ste.jai:306]
find_index_of_any_from_left :: (s: string, bytes: string) -> s64 #no_abc {
    if s.count >= VECTOR_MIN return vector_find_any(s, bytes);
    for byte, i: s if is_any(byte, bytes) return i;
    return -1;
}

// The index of the last byte of `s` that is in `bytes`, or -1 when there is none.
//
// ```jai
// assert(find_index_of_any_from_right("dir\\sub/file", "/\\") == 7);
// ```
// Sources: [@jblow-stream-value, 1:15:01], [@creikey/fastcord, src/discord/guild_admin.jai:870], [@lucasmeijer/once-campfire-jai, src/framework/kit/multipart.jai:289]
find_index_of_any_from_right :: (s: string, bytes: string) -> s64 #no_abc {
    if s.count >= VECTOR_MIN return vector_find_last_any(s, bytes);
    return scan_last_any(s, bytes);
}

// The index where `substring` first appears in `s`, searching from `start_index`, or -1 when it does not.
//
// An empty `substring` is never found, so the result is -1. `start_index` must not be negative, or an
// assert fails (the byte overload accepts a negative one).
//
// ```jai
// assert(find_index_from_left("banana", "ana") == 1);
// assert(find_index_from_left("banana", "ana", 2) == 3);
// assert(find_index_from_left("banana", "") == -1);
// ```
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:31:06], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:15:42], [@valigo-2025-10-15-test-runner-from-scratch-advanced, 2:35:04]
find_index_from_left :: (s: string, substring: string, start_index := 0) -> s64 {
    if substring.count == 0 return -1;

    // Skipping to candidates by their first byte is several times faster than comparing at every offset.
    first := substring.data[0];
    last := s.count - substring.count;

    assert(start_index >= 0, "start_index is negative: %", start_index);
    i := start_index;
    probe_end := min(last, start_index + SUBSTRING_PROBE);

    while i <= probe_end {
        if s.data[i] == first && slice(s, i, substring.count) == substring return i;
        i += 1;
    }

    if i > last return -1;
    if s.count - i >= SUBSTRING_VECTOR_MIN return vector_find_substring(s, substring, i);

    while i <= last {
        if s.data[i] == first && slice(s, i, substring.count) == substring return i;
        i += 1;
    }

    return -1;
} @UseResult

// The index where `substring` last appears in `s`, or -1 when it does not. An empty `substring` is never found.
//
// Matches may overlap: the last `ana` in `banana` starts at 3.
//
// ```jai
// assert(find_index_from_right("banana", "ana") == 3);
// ```
// Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:16:12], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:24:06], [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:40:21]
find_index_from_right :: (s: string, substring: string) -> s64 {
    if substring.count == 0 return -1;
    if s.count >= SUBSTRING_VECTOR_MIN return vector_find_last_substring(s, substring);

    i := s.count - substring.count;
    while i >= 0 {
        if slice(s, i, substring.count) == substring return i;
        i -= 1;
    }

    return -1;
} @UseResult

// The index where `substring` last appears in `s`, and whether it was found. When it is not found the index is -1.
// An empty `substring` is never found.
//
// ```jai
// index, found := last_index_of_string("jai/bin/jai/x", "jai/");
// assert(found && index == 8);
// ```
// Sources: [@onelivesleft/jai-cookbook, compiling/windows_application.jai:119], [@nafonso/netrix, build.jai:67]
last_index_of_string :: (s: string, substring: string) -> int, found: bool {
    index := find_index_from_right(s, substring);

    return index, index >= 0;
}

// The index where `substring` first appears in `s` when ASCII letters are matched in either case, and
// whether it was found. When it is not found the index is -1. An empty `substring`, or one longer than `s`,
// is never found.
//
// ```jai
// index, found := index_of_string_nocase("Hello World", "WORLD");
// assert(found && index == 6);
// ```
// Sources: [@kujukuju/jaibullet, generate.jai:65], [@acoto87/jai-modules, strings/module.jai:86]
index_of_string_nocase :: (s: string, substring: string) -> int, found: bool {
    if substring.count == 0 || substring.count > s.count return -1, false;
    for i: 0..s.count - substring.count if equal_nocase(slice(s, i, substring.count), substring) return i, true;
    return -1, false;
}

// Whether `substring` appears in `s`, and the part of `s` after its first match. When it does not appear the
// remainder is empty. An empty `substring` is never found. The remainder points into `s`.
//
// ```jai
// found, rest := contains("copper/blue", "per/");
// assert(found && rest == "blue");
// ```
// Sources: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:24:53], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 2:49:15], [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 4:18:45]
contains :: (s: string, substring: string) -> (found: bool, remainder: string) {
    i := find_index_from_left(s, substring);
    if i < 0 return false, "";
    return true, slice(s, i + substring.count, s.count);
} @UseResult

// Like [contains], with ASCII letters matched in either case.
//
// ```jai
// found, rest := contains_nocase("abcDEFghi", "def");
// assert(found && rest == "ghi");
// ```
// Sources: [@grouflon/yae-jai, tools/os.jai:33], [@4iwen/voxerra, engine/ui/asset_browser.jai:644], [@acoto87/jai-modules, strings/module.jai:54]
contains_nocase :: (s: string, substring: string) -> (found: bool, remainder: string) {
    i, found := index_of_string_nocase(s, substring);
    if !found return false, "";
    return true, slice(s, i + substring.count, s.count);
}

// Whether the byte `char` appears in `s`, and the part of `s` after its first occurrence.
//
// ```jai
// found, rest := contains("key=value", #char "=");
// assert(found && rest == "value");
// ```
// Sources: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:24:53], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 2:49:15], [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 4:18:45]
contains :: (s: string, char: u8) -> (found: bool, remainder: string) {
    i := find_index_from_left(s, char);
    if i < 0 return false, "";
    return true, slice(s, i + 1, s.count);
} @UseResult

// Whether any byte of `chars` appears in `s`, and the part of `s` after the first such byte.
//
// ```jai
// found, rest := contains_any_character("a,b;c", ";,");
// assert(found && rest == "b;c");
// ```
// Sources: [@giopat/kiwix-syncher, patterns.jai:122], [@bsalmon842/loam, code/json.jai:478], [@apilatosba/nvidia_sadeg, modules/osor_vulkan/generate_code/generate_vulkan_code.jai:642]
contains_any_character :: (s: string, chars: string) -> (found: bool, remainder: string) {
    i := find_index_of_any_from_left(s, chars);
    if i < 0 return false, "";
    return true, slice(s, i + 1, s.count);
}

// Whether any of the `substrings` appears in `s`, and the part of `s` after the earliest match. At one
// position the first substring listed wins. Empty substrings are ignored.
//
// ```jai
// found, rest := contains_any_string("say hello world", "world", "hello");
// assert(found && rest == " world");
// ```
// Sources: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:25:04]
contains_any_string :: (s: string, substrings: ..string) -> (found: bool, remainder: string) {
    for i: 0..s.count - 1 for sub : substrings {
        if sub.count > 0 && begins_with(slice(s, i, s.count), sub) return true, slice(s, i + sub.count, s.count);
    }

    return false, "";
}

// Overwrites every byte of `s` that is in `chars` with `replacement`. `s` is changed in place, so it
// must not be a string literal.
//
// ```jai
// text := copy_string("a-b_c");
// defer free(text);
// replace_chars(text, "-_", #char " ");
// assert(text == "a b c");
// ```
// Sources: [@grouflon/yae-jai, tools/filesystem.jai:59], [@murky15/codebase, code/archive/bean_game/website/website.jai:292], [@tracemyers/big-mango, src/vulkan.jai:2104]
replace_chars :: (s: string, chars: string, replacement: u8) {
    for i: 0..s.count - 1 if is_any(s[i], chars) s.data[i] = replacement;
}

// Turns the ASCII capitals of `s` into lower case, in place. Other bytes are left as they are, so UTF-8
// text is not folded. `s` must be writable, not a string literal. The copying form is
// [to_lower_copy].
//
// ```jai
// text := copy_string("MiXeD");
// defer free(text);
// to_lower_in_place(text);
// assert(text == "mixed");
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/map_and_menu.jai:421], [@awayofmusic/awayofmusic, thegame_settings.jai:417], [@sjorsdonkers/toml-jai, src/serialize.jai:278]
to_lower_in_place :: ($$s: string) {
    for i: 0..s.count - 1 s.data[i] = to_lower(s[i]);
}

// Turns the ASCII lower case letters of `s` into capitals, in place. See [to_lower_in_place]; the
// copying form is [to_upper_copy].
//
// ```jai
// text := copy_string("MiXeD");
// defer free(text);
// to_upper_in_place(text);
// assert(text == "MIXED");
// ```
// Sources: [@exercism/jai, exercises/shared/generator/formatting.jai:27], [@katajisto/trueno, first.jai:109], [@lucidvisionsnet/wayland-xkb-bindings-jai, wayland-scanner-jai.jai:113]
to_upper_in_place :: ($$s: string) {
    for i: 0..s.count - 1 s.data[i] = to_upper(s[i]);
}

// A copy of `s` with ASCII capitals turned into lower case. The copy is allocated with the context
// allocator and the caller frees it.
//
// ```jai
// lower := to_lower_copy("Hello");
// defer free(lower);
// assert(lower == "hello");
// ```
// Sources: [@dinkelspiel/lavender, src/compositor/config.jai:114], [@rubenbala/uppies, build.jai:324], [@corruptmemory/understanding-graphics-apis, tools/lesson-check/check.jai:588]
to_lower_copy :: (s: string) -> string {
    result := copy_string(s);
    to_lower_in_place(result);
    return result;
} @UseResult

// A copy of `s` with ASCII lower case letters turned into capitals. The copy is allocated with the
// context allocator and the caller frees it.
//
// ```jai
// upper := to_upper_copy("Hello");
// defer free(upper);
// assert(upper == "HELLO");
// ```
// Sources: [@tsoding/markut, jai/modules/jaison/examples/example.jai:389], [@gabrielmfern/forbear, build.jai:177], [@superjustin5000/tools_jai, meta_generator.jai:879]
to_upper_copy :: (s: string) -> string {
    result := copy_string(s);
    to_upper_in_place(result);
    return result;
} @UseResult

// `s` without the `chars` at its start; the result points into `s`. See [trim].
//
// ```jai
// assert(trim_left("  hi ") == "hi ");
// ```
// Sources: [@jblow-stream-value, 1:41:36], [@jblow-stream-2019-01-29-compiler-programming-finishing-visual-studio, 1:42:33], [@mimhufford/adventofcode, 2016/03.jai:18]
trim_left :: (s: string, chars := DEFAULT_SPACES) -> string {
    i: s64;
    while i < s.count && is_any(s[i], chars) i += 1;
    return slice(s, i, s.count - i);
} @UseResult

// `s` without the `chars` at its end; the result points into `s`. See [trim].
//
// ```jai
// assert(trim_right("  hi ") == "  hi");
// ```
// Sources: [@jblow-stream-value, 1:40:00], [@demonkingswarn/aoc2026, day1_sol1.jai:27], [@konnortimmons1297/code_searcher, code_search.jai:765]
trim_right :: (s: string, chars := DEFAULT_SPACES) -> string {
    count := s.count;
    while count > 0 && is_any(s[count - 1], chars) count -= 1;
    return slice(s, 0, count);
} @UseResult

// `s` without the `chars` at either end; the result points into `s`.
//
// ```jai
// assert(trim("  hi \t") == "hi");
// assert(trim("--x--", "-") == "x");
// ```
//
// - chars: the bytes to cut off, as a string of them: whitespace by default.
// Sources: [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:40:05], [@jblow-stream-value, 1:40:00], [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:12:08]
trim :: (s: string, chars := DEFAULT_SPACES) -> string {
    return trim_right(trim_left(s, chars), chars);
} @UseResult

// `_s` without the spaces, tabs and line breaks at its end. The same as [trim_right].
//
// ```jai
// assert(eat_trailing_spaces("word \t\n") == "word");
// ```
// Sources: [@loochio/ez, src/browser.jai:190]
eat_trailing_spaces :: (_s: string) -> string {
    return trim_right(_s);
}

// The part of `_s` before its first space, tab or line break, or all of it when it has none.
//
// ```jai
// assert(eat_until_space("word and more") == "word");
// assert(eat_until_space("single") == "single");
// ```
// Sources: [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 4:01:41], [@jblow-stream-value, 0:41:14], [@jblow-stream-2020-07-23-programming-compiler-module-code-documenting, 0:22:12]
eat_until_space :: (_s: string) -> string {
    return stop_at_any(_s, DEFAULT_SPACES);
}

// The part of `s` before the first byte that is in `bytes`, or all of `s` when there is none.
//
// ```jai
// assert(stop_at_any("name=value", "=:") == "name");
// ```
// Sources: [@jblow-stream-value, 2:05:41], [@grouflon/yae-jai, tools/reflection.jai:47], [@gabrielmfern/forbear, build.jai:127]
stop_at_any :: (s: string, bytes: string) -> string {
    i := find_index_of_any_from_left(s, bytes);
    if i < 0 return s;
    return slice(s, 0, i);
}

// Removes the carriage return from every `\r\n` pair in `s`, in place, and shortens `s`. A lone `\r` is
// kept. `s` must be writable.
//
// ```jai
// text := copy_string("a\r\nb\rc");
// defer free(text);
// normalize_line_endings(*text);
// assert(text == "a\nb\rc");
// ```
// Sources: [@achmli/jaileetcode, problems.jai:216]
normalize_line_endings :: (s: *string) {
    write: s64;

    for read: 0..s.count - 1 {
        if s.data[read] == #char "\r" && read + 1 < s.count && s.data[read + 1] == #char "\n" continue;
        s.data[write] = s.data[read];
        write += 1;
    }

    s.count = write;
}

// A copy of `s` with the carriage return removed from every `\r\n` pair. A lone `\r` is kept. The copy is
// allocated with the context allocator and the caller frees it.
//
// ```jai
// text := normalize_line_endings("one\r\ntwo");
// defer free(text);
// assert(text == "one\ntwo");
// ```
// Sources: [@achmli/jaileetcode, problems.jai:216]
normalize_line_endings :: (s: string) -> string {
    result := copy_string(s);
    normalize_line_endings(*result);
    return result;
}

// Splits `s` at the first `byte`. Returns whether it was found, the part before it and the part after it.
//
// When the byte is not found the result is `false`, all of `s` and an empty string. Both parts point
// into `s`.
//
// ```jai
// found, left, right := split_from_left("key=a=b", #char "=");
// assert(found && left == "key" && right == "a=b");
//
// found, left, right = split_from_left("none", #char "=");
// assert(!found && left == "none" && right == "");
// ```
// Sources: [@jblow-stream-value, 1:16:46], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:10:26], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:15:49]
split_from_left :: (s: string, byte: u8) -> (found: bool, left: string, right: string) {
    i := find_index_from_left(s, byte);
    if i < 0 return false, s, "";
    return true, slice(s, 0, i), slice(s, i + 1, s.count);
}

// Splits `s` at the last `byte`. Returns whether it was found, the part before it and the part after it.
//
// When the byte is not found the result is `false`, all of `s` and an empty string, as for
// [split_from_left] and the string overload. Both parts point into `s`.
//
// ```jai
// found, left, right := split_from_right("a.b.c", #char ".");
// assert(found && left == "a.b" && right == "c");
//
// found, left, right = split_from_right("abc", #char ".");
// assert(!found && left == "abc" && right == "");
// ```
// Sources: [@jblow-stream-value, 1:16:46], [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:49:22], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:15:42]
split_from_right :: (s: string, byte: u8) -> (found: bool, left: string, right: string) {
    i := find_index_from_right(s, byte);
    if i < 0 return false, s, "";
    return true, slice(s, 0, i), slice(s, i + 1, s.count);
}

// Splits `s` at the first `separator`. Returns whether it was found, the part before it and the part after it.
//
// When the separator is not found, or is empty, the result is `false`, all of `s` and an empty string.
//
// ```jai
// found, left, right := split_from_left("a::b::c", "::");
// assert(found && left == "a" && right == "b::c");
// ```
// Sources: [@jblow-stream-value, 1:16:46], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:10:26], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:15:49]
split_from_left :: (s: string, separator: string) -> (found: bool, left: string, right: string) {
    i := find_index_from_left(s, separator);
    if i < 0 return false, s, "";
    return true, slice(s, 0, i), slice(s, i + separator.count, s.count);
}

// Splits `s` at the last `separator`. Returns whether it was found, the part before it and the part after it.
//
// When the separator is not found, or is empty, the result is `false`, all of `s` and an empty string.
//
// ```jai
// found, left, right := split_from_right("a::b::c", "::");
// assert(found && left == "a::b" && right == "c");
// ```
// Sources: [@jblow-stream-value, 1:16:46], [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:49:22], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:15:42]
split_from_right :: (s: string, separator: string) -> (found: bool, left: string, right: string) {
    i := find_index_from_right(s, separator);
    if i < 0 return false, s, "";
    return true, slice(s, 0, i), slice(s, i + separator.count, s.count);
}

// Splits `s` at the first byte that is in `bytes`. Returns whether one was found, the part before it and
// the part after it. When none is found the result is `false`, all of `s` and an empty string.
//
// ```jai
// found, left, right := split_from_left_by_any("a,b;c", ",;");
// assert(found && left == "a" && right == "b;c");
// ```
// Sources: [@jblow-stream-value, 1:16:46], [@stuart-mouse/jai-lsd, dom.jai:273], [@0xab3/webrtc-jai, modules/Sdp.jai:63]
split_from_left_by_any :: (s: string, bytes: string) -> (found: bool, left: string, right: string) {
    i := find_index_of_any_from_left(s, bytes);
    if i < 0 return false, s, "";
    return true, slice(s, 0, i), slice(s, i + 1, s.count);
}

// Splits `s` at the last byte that is in `bytes`. Returns whether one was found, the part before it and
// the part after it. When none is found the result is `false`, all of `s` and an empty string.
//
// ```jai
// found, left, right := split_from_right_by_any("a,b;c", ",;");
// assert(found && left == "a,b" && right == "c");
// ```
// Sources: [@jblow-stream-value, 1:16:46], [@awayofmusic/awayofmusic, platform_thegame.jai:2238], [@gmoshkin/dotfiles, jai/modules/Sqlite3/examples/build.jai:38]
split_from_right_by_any :: (s: string, bytes: string) -> (found: bool, left: string, right: string) {
    i := find_index_of_any_from_right(s, bytes);
    if i < 0 return false, s, "";
    return true, slice(s, 0, i), slice(s, i + 1, s.count);
}

// The pieces of `s` between each `separator`, as views into `s`, in a new array that the caller frees.
//
// A separator at either end, or two in a row, gives an empty piece, so `n` separators always give
// `n + 1` pieces. An empty string gives one empty piece. The inverse is [join].
//
// ```jai
// pieces := split("a,b,,c", #char ",");
// defer array_free(pieces);
// assert(pieces.count == 4 && pieces[2] == "");
// ```
//
// - separator: a string, or a single byte.

// The pieces of `s` between each `separator` (a string or a byte).
//
// ```jai
// parts := split("a,b,c", ",");
// assert(parts.count == 3 && parts[1] == "b");
// ```
//
// Empty pieces are kept: `;a;;` split at `;` gives four pieces, and an empty string gives one
// empty piece. The array is allocated with the context allocator and the caller frees it with
// `array_free`; the pieces point into `s` and are not freed.
//
// ```jai
// parts := split(";a;;", #char ";");
// defer array_free(parts);
// assert(parts.count == 4 && parts[0] == "" && parts[1] == "a" && parts[3] == "");
// ```
// Sources: [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:40:05], [@jblow-stream-value, 0:03:44], [@dinkelspiel/lavender, src/common/ini.jai:6]
split :: (s: string, separator: $T/ .[string, u8]) -> [] string {
    result: [..] string;
    rest := s;

    while true {
        found, left, right := split_from_left(rest, separator);
        array_add(*result, left);
        if !found break;
        rest = right;
    }

    return result;
} @UseResult

// The strings one after another with `separator` between them, in a new string that the caller frees.
// No strings give an empty string. The inverse is [split].
//
// ```jai
// joined := join("a", "b", "c", separator = ", ");
// defer free(joined);
// assert(joined == "a, b, c");
// ```
//
// - separator: goes between the strings.
// - before_first: also put the separator before the first string.
// - after_last: also put the separator after the last string.

// The strings one after another, with `separator` between them.
//
// ```jai
// assert(join("a", "b", "c", separator = "-") == "a-b-c");
// ```
// Sources: [@jblow-stream-2025-03-17-documentholio, 2:55:42], [@jblow-stream-value, 0:50:41], [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:50:05]
join :: (inputs: ..string, separator := "", before_first := false, after_last := false) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    if inputs.count == 0 return "";
    if before_first append(*builder, separator);

    for s, i: inputs {
        if i > 0 append(*builder, separator);
        append(*builder, s);
    }

    if after_last append(*builder, separator);

    assert(!builder.failed, "join: out of memory");

    return builder_to_string(*builder);
} @UseResult

// A copy of `s` with every non-overlapping `old` replaced by `new`, and how many were replaced.
//
// An empty `old` replaces nothing. Matches are found left to right, so `aa` in `aaaaa` matches
// twice. The copy is allocated with the context allocator and the caller
// frees it.
//
// ```jai
// result, count := replace("aaaaa", "aa", "x");
// defer free(result);
// assert(result == "xxa" && count == 2);
// ```
// Sources: [@jblow-stream-value, 2:16:48], [@konnortimmons1297/code_searcher, code_search.jai:766], [@kujukuju/contiguousjsonjai, reader.jai:1217]
replace :: (s: string, old: string, new: string) -> string, ocurrences: int {
    builder: String_Builder;

    defer free_buffers(*builder);
    count: int;
    rest := s;

    while true {
        found, left, right := split_from_left(rest, old);

        append(*builder, left);
        if !found break;

        append(*builder, new);
        count += 1;
        rest = right;
    }

    assert(!builder.failed, "replace: out of memory");

    return builder_to_string(*builder), count;
} @UseResult

#scope_module

// Strings of VECTOR_MIN bytes or more are searched with the vector searches, shorter ones one byte
// at a time: a call into the vector search costs more than scanning a word, a line or a path. The
// vector searches are separate procedures so the short scans stay small enough to inline, where a
// constant set like "/\\" is unrolled.
VECTOR_MIN :: 64;

// A byte search looks at this many bytes one at a time before it starts the vector search: the byte
// it wants, a delimiter or a newline, is most often that close, and starting a vector search costs
// more than scanning them.
BYTE_PROBE :: 32;

// The last `byte`, one byte at a time. The path helpers use it: a file name or an extension is
// within a few bytes of the end, however long the path.
scan_last :: inline (s: string, byte: u8) -> s64 #no_abc {
    i := s.count;
    while i > 0 {
        i -= 1;
        if s[i] == byte return i;
    }

    return -1;
}

scan_last_any :: inline (s: string, bytes: string) -> s64 #no_abc {
    i := s.count;
    while i > 0 {
        i -= 1;
        if is_any(s[i], bytes) return i;
    }

    return -1;
}

// Searches for a substring compare at each offset for the first SUBSTRING_PROBE bytes, which is
// where most are found; beyond that, preparing the needle for the vector search pays for itself.
SUBSTRING_PROBE :: 64;
SUBSTRING_VECTOR_MIN :: 256;

#scope_file
Search :: #import "Extensions/Text";

vector_find :: no_inline (s: string, byte: u8, start: s64) -> s64 {
    return Search.find(s, byte, start);
}

vector_find_last :: no_inline (s: string, byte: u8) -> s64 {
    return Search.find_last(s, byte);
}

// Any number of bytes: up to three have a vector search, more are checked one by one.
vector_find_any :: no_inline (s: string, bytes: string) -> s64 {
    if bytes.count <= 3 return Search.find_any(s, cast([] u8) bytes, 0);

    for byte, i: s if is_any(byte, bytes) return i;

    return -1;
}

vector_find_last_any :: no_inline (s: string, bytes: string) -> s64 {
    if bytes.count <= 3 return Search.find_last_any(s, cast([] u8) bytes);

    i := s.count;
    while i > 0 {
        i -= 1;
        if is_any(s[i], bytes) return i;
    }

    return -1;
}

vector_find_substring :: no_inline (s: string, substring: string, start: s64) -> s64 {
    return Search.find(s, substring, start);
}

vector_find_last_substring :: no_inline (s: string, substring: string) -> s64 {
    return Search.find_last(s, substring);
}
