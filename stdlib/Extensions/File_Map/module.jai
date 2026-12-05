// Releasing a file that `File`'s `map_entire_file_start` returned.
//
// `unmap_entire_file` takes the `Map_File_Info` back: it unmaps the view on Windows and frees the text elsewhere.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/File_Map";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-file-map.txt", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "mapped"));
// info, ok := map_entire_file_start(path);
// assert(ok && info.data == "mapped");
// unmap_entire_file(*info);
// assert(info.data.count == 0);
// ```

// Releases what `map_entire_file_start` returned and leaves `data` empty: it unmaps the view on Windows and frees the
// text elsewhere. Do not use the old `data` afterwards. A failure to unmap is logged and `data` keeps its value.
unmap_entire_file :: (file_info: *File.Map_File_Info) {
    #if OS == .WINDOWS {
        if !View.release_view(*file_info.map_info) {
            context.logger("unmap_entire_file failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            return;
        }
    } else free(file_info.data);

    file_info.data = "";
}

#scope_file
#import "Basic";
File :: #import "File";
#if OS == .WINDOWS View :: #import "internal/files/windows-view";
