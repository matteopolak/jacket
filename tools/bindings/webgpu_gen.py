#!/usr/bin/env python3
"""Generate what the browser playground needs of the WebGPU bindings, from webgpu-headers' machine-readable spec.

    python3 tools/bindings/webgpu_gen.py [--yml PATH]

`webgpu.h` has the C declarations, which `tools/bindings/generator/generate.py --module WebGPU` writes with
Bindings_Generator (`stdlib/Extensions/WebGPU/generated.jai`). The header does not say which callback a request
delivers to, how a struct member is read from JavaScript (an enum's strings, an object handle, a sentinel that means
"undefined"), or the order of a function's arguments by kind. webgpu.yml does, so this reads the pinned file
(`webgpu_headers` in tools/bindings/sources.json: revision + sha256; downloaded into target/webgpu/ unless --yml is given) and writes:

  stdlib/Extensions/WebGPU/generated_wasm.jai                 callback dispatch for the browser sandbox
  crates/jai-wasm/js/webgpu_bindings.generated.mjs layouts and call descriptors for the JS host

See docs/extensions/webgpu.md.

Changing the bindings:

The bindings come from the pinned webgpu-headers revision, which `tools/bindings/sources.json` records as `webgpu_headers` (the revision and the hashes of `webgpu.h` and `webgpu.yml`):

```
webgpu.h  --Bindings_Generator--> stdlib/Extensions/WebGPU/generated.jai         types, enums, flags, defaults, #foreign procs
                                  stdlib/Extensions/WebGPU/generated-native.jai  the two procedures the browser defines itself
webgpu.yml --tools/bindings/webgpu_gen.py--> stdlib/Extensions/WebGPU/generated_wasm.jai       callback dispatch and record (browser)
                                             crates/jai-wasm/js/webgpu_bindings.generated.mjs  struct layouts (4- and 8-byte pointers), enum strings
```

```sh
python3 tools/bindings/generator/generate.py --module WebGPU
python3 tools/bindings/webgpu_gen.py [--yml webgpu.yml]
python3 tools/bindings/fetch_wgpu_native.py [--platform windows-arm64] [--out DIR] [--force]
```

- The header gives the declarations, the defaults of every struct (its `*_INIT` macros: `length: u64 = WGPU_STRLEN`, a chained struct's `sType`), the flag types (`static const WGPUBufferUsage WGPUBufferUsage_CopyDst`), `WGPU_STRLEN` and `WGPU_DEPTH_CLEAR_VALUE_UNDEFINED` (a NaN). `generate.py` reads all of them with Bindings_Generator.
- `generate.py` reads the header once for each Linux CPU of the stdlib and once for wasm32 (`--target=wasm32-unknown-unknown`, with the x86 `math.h` standing in for the WebAssembly C library, which no pin provides: `webgpu.h` takes only `NAN` from it), and writes the readings as one file with each difference under an `#if` on the CPU. Every struct has asserted sizes and offsets, so a layout that a target reads differently fails to compile.
- Only the browser needs `webgpu.yml`, for what the header does not say: which callback each request delivers to and the order of its arguments (`generated_wasm.jai`), and how JavaScript reads a member (an enum's strings, whether a pointer is an object handle or a struct, which value means "undefined"). Those are the two files `webgpu_gen.py` writes.
- New webgpu-headers revision: update the pins in `sources.json` (`webgpu_headers`: the revision and the hashes of `webgpu.h` and `webgpu.yml`; `wgpu_native`: the tag, the asset hashes and the hash of `Cargo.lock` and the licences built from it), run both generators, then review `OVERRIDES` and `STRUCT_FIXUPS` in `crates/jai-wasm/js/webgpu_host.mjs`. Generated Jai must stay jaifmt-formatted. The pin must be the revision wgpu-native was built from, since webgpu.h is pre-1.0.
- C and JS APIs differ somewhere new: add an `OVERRIDES` entry (whole call) or a `STRUCT_FIXUPS` entry (one dictionary). Do not add generator special cases.
- New wgpu-native release with undefined symbols: add the system library with `link_always` to that platform's file in `stdlib/Extensions/WebGPU/` (`linux.jai`, `macos.jai` or `windows.jai`).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import shared_output_dir
from toolkit.download import fetch
from toolkit.hashing import sha256_bytes, sha256_file
from toolkit.repo import ROOT
from toolkit.upstream import Manifest

OUT_JAI_WASM = ROOT / "stdlib" / "Extensions" / "WebGPU" / "generated_wasm.jai"
OUT_JS = ROOT / "crates" / "jai-wasm" / "js" / "webgpu_bindings.generated.mjs"


# A YAML subset: block mappings and sequences, `|` literal blocks, plain and quoted scalars and
# `[]`. That is all webgpu.yml uses; anything else fails loudly.


class Yaml:
    def __init__(self, text: str):
        self.lines = text.split("\n")
        self.i = 0

    def skip_blank(self):
        while self.i < len(self.lines) and (
            not self.lines[self.i].strip()
            or self.lines[self.i].lstrip().startswith("#")
        ):
            self.i += 1

    def indent(self) -> int:
        self.skip_blank()
        if self.i >= len(self.lines):
            return -1
        line = self.lines[self.i]
        return len(line) - len(line.lstrip(" "))

    def block(self, indent: int):
        if self.indent() != indent:
            raise ValueError(f"line {self.i + 1}: expected indent {indent}")
        if (
            self.lines[self.i].lstrip().startswith("- ")
            or self.lines[self.i].strip() == "-"
        ):
            return self.sequence(indent)
        return self.mapping(indent)

    def sequence(self, indent: int) -> list:
        out = []
        while self.indent() == indent and self.lines[self.i].lstrip().startswith("-"):
            line = self.lines[self.i]
            rest = line[indent + 1 :].lstrip(" ")
            if not rest:
                self.i += 1
                out.append(self.block(self.indent()))
            elif re.match(r"^[A-Za-z_][\w]*:( |$)", rest):
                # `- key: value` opens a mapping whose keys sit where `key` starts.
                inner = len(line) - len(rest)
                self.lines[self.i] = " " * inner + rest
                out.append(self.mapping(inner))
            else:
                self.i += 1
                out.append(scalar(rest))
        return out

    def mapping(self, indent: int) -> dict:
        out = {}
        while self.indent() == indent and not self.lines[self.i].lstrip().startswith(
            "- "
        ):
            line = self.lines[self.i].strip()
            m = re.match(r"^([A-Za-z_][\w]*):(?: (.*))?$", line)
            if not m:
                raise ValueError(f"line {self.i + 1}: not a mapping entry: {line!r}")
            key, rest = m.group(1), (m.group(2) or "").strip()
            self.i += 1
            if rest == "|":
                out[key] = self.literal(indent)
            elif rest == "":
                nxt = self.indent()
                if nxt > indent:
                    out[key] = self.block(nxt)
                elif nxt == indent and self.lines[self.i].lstrip().startswith("- "):
                    out[key] = self.sequence(indent)
                else:
                    out[key] = None
            else:
                # Plain scalars may continue on more deeply indented lines.
                parts = [rest]
                while (
                    self.i < len(self.lines)
                    and self.lines[self.i].strip()
                    and len(self.lines[self.i]) - len(self.lines[self.i].lstrip(" "))
                    > indent
                    and not rest.startswith(('"', "'"))
                ):
                    parts.append(self.lines[self.i].strip())
                    self.i += 1
                out[key] = scalar(" ".join(parts))
        return out

    def literal(self, indent: int) -> str:
        body = []
        while self.i < len(self.lines):
            line = self.lines[self.i]
            if line.strip() and len(line) - len(line.lstrip(" ")) <= indent:
                break
            body.append(line)
            self.i += 1
        while body and not body[-1].strip():
            body.pop()
        cut = min(
            (len(line) - len(line.lstrip(" ")) for line in body if line.strip()),
            default=0,
        )
        return "\n".join(line[cut:] for line in body) + "\n"


def scalar(text: str):
    if text == "[]":
        return []
    if text == "null":
        return None
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "\"'":
        return text[1:-1]
    return text


def parse_yaml(text: str):
    return Yaml(text).block(0)


# Names


def pascal(name: str) -> str:
    out = ""
    for p in name.split("_"):
        # Number groups stay apart: `unorm10_10_10_2` -> `Unorm10_10_10_2`.
        if out and out[-1].isdigit() and p[:1].isdigit():
            out += "_"
        out += p[:1].upper() + p[1:]
    return out


def camel(name: str) -> str:
    first, *rest = name.split("_")
    return first + "".join(p[:1].upper() + p[1:] for p in rest)


def ctype(name: str) -> str:
    return "WGPU" + pascal(name)


def singular(name: str) -> str:
    if name.endswith("ies"):
        return name[:-3] + "y"
    if name.endswith("s"):
        return name[:-1]
    return name


def js_enum_string(enum: str, entry: str) -> str:
    """The WebIDL string of an enum entry (`rgba8_unorm_srgb` -> "rgba8unorm-srgb")."""
    parts = entry.lower().split("_")
    if enum != "texture_format":
        return "-".join(parts)
    # Texture formats join a component group ending in a digit to what follows ("r8unorm",
    # "depth24plus"), except the compressed family prefixes and ASTC block sizes.
    family = re.fullmatch(r"bc\d+h?|etc2|eac|astc", parts[0]) is not None
    out = parts[0]
    for k in range(1, len(parts)):
        prev = parts[k - 1]
        join = (
            prev[-1].isdigit()
            and not re.fullmatch(r"\d+x\d+", prev)
            and not (k == 1 and family)
        )
        out += parts[k] if join else "-" + parts[k]
    return out


# The model

PRIMS = {
    # yml type: (jai type, C type, size, js kind)
    "bool": ("WGPUBool", "WGPUBool", 4, "bool"),
    "uint16": ("u16", "uint16_t", 2, "u16"),
    "uint32": ("u32", "uint32_t", 4, "u32"),
    "uint64": ("u64", "uint64_t", 8, "u64"),
    "int32": ("s32", "int32_t", 4, "i32"),
    "usize": ("Native_Size", "size_t", 0, "usize"),
    "float32": ("float32", "float", 4, "f32"),
    "nullable_float32": ("float32", "float", 4, "f32"),
    "float64_supertype": ("float64", "double", 8, "f64"),
    "c_void": ("void", "void", 0, "ptr"),
}
STRINGS = {
    "string_with_default_empty": "str",
    "nullable_string": "nstr",
    "out_string": "ostr",
}


# The widths of a pointer, and so of `size_t`, that the browser host reads memory for: a wasm32 program's and a
# wasm64 one's. Every other width in a layout is the same in both (a `uint64_t` is 8 bytes aligned to 8).
POINTER_BYTES = (4, 8)


class Spec:
    def __init__(self, doc: dict, pointer: int = 8):
        self.pointer = pointer
        self.doc = doc
        self.constants = {c["name"]: c for c in doc["constants"]}
        self.enums = {e["name"]: e for e in doc["enums"]}
        self.bitflags = {b["name"]: b for b in doc["bitflags"]}
        self.structs = {s["name"]: s for s in doc["structs"]}
        self.callbacks = {c["name"]: c for c in doc["callbacks"]}
        self.objects = {o["name"]: o for o in doc["objects"]}
        self.prefix = int(doc.get("enum_prefix", "0"), 0)
        self.layouts: dict[str, tuple[int, int, list]] = {}

    # Enum and bitflag values -------------------------------------------------

    def enum_values(self, name: str) -> list[tuple[str, int]]:
        out = []
        for i, entry in enumerate(self.enums[name]["entries"]):
            if entry is None:
                continue
            value = int(entry["value"], 0) if "value" in entry else i
            out.append((entry["name"], (self.prefix << 16) | value))
        return out

    # Types -------------------------------------------------------------------

    def fields(
        self, m: dict, args: bool = False
    ) -> list[tuple[str, str, str, int, int]]:
        """(name, jai type, C type, size, align) for one member or argument; arrays give two."""
        t, name, pointer = m["type"], camel(m["name"]), m.get("pointer")
        if t.startswith("array<"):
            inner = t[len("array<") : -1]
            jai, c, _, _ = self.scalar(inner)
            const = " const" if pointer != "mutable" else ""
            count = camel(singular(m["name"])) + "Count"
            return [
                (count, "Native_Size", "size_t", self.pointer, self.pointer),
                (name, f"*{jai}", f"{c}{const} *", self.pointer, self.pointer),
            ]
        jai, c, size, align = self.scalar(t)
        if pointer:
            const = " const" if pointer == "immutable" else ""
            return [(name, f"*{jai}", f"{c}{const} *", self.pointer, self.pointer)]
        return [(name, jai, c, size, align)]

    def scalar(self, t: str) -> tuple[str, str, int, int]:
        p = self.pointer
        if t in PRIMS:
            jai, c, size, _ = PRIMS[t]
            size = size or p  # `size_t`
            return jai, c, size, max(size, 1)
        if t in STRINGS:
            return "WGPUStringView", "WGPUStringView", 2 * p, p
        kind, _, name = t.partition(".")
        if kind == "enum":
            return ctype(name), ctype(name), 4, 4
        if kind == "bitflag":
            return ctype(name), ctype(name), 8, 8
        if kind == "object":
            return ctype(name), ctype(name), p, p
        if kind == "struct":
            size, align, _ = self.layout(name)
            return ctype(name), ctype(name), size, align
        if kind == "callback":
            size, align = self.callback_info(name)
            return ctype(name) + "CallbackInfo", ctype(name) + "CallbackInfo", size, align
        raise ValueError(f"unknown type {t}")

    def callback_info(self, name: str) -> tuple[int, int]:
        """(size, align) of a callback's info struct: `nextInChain`, the mode if it has one, the callback and two
        user data pointers."""
        p = self.pointer
        size = 2 * p if self.callbacks[name]["style"] == "callback_mode" else p
        return size + 3 * p, p

    def struct_fields(self, name: str) -> list[tuple]:
        """(name, jai, C, size, align, member) in order, with the chain header first."""
        s = self.structs[name]
        out = []
        if s["type"] in ("extensible", "extensible_callback_arg"):
            out.append(
                ("nextInChain", "*WGPUChainedStruct", "WGPUChainedStruct *", self.pointer, self.pointer, None)
            )
        elif s["type"] == "extension":
            out.append(("chain", "WGPUChainedStruct", "WGPUChainedStruct", 2 * self.pointer, self.pointer, None))
        elif s["type"] != "standalone":
            raise ValueError(f"struct {name}: unknown kind {s['type']}")
        for m in s.get("members") or []:
            for f in self.fields(m):
                out.append((*f, m))
        return out

    def layout(self, name: str) -> tuple[int, int, list]:
        """C layout on a target with `pointer`-byte pointers: (size, align, [(field, offset)])."""
        if name in self.layouts:
            return self.layouts[name]
        offset, align, placed = 0, 1, []
        for f in self.struct_fields(name):
            size, a = f[3], f[4]
            offset = (offset + a - 1) // a * a
            placed.append((f, offset))
            offset += size
            align = max(align, a)
        size = (offset + align - 1) // align * align
        self.layouts[name] = (size, align, placed)
        return self.layouts[name]

    # Procedures --------------------------------------------------------------

    def functions(self) -> list[dict]:
        """Every exported function: {name, params[(name, jai, C)], ret(jai, C), ...}."""
        out = []
        for f in self.doc["functions"]:
            out.append(self.function("wgpu" + pascal(f["name"]), None, f))
        for s in self.doc["structs"]:
            if s.get("free_members"):
                out.append(
                    {
                        "name": f"wgpu{pascal(s['name'])}FreeMembers",
                        "self": None,
                        "method": None,
                        "params": [
                            (camel(s["name"]), ctype(s["name"]), ctype(s["name"]))
                        ],
                        "ret": ("", "void"),
                        "spec": None,
                        "free": s["name"],
                    }
                )
        for o in self.doc["objects"]:
            this = (camel(o["name"]), ctype(o["name"]), ctype(o["name"]))
            for m in o.get("methods") or []:
                out.append(
                    self.function(
                        f"wgpu{pascal(o['name'])}{pascal(m['name'])}",
                        o["name"],
                        m,
                        this,
                    )
                )
            for ref in ("add_ref", "release"):
                out.append(
                    {
                        "name": f"wgpu{pascal(o['name'])}{pascal(ref)}",
                        "self": o["name"],
                        "method": ref,
                        "params": [this],
                        "ret": ("", "void"),
                        "spec": None,
                    }
                )
        return out

    def function(self, name: str, obj: str | None, f: dict, this=None) -> dict:
        params = [this] if this else []
        for a in f.get("args") or []:
            params += [(n, jai, c) for n, jai, c, _, _ in self.fields(a)]
        if f.get("callback"):
            cb = f["callback"].split(".", 1)[1]
            params.append(
                ("callbackInfo", ctype(cb) + "CallbackInfo", ctype(cb) + "CallbackInfo")
            )
            ret = ("WGPUFuture", "WGPUFuture")
        elif f.get("returns"):
            r = f["returns"]
            ((_, jai, c, _, _),) = self.fields({**r, "name": "r"})
            ret = (jai, c)
        else:
            ret = ("", "void")
        return {
            "name": name,
            "self": obj,
            "method": f["name"],
            "params": params,
            "ret": ret,
            "spec": f,
        }



# The record the host fills for each finished callback: (name, Jai type, size, align) of its members. `Native_Size`
# and the pointers are as wide as the program's pointers; the 64-bit ones are 8 bytes aligned to 8 on both.
def record_members(pointer: int) -> list[tuple[str, str, int, int]]:
    return [
        ("kind", "u32", 4, 4),  # 1-based index of the callback in webgpu.yml
        ("mode", "u32", 4, 4),
        ("future", "u64", 8, 8),
        ("callback", "*void", pointer, pointer),
        ("userdata1", "*void", pointer, pointer),
        ("userdata2", "*void", pointer, pointer),
        ("args", "[4] u64", 32, 8),
        ("message_data", "*u8", pointer, pointer),
        ("message_length", "Native_Size", pointer, pointer),
    ]


def record_layout(pointer: int) -> tuple[int, dict[str, int]]:
    """(size, {member: offset}) of the callback record for `pointer`-byte pointers."""
    offset, align, placed = 0, 1, {}
    for name, _, size, a in record_members(pointer):
        offset = (offset + a - 1) // a * a
        placed[name] = offset
        offset += size
        align = max(align, a)
    return (offset + align - 1) // align * align, placed


def gen_jai_wasm(spec: Spec, rev: str) -> str:
    """Callback dispatch for the browser: the JS host queues finished callbacks, Jai calls them."""
    o = []
    w = o.append
    w(
        f"// Generated by tools/bindings/webgpu_gen.py from webgpu-native/webgpu-headers {rev}. Do not edit."
    )
    w("")
    w("#scope_module")
    w("")
    w("// Filled by the host, which writes it at the offsets of the program's pointer width (`RECORD` in")
    w("// webgpu_bindings.generated.mjs); see `pollRecord` in webgpu_host.mjs.")
    w("Webgpu_Callback_Record :: struct {")
    for name, jai, _, _ in record_members(8):
        w(f"    {name}: {jai};")
    w("}")
    w("")
    for i, pointer in enumerate(sorted(POINTER_BYTES)):
        size, offsets = record_layout(pointer)
        w(("#if ARCHITECTURE == .WASM32 {" if pointer == 4 else "#if ARCHITECTURE != .WASM32 {"))
        w(f"    #assert(size_of(Webgpu_Callback_Record) == {size});")
        for name, offset in offsets.items():
            w(f'    #assert(offset_of(Webgpu_Callback_Record, "{name}") == {offset});')
        w("}")
        w("")
    w("#scope_export")
    w("")
    w("// Calls the callback of one finished request the host queued, with the arguments it recorded.")
    w("// [wgpuInstanceProcessEvents] and [wgpuInstanceWaitAny] reach it; programs do not call it.")
    w("webgpu_dispatch_record :: (r: *Webgpu_Callback_Record) {")
    w("    message := WGPUStringView.{ r.message_data, r.message_length };")
    w("    if r.kind == {")
    for i, (name, cb) in enumerate(spec.callbacks.items(), 1):
        w(f"        case {i}; // {name}")
        w(f"            callback := cast({ctype(name)}Callback) r.callback;")
        args, slot = [], 0
        for a in cb.get("args") or []:
            t = a["type"]
            if t in STRINGS:
                args.append("message")
                continue
            ((_, jai, _, _, _),) = spec.fields(a)
            if a.get("pointer"):
                args.append(
                    f"cast({jai}) *r.args[{slot}]"
                    if t.startswith("object.")
                    else f"cast({jai}) r.args[{slot}]"
                )
            else:
                args.append(f"cast({jai}) r.args[{slot}]")
            slot += 1
        args += ["r.userdata1", "r.userdata2"]
        w(f"            callback({', '.join(args)});")
    w("    }")
    w("}")
    return "\n".join(o) + "\n"


# JavaScript output: layouts and call descriptors for the browser host


def js_kind(spec: Spec, t: str, pointer: str | None):
    if t in STRINGS:
        return STRINGS[t]
    if t in PRIMS:
        return "ptr" if t == "c_void" else PRIMS[t][3]
    kind, _, name = t.partition(".")
    if kind == "enum":
        return ["enum", pascal(name)]
    if kind == "bitflag":
        return "flags"
    if kind == "object":
        return ["objptr", pascal(name)] if pointer else ["obj", pascal(name)]
    if kind == "struct":
        return ["ptr", pascal(name)] if pointer else ["struct", pascal(name)]
    if kind == "callback":
        return ["callback", pascal(name)]
    raise ValueError(t)


def sentinel(spec: Spec, m: dict):
    """The value that means `undefined` in JS (the member is left out)."""
    d = str(m.get("default"))
    if d.startswith("constant."):
        c = d.split(".", 1)[1]
        if c.endswith("_undefined") or c == "whole_size":
            v = spec.constants[c]["value"]
            return {
                "uint32_max": 0xFFFFFFFF,
                "uint64_max": "max64",
                "usize_max": "maxsize",
                "nan": "nan",
            }[v]
    return None


def struct_tables(spec: Spec) -> dict:
    structs = {}
    for name, s in spec.structs.items():
        size, _, placed = spec.layout(name)
        members = []
        by_name = {f[0]: off for f, off in placed}
        for (fname, _, _, _, _, m), off in placed:
            if m is None:
                if fname == "nextInChain":
                    members.append(["", off, "chain"])
                continue
            if fname != camel(m["name"]):
                continue  # array counts are read with their arrays
            t = m["type"]
            if t.startswith("array<"):
                inner = t[len("array<") : -1]
                count_off = by_name[camel(singular(m["name"])) + "Count"]
                members.append(
                    [fname, off, ["array", js_kind(spec, inner, None), count_off]]
                )
                continue
            entry = [fname, off, js_kind(spec, t, m.get("pointer"))]
            sv = sentinel(spec, m)
            if sv is not None:
                entry.append(sv)
            members.append(entry)
        info = {"size": size, "members": members}
        if s["type"] == "extension":
            info["sType"] = dict(spec.enum_values("s_type"))[name]
        structs[pascal(name)] = info
    return structs


def gen_js(spec: Spec, rev: str, digest: str) -> str:
    enums = {}
    for name in spec.enums:
        table = {}
        for entry, value in spec.enum_values(name):
            if entry == "undefined":
                continue
            if entry == "binding_not_used":
                table[value] = {"omitParent": True}
            elif name == "optional_bool":
                table[value] = entry == "true"
            else:
                table[value] = js_enum_string(name, entry)
        enums[pascal(name)] = table
    structs = {str(pointer): struct_tables(Spec(spec.doc, pointer)) for pointer in POINTER_BYTES}
    records = {}
    for pointer in POINTER_BYTES:
        size, offsets = record_layout(pointer)
        records[str(pointer)] = {"size": size, **offsets}
    callbacks = {}
    for i, (name, cb) in enumerate(spec.callbacks.items(), 1):
        callbacks[pascal(name)] = {
            "id": i,
            "mode": cb["style"] == "callback_mode",
            "args": [
                js_kind(spec, a["type"], a.get("pointer")) for a in cb.get("args") or []
            ],
        }
    functions = {}
    for f in spec.functions():
        d = {}
        if f["self"]:
            d["self"] = pascal(f["self"])
        if f["method"]:
            d["method"] = camel(f["method"])
        if f.get("free"):
            d["free"] = pascal(f["free"])
        args = []
        fs = f["spec"]
        undef = {}
        for a in (fs.get("args") or []) if fs else []:
            t = a["type"]
            sv = sentinel(spec, a)
            if sv is not None:
                undef[len(args)] = sv
            if t.startswith("array<"):
                args.append(["array", js_kind(spec, t[len("array<") : -1], None)])
            else:
                args.append(js_kind(spec, t, a.get("pointer")))
        if f.get("free"):
            args.append(["struct", pascal(f["free"])])
        d["args"] = args
        if undef:
            d["undef"] = undef
        if fs and fs.get("callback"):
            d["callback"] = pascal(fs["callback"].split(".", 1)[1])
        elif fs and fs.get("returns"):
            d["ret"] = js_kind(
                spec, fs["returns"]["type"], fs["returns"].get("pointer")
            )
        functions[f["name"]] = d
    out = [
        f"// Generated by tools/bindings/webgpu_gen.py from webgpu-native/webgpu-headers {rev}",
        f"// (webgpu.yml sha256 {digest}). Do not edit; see docs/extensions/webgpu.md.",
        "// STRUCTS and RECORD hold a layout for each pointer width of the program (\"4\" or \"8\" bytes).",
        "// Struct members: [jsName, offset, kind, sentinel?]. Function args are in C order; arrays",
        "// take two slots (count, pointer), by-value structs a pointer, and a callback-taking function",
        "// gets its callback info pointer and the WGPUFuture result pointer last.",
        f"export const REVISION = {json.dumps(rev)};",
        f"export const ENUMS = {json.dumps(enums, separators=(',', ':'))};",
        f"export const STRUCTS = {json.dumps(structs, separators=(',', ':'))};",
        f"export const RECORD = {json.dumps(records, separators=(',', ':'))};",
        f"export const CALLBACKS = {json.dumps(callbacks, separators=(',', ':'))};",
        f"export const FUNCTIONS = {json.dumps(functions, separators=(',', ':'))};",
    ]
    text = "\n".join(out) + "\n"
    # One entry per line keeps diffs between header revisions readable.
    return re.sub(r'(?<=[{,])("(?:[A-Za-z0-9]+|wgpu[A-Za-z0-9]+)":\{)', r"\n  \1", text)


def load_yml(path: str | None) -> tuple[str, str, str]:
    pin = Manifest().pin("webgpu_headers")
    rev, digest = pin["revision"], pin["files"]["webgpu.yml"]
    if path:
        data = Path(path).read_bytes()
    else:
        cache = shared_output_dir("webgpu", rev, "webgpu.yml")
        if cache.exists() and sha256_file(cache) == digest:
            data = cache.read_bytes()
        else:
            url = f"https://raw.githubusercontent.com/{pin['repository']}/{rev}/webgpu.yml"
            data = fetch(url, timeout=60)
            cache.parent.mkdir(parents=True, exist_ok=True)
            cache.write_bytes(data)
    actual = sha256_bytes(data)
    if actual != digest:
        sys.exit(
            f"webgpu.yml: sha256 {actual}, expected {digest} (tools/bindings/sources.json)"
        )
    return data.decode(), rev, digest


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--yml", help="a local copy of the pinned webgpu.yml")
    args = ap.parse_args()
    text, rev, digest = load_yml(args.yml)
    spec = Spec(parse_yaml(text))
    OUT_JAI_WASM.write_text(gen_jai_wasm(spec, rev), encoding="utf-8")
    OUT_JS.write_text(gen_js(spec, rev, digest), encoding="utf-8")
    for p in (OUT_JAI_WASM, OUT_JS):
        print(f"wrote {p.relative_to(ROOT)} ({len(p.read_text(encoding="utf-8").splitlines())} lines)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
