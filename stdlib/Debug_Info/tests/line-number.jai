#import "Basic";
D :: #import "Debug_Info";

main :: () {
    info := D.Codeview_Line_Info.{ text_offset = 0x40, line_and_delta_and_flag = 0x8100002a };

    print("line %\n", D.get_line_number(info));
    assert(D.get_line_number(info) == 42);
    assert(D.get_line_number(.{ text_offset = 0, line_and_delta_and_flag = 0xffffffff }) == 0xffffff);
}

//= stdout
//| line 42
