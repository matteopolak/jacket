// The binary layouts and constants of the executable formats Mach-O, PE/COFF and ELF: header and record structs
// whose fields follow the on-disk bytes, and the enums and constants that name their values.
//
// Format sources: [@spec-macos-sdk-mach-o-loader-h], [@spec-macos-sdk-mach-o-nlist-h], [@spec-macos-sdk-mach-o-stab-h], [@spec-macos-sdk-mach-o-reloc-h], [@spec-macos-sdk-mach-machine-h], [@spec-macos-sdk-mach-o-arm64-reloc-h], [@spec-macos-sdk-mach-o-x86-64-reloc-h], [@spec-microsoft-pe-format], [@spec-microsoft-x64-unwind], [@spec-sysv-gabi-elf]
//
// ```jai
// assert(size_of(mach_header_64) == 32);
// ```

#load "abi.jai";
