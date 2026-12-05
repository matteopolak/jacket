// Returns the line number of `info`: the low 24 bits of `line_and_delta_and_flag`.
// Sources: [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 4:08:46]
get_line_number :: (using info: Codeview_Line_Info) -> u32 {
    return line_and_delta_and_flag & 0x00ffffff;
}
