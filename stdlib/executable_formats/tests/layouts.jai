// Ours: the record sizes of the Mach-O loader format, which a reader steps through a file by, and ELF flag values.
#import "Basic";
#import "executable_formats";

main :: () {
    assert(size_of(section) == 68);
    assert(size_of(section_64) == 80);
    assert(size_of(Section_64) == 80);
    assert(size_of(routines_command) == 40);
    assert(size_of(routines_command_64) == 72);
    assert(size_of(encryption_info_command_64) == 24);
    assert(cast(u64) Elf_Section_Flags.ORDERED == 0x40000000);
    assert(cast(u64) Elf_Section_Flags.EXCLUDE == 0x80000000);
    print("ok\n");
}

//= stdout
//| ok
