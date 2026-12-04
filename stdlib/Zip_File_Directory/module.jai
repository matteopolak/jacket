// Lists the files inside a zip archive: [load_zip_directory] reads its table of contents into a
// [Zip_Directory], and [deinit] frees it.
//
// For new code use `Extensions/Archive`, which reads more formats, reads the entries themselves,
// and says why a read failed. This module returns `false` and nothing else.
//
// | Feature | Zip_File_Directory | Extensions/Archive |
// | --- | --- | --- |
// | Formats | classic ZIP | ZIP, ZIP64, TAR and gzip TAR |
// | Input | a file path | a byte view or a seekable source |
// | Entry contents | not read | `read_entry` and `copy_entry` decode stored and DEFLATE entries and check the CRC |
// | Writing and extracting | no | `encode_archive`, `write_archive` and `extract` |
// | Hostile input | the directory is bounds-checked | the same, plus `Archive_Limits` on sizes and compression ratio |
// | Failure | `false` | an error with a kind and a message |

#load "zip-types.jai";
#load "zip-directory.jai";
