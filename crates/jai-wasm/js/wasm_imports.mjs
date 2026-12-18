// Reads the import section of a WebAssembly module: [{ module, name, kind, params, results }] with value types as names.
const TYPES = { 0x7f: "i32", 0x7e: "i64", 0x7d: "f32", 0x7c: "f64", 0x7b: "v128", 0x70: "funcref", 0x6f: "externref" };

export function readImports(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  let p = 8;
  const u = () => { let r = 0n, s = 0n, x; do { x = b[p++]; r |= BigInt(x & 0x7f) << s; s += 7n; } while (x & 0x80); return Number(r); };
  const name = () => { const n = u(); const t = new TextDecoder().decode(b.subarray(p, p + n)); p += n; return t; };
  const limits = () => { const f = u(); u(); if (f & 1) u(); };
  const types = [];
  const imports = [];
  while (p < b.length) {
    const id = b[p++]; const size = u(); const end = p + size;
    if (id === 1) {
      const n = u();
      for (let i = 0; i < n; i++) {
        if (b[p++] !== 0x60) throw new Error("unsupported type form");
        const np = u(); const params = []; for (let k = 0; k < np; k++) params.push(TYPES[b[p++]]);
        const nr = u(); const results = []; for (let k = 0; k < nr; k++) results.push(TYPES[b[p++]]);
        types.push({ params, results });
      }
    } else if (id === 2) {
      const n = u();
      for (let i = 0; i < n; i++) {
        const module = name(), field = name(); const kind = b[p++];
        if (kind === 0) imports.push({ module, name: field, kind: "function", ...types[u()] });
        else if (kind === 1) { p++; limits(); imports.push({ module, name: field, kind: "table" }); }
        else if (kind === 2) { limits(); imports.push({ module, name: field, kind: "memory" }); }
        else if (kind === 3) { p += 2; imports.push({ module, name: field, kind: "global" }); }
        else throw new Error("unsupported import kind " + kind);
      }
      return imports;
    }
    p = end;
  }
  return imports;
}

// How wide the module's pointers are: 8 when its memory is a Memory64 one (wasm64), else 4 (wasm32).
// Reads the flags of the memory section, whose bit 2 means a 64-bit memory.
export function pointerSize(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  let p = 8;
  const u = () => { let r = 0n, s = 0n, x; do { x = b[p++]; r |= BigInt(x & 0x7f) << s; s += 7n; } while (x & 0x80); return Number(r); };
  while (p < b.length) {
    const id = b[p++]; const size = u(); const end = p + size;
    if (id === 5) {
      u(); // the number of memories: a module has one
      return (b[p] & 0x04) !== 0 ? 8 : 4;
    }
    p = end;
  }
  return 4;
}
