starts_with :: begins_with;
decomp_filename :: path_decomp;
path_basename :: basename;

// Basic's names are members of this module (`String.tprint`), but importing String does not
// bring them into scope.
Basic :: #import "Basic";

#scope_module
using Basic;

#scope_file
#load "string.jai";
