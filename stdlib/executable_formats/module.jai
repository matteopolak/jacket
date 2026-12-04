// Readers for executable, object and library files: ELF, Mach-O, PE/COFF, Apple universal binaries,
// `ar` archives and text-based dylib stubs (`.tbd`), plus the format constants and header structs.
//
// Each format has an `is_` check on the file's bytes, a `parse_` procedure for bytes already in
// memory and a `parse_..._file` procedure that reads a path first, such as [is_elf], [parse_elf] and
// [parse_elf_file]. The parse procedures return false on malformed input. Except for `.tbd`, the
// parsed result points into the bytes it was given (its `content`), so keep them alive while it is
// in use; on success, the bytes read by a `_file` procedure stay allocated for the result.

#load "abi.jai";
#load "bitfields.jai";
#load "macho.jai";
#load "coff.jai";
#load "codeview.jai";
#load "elf.jai";
#load "universal.jai";
#load "relocations.jai";
#load "lexer.jai";
#load "tbd.jai";
#load "archive.jai";
