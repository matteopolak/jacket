// harfbuzz 15.2.0, written by jacket from its recipe. Do not edit.

#if OS == .WASM {
    #load "declarations/wasm.jai";
} else #if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}
#if OS == .WINDOWS {
    #load "freetype/windows.jai";
} else {
    #load "freetype.jai";
}

#scope_file

need_0 :: #library,link_always "../FreeType/libfreetype";
