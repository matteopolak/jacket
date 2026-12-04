// Searching, comparing, splitting, trimming and scanning strings, and working with file paths.
//
// Strings are bytes. Case-insensitive procedures fold only the ASCII letters, and nothing here
// decodes UTF-8; use `Unicode` for that. Procedures that return a part of their input (`trim`,
// the splits, `path_filename`) return a view into it, not a copy. Procedures that build a new string
// (`join`, `replace`, `to_lower_copy`, `path_join`) allocate it with the context allocator, and the
// caller frees it. A search that finds nothing returns -1, or `false` with an empty or whole string.
//
// ```jai
// assert(trim("  hello  ") == "hello");
// found, key, value := split_from_left("name=jai", #char "=");
// assert(found && key == "name" && value == "jai");
// ```

parse_token :: Impl.parse_token;
match_token :: Impl.match_token;
match_token_nocase :: Impl.match_token_nocase;
parse_bool :: Impl.parse_bool;
parse_enum :: Impl.parse_enum;
parse_int :: Impl.parse_int;
parse_float :: Impl.parse_float;
path_filename :: Impl.path_filename;
path_strip_filename :: Impl.path_strip_filename;
path_extension :: Impl.path_extension;
path_strip_extension :: Impl.path_strip_extension;
path_decomp :: Impl.path_decomp;
basename :: Impl.basename;
path_overwrite_separators :: Impl.path_overwrite_separators;
path_ensure_extension :: Impl.path_ensure_extension;
path_join :: Impl.path_join;
DEFAULT_SPACES :: Impl.DEFAULT_SPACES;
DEFAULT_DELIMITERS :: Impl.DEFAULT_DELIMITERS;
slice :: Impl.slice;
compare :: Impl.compare;
compare_nocase :: Impl.compare_nocase;
equal :: Impl.equal;
equal_nocase :: Impl.equal_nocase;
begins_with :: Impl.begins_with;
ends_with :: Impl.ends_with;
begins_with_nocase :: Impl.begins_with_nocase;
ends_with_nocase :: Impl.ends_with_nocase;
is_any :: Impl.is_any;
find_index_from_left :: Impl.find_index_from_left;
find_index_from_right :: Impl.find_index_from_right;
find_index_of_any_from_left :: Impl.find_index_of_any_from_left;
find_index_of_any_from_right :: Impl.find_index_of_any_from_right;
index_of_string_nocase :: Impl.index_of_string_nocase;
contains :: Impl.contains;
contains_nocase :: Impl.contains_nocase;
contains_any_character :: Impl.contains_any_character;
contains_any_string :: Impl.contains_any_string;
replace_chars :: Impl.replace_chars;
to_lower_in_place :: Impl.to_lower_in_place;
to_upper_in_place :: Impl.to_upper_in_place;
to_lower_copy :: Impl.to_lower_copy;
to_upper_copy :: Impl.to_upper_copy;
trim_left :: Impl.trim_left;
trim_right :: Impl.trim_right;
trim :: Impl.trim;
eat_trailing_spaces :: Impl.eat_trailing_spaces;
eat_until_space :: Impl.eat_until_space;
stop_at_any :: Impl.stop_at_any;
normalize_line_endings :: Impl.normalize_line_endings;
split_from_left :: Impl.split_from_left;
split_from_right :: Impl.split_from_right;
split_from_left_by_any :: Impl.split_from_left_by_any;
split_from_right_by_any :: Impl.split_from_right_by_any;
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
// Sources: [@code-151, native/src/render/crt_looks.jai:271], [@code-108, src/common/ini.jai:6], [@code-265, 2015/05.jai:2]
split :: Impl.split;
// The strings one after another, with `separator` between them.
//
// ```jai
// assert(join("a", "b", "c", separator = "-") == "a-b-c");
// ```
// Sources: [@code-151, native/src/render/crt_looks.jai:294], [@code-108, src/compositor/config.jai:192], [@code-9, main.jai:205]
join :: Impl.join;
replace :: Impl.replace;
wildcard_match :: Impl.wildcard_match;
scan :: Impl.scan;
scan2 :: Impl.scan2;
string_tests :: Impl.string_tests;
starts_with :: begins_with;
// The separator a path joined on this platform uses: `\` on Windows and `/` elsewhere.
// Sources: [@code-144, src/editors.jai:4948], [@code-6, src/editors.jai:4948], [@code-43, src/editors.jai:4954]
PATH_SEPARATOR :: Impl.PATH_SEPARATOR;
#if OS != .NN_SWITCH2 is_absolute_path :: Impl.is_absolute_path;
decomp_filename :: path_decomp;
path_basename :: basename;

// Basic's names are members of this module (`String.tprint`), but importing String does not
// bring them into scope.
Basic :: #import "Basic";

#scope_module
using Basic;

#scope_file
Impl :: #import "internal/string";
