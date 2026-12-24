// Ours: a UTF-8 byte order mark at the start of the text is not part of the first line.
#import "Basic";
#import "Text_File_Handler";

main :: () {
    ok, lines := file_to_array("bom", use_data_from_memory = true, data_from_memory = "\xEF\xBB\xBF# comment\nname\n");

    assert(ok && lines.count == 1 && lines[0] == "name");

    handler: Text_File_Handler;

    start_from_memory(*handler, "bom", "bom", "\xEF\xBB\xBF[2]\nname\n");
    defer deinit(*handler);
    assert(!handler.failed && handler.version == 2);
    line, found := consume_next_line(*handler);

    assert(found && line == "name");
    print("ok\n");
}

//= stdout
//| ok
