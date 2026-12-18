// test: only(.LINUX, .WASM)
// Ours: the size of each FreeType declaration on the CPU it is compiled for.
// The declarations are the ones of the CPU they are compiled for: `ptrdiff_t`, `FT_Long` and the records that hold pointers or
// `long` have that CPU's size. The sizes are checked while compiling, so a check for another CPU (`jaic -check -target ...`)
// checks that CPU's declarations.
#import "Basic";
#import "freetype";

// The memory manager is a pointer and three procedures.
#assert size_of(FT_MemoryRec_) == 4 * size_of(*void);
#assert size_of(FT_PtrDist) == size_of(*void);
#assert size_of(FT_Long) == size_of(*void) && size_of(FT_ULong) == size_of(*void);
#assert size_of(FT_Pos) == size_of(*void);
#assert size_of(FT_Vector) == 2 * size_of(*void);

main :: () {
    print("ok\n");
}

//= stdout
//| ok
