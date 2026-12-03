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

#load "../internal/developer-tools/debug-formats/dwarf-line-wire.jai";
#load "../internal/developer-tools/dwarf-frame.jai";
#load "../internal/developer-tools/dwarf-line-query.jai";
#load "../internal/developer-tools/dwarf-model-query.jai";
#load "../internal/developer-tools/dwarf-public.jai";
#load "../internal/developer-tools/debug-int-set.jai";
#load "../internal/developer-tools/msf-streams.jai";
#load "../internal/developer-tools/msf-page-bits.jai";
#load "../internal/developer-tools/msf-wire.jai";
#load "../internal/developer-tools/pdb-parser.jai";
#load "../internal/developer-tools/codeview-lines.jai";
#load "../internal/developer-tools/codeview-symbol-fields.jai";
#load "../internal/developer-tools/codeview-string-query.jai";
#load "../internal/developer-tools/codeview-types.jai";
#load "../internal/developer-tools/codeview-truncate.jai";
#load "../internal/developer-tools/codeview-inline.jai";
#load "../internal/developer-tools/codeview-symbol-parser.jai";
