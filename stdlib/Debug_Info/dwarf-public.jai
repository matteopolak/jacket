// Returns the full path of `file_info`: its directory in `info` joined to its path, or the path alone when it is absolute.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:34:09], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:43:06], [@jblow-stream-2023-08-21-compiler, 2:02:20]
get_filename :: (info: Dwarf_Line_Table, file_info: Dwarf_File_Table) -> string {
    path := file_info.path;
    if path.count < 0 || (path.count && !path.data) return "";
    if !path.count || path[0] == #char "/" || !file_info.dir_id return path;

    if info.dirs.count < 0 || file_info.dir_id > cast(u64) info.dirs.count || !info.dirs.data {
        log_error("Debug_Info: invalid DWARF directory ID\n");
        return "";
    }

    directory := info.dirs[file_info.dir_id - 1];
    if directory.count < 0 || (directory.count && !directory.data) {
        log_error("Debug_Info: invalid DWARF directory string\n");
        return "";
    }

    if !directory.count return path;
    if directory[directory.count - 1] == #char "/" return sprint("%%", directory, path);

    return sprint("%/%", directory, path);
}

#scope_file
#import "Basic";

#scope_file
#import "internal/debug-info-model";
