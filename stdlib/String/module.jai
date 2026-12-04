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

#load "string.jai";

starts_with :: begins_with;
decomp_filename :: path_decomp;
path_basename :: basename;

// Basic's names are members of this module (`String.tprint`), but importing String does not
// bring them into scope.
Basic :: #import "Basic";

#scope_module
using Basic;
