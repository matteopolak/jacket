// Ours: the row stride of the stb_image_write functions is as wide as a pointer on the CPU they are compiled for.
// The size is checked at compile time; `jaic -check -target ...` of this file checks another CPU's declarations.
#import "Basic";
#import "stb_image_write";

stride_is_pointer_wide :: () {
    info := cast(*Type_Info_Procedure) type_info(type_of(stbi_write_png));
    assert(info.argument_types[5].runtime_size == size_of(*void));
}

#run stride_is_pointer_wide();

main :: () {
    print("ok\n");
}

//= stdout
//| ok
