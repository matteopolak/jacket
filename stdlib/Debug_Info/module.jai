// Readers for the debug formats that executables carry: DWARF (compilation units, line tables, call frames), and the CodeView data of a PDB (the MSF container, type streams, symbols and line tables).
//
// Parsers take the bytes of one section or file and return plain records. A parser that finds malformed or unsupported input logs why and reports failure instead of returning a partial result.
//
// ```jai
// assert(!is_msf("not a pdb"));
// ok, pdb := parse_pdb("not a pdb");
// assert(!ok);
// ```

#load "codeview-values.jai";
#load "dwarf-values.jai";
#load "codeview-model.jai";
#load "codeview-type-model.jai";
#load "codeview-symbol-model.jai";
#load "pdb-model.jai";
#load "dwarf-model.jai";
#load "dwarf-line-header.jai";

#load "dwarf-line-wire.jai";
#load "dwarf-frame.jai";
#load "dwarf-line-query.jai";
#load "dwarf-model-query.jai";
#load "dwarf-public.jai";
#load "debug-int-set.jai";
#load "msf-streams.jai";
#load "msf-page-bits.jai";
#load "msf-wire.jai";
#load "pdb-parser.jai";
#load "codeview-lines.jai";
#load "codeview-symbol-fields.jai";
#load "codeview-string-query.jai";
#load "codeview-types.jai";
#load "codeview-truncate.jai";
#load "codeview-inline.jai";
#load "codeview-symbol-parser.jai";
