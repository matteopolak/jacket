// A line reader for simple text and configuration files.
//
// It skips blank lines and `#` comments, can read a `[version]` header, and reports problems with
// the file and line number through the context logger. Use `file_to_array` or `file_to_table` to
// load a whole file, or a `Text_File_Handler` to go line by line.
//
// ```jai
// ok, lines := file_to_array("x", use_data_from_memory = true, data_from_memory = "a\n# c\nb\n");
// assert(ok && lines.count == 2);
// for line: lines free(line);
// array_free(lines);
// ```

#scope_file
#load "text-handler.jai";
