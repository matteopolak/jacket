// The records and constants of the debug formats that executables carry: the DWARF line, frame and type tables, and
// the CodeView data of a PDB (the MSF container, type streams, symbols and line tables), as the format documents define
// them, plus a few queries over them.
//
// Format sources: [@spec-dwarfstd-dwarf5], [@spec-microsoft-pdb-cvinfo-h], [@spec-llvm-pdb-format]
//
// ```jai
// line := Codeview_Line_Info.{ text_offset = 0x40, line_and_delta_and_flag = 0x80000007 };
// assert(get_line_number(line) == 7);
// ```

#load "codeview-values.jai";
#load "dwarf-values.jai";
#load "codeview-model.jai";
#load "codeview-type-model.jai";
#load "codeview-symbol-model.jai";
#load "pdb-model.jai";
#load "dwarf-model.jai";
#load "dwarf-line-header.jai";

#load "dwarf-model-query.jai";
#load "dwarf-public.jai";
#load "debug-int-set.jai";
#load "msf-streams.jai";
#load "codeview-lines.jai";
#load "codeview-types.jai";
