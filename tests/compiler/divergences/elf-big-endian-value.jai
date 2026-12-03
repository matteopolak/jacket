// The ELF identification byte for big-endian files is 2, and 1 is little-endian. The two
// `Elf_Endianness` values must differ and match the bytes of the format.

#import "Basic";
Formats :: #import "executable_formats";

main :: () {
    lsb := cast(u8) Formats.Elf_Endianness.LSB;
    msb := cast(u8) Formats.Elf_Endianness.MSB;

    print("LSB = % (want 1)\n", lsb);
    print("MSB = % (want 2)\n", msb);
    assert(lsb == 1);
    assert(msb == 2);
    print("ok\n");
}
