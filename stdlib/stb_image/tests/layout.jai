// Ours: the stb_image declarations are read for the CPU the program is built for, so a record that holds pointers is as wide as they are.
// The size is checked at compile time; `jaic -check -target ...` of this file checks another CPU's declarations.
#import "Basic";
#import "stb_image";

#assert(size_of(stbi_io_callbacks) == 3 * size_of(*void));
#assert(offset_of(stbi_io_callbacks, "eof") == 2 * size_of(*void));

main :: () {
    print("ok\n");
}

//= stdout
//| ok
