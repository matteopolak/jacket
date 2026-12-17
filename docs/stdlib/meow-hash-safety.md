# MeowHash input safety

Native `meow_hash` accepts exact input extents at arbitrary alignments. It never reads outside the bytes you give it.

- One-shot hashing reads `Len` bytes.
- Streaming updates read each chunk's `Len` bytes.
- Register finalization reads only the `Len & 255` residual bytes at its supplied pointer.
- `MeowAbsorbBlocks` requires `BlockCount * 256` readable bytes.
- Null is valid for zero-length input.
- Seeds and non-null stored-state outputs still require 128 bytes.

```jai,ignore
bytes := NewArray(3, u8);
defer free(bytes.data);
bytes[0] = 1; bytes[1] = 2; bytes[2] = 3;
#asm { pxor hash:, hash; }
MeowHash(MeowDefaultSeed, 3, bytes.data, hash);
low := MeowU64From(hash, 0);
```

No readable allocation or page padding is required. Default digests, seeds and stored states are unchanged.

## Read boundaries and tables

Each mixing lane reads exactly 32 bytes: four 16-byte loads at offsets 0, 1, 15 and 16. Eight lanes read one complete 256-byte block.

Finalization processes only complete 32-byte residual lanes and, when present, the complete 16-byte piece immediately preceding the partial lane.

For an external partial lane, `finish` builds the 16-byte shuffle window from residual bytes only, zero outside them:

- A window inside the object is loaded directly.
- A window that runs past the end is made from a load of the object's last 16 bytes, shifted down with `MeowTailShift`.
- Objects under 16 bytes are copied into a zeroed local array.

The old 4096-byte alignment rule remains solely to select the legacy shuffle window and mutable table index. It does not authorize any caller-memory load.

`MeowMaskLen` and `MeowShiftAdjust` remain mutable. Valid residual bytes keep the legacy transformations. Selecting a byte outside the residual object now yields zero, so earlier results that depended on neighboring memory are not guaranteed.

The streamed overload still loads within its own 256-byte buffer, so a mutated mask may expose stale buffered bytes. Default masks exclude them. Portable hashing is an independent check of the default table only; it says nothing about mutated native tables.
