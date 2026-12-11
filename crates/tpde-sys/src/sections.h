// Sections that jaic adds to a TPDE object, such as debug information, in the form both C entry
// points take them (jai_tpde.h for `-backend tpde-direct`, shim.cpp for `-backend tpde`).
#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// A relocation in an added section: an absolute address of `size` bytes (4 or 8) at `offset`, of
// symbol `target` (numbered by the entry point) or, with `to_section`, of the start of added
// section `target`, plus `addend`.
typedef struct JtDebugReloc {
  uint64_t offset;
  int64_t addend;
  uint32_t target;
  uint8_t size, to_section, pad[2];
} JtDebugReloc;

// A section to add to the object: its name (".debug_info"), bytes and relocations.
typedef struct JtDebugSection {
  const char *name;
  const uint8_t *bytes;
  const JtDebugReloc *relocs;
  uint64_t name_len, size;
  uint32_t nrelocs, pad;
} JtDebugSection;

#ifdef __cplusplus
}
#endif
