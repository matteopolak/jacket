// harfbuzz 15.2.0, written by jacket from its recipe. Do not edit.

#if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
#load "freetype.jai";

#scope_file

need_0 :: #library,link_always "../FreeType/libfreetype";
