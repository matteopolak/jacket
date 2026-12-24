// Ours: the record sizes of the Mach-O loader format, which a reader steps through a file by.
#import "Basic";
#import "executable_formats";

main :: () {
    assert(size_of(section) == 68);
    assert(size_of(section_64) == 80);
    assert(size_of(Section_64) == 80);
    assert(size_of(routines_command) == 40);
    assert(size_of(routines_command_64) == 72);
    assert(size_of(encryption_info_command_64) == 24);
    print("ok\n");
}

//= stdout
//| ok
