import importlib.util
import json
import re
from pathlib import Path
import unittest

from toolkit.repo import ROOT

spec = importlib.util.spec_from_file_location(
    "webgpu_gen", Path(__file__).with_name("webgpu_gen.py")
)
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)

YAML = """\
name: webgpu
enum_prefix: 0x0000
doc: |
  First line.

  After a blank line.
constants:
  - name: whole_size
    value: uint64_max
typedefs: []
enums:
  - name: texture_dimension
    doc: Plain scalar
      continued here.
    entries:
      - null
      - name: 1D
      - name: "2D"
"""


BINDINGS = (ROOT / "stdlib/Extensions/WebGPU/generated.jai").read_text(encoding="utf-8")
WASM_BINDINGS = (ROOT / "stdlib/Extensions/WebGPU/generated_wasm.jai").read_text(encoding="utf-8")
HOST_TABLES = (ROOT / "crates/jai-wasm/js/webgpu_bindings.generated.mjs").read_text(encoding="utf-8")

# What the compiler constants are for the targets the browser host reads memory of, by pointer width.
TARGETS = {
    "4": {"ARCHITECTURE": "WASM32"},
    "8": {"ARCHITECTURE": "X64", "CPU": "X64"},
}


def holds(condition: str, facts: dict) -> bool:
    return any(
        (facts.get(name) == value) == (operator == "==")
        for name, operator, value in re.findall(r"(\w+) (==|!=) \.(\w+)", condition)
    )


def layout_asserts(text: str, facts: dict) -> dict:
    """The `#assert`ed sizes and offsets of `text` that hold for a target: {(struct, member or None): number}.

    The conditions of the generated files are chains of `#if` at the top level, which no declaration nests in.
    """
    found, chain, taken, active = {}, False, False, True
    for line in text.splitlines():
        opened = re.match(r"(\} else )?#if (.*) \{$", line)
        if opened:
            chain = True
            taken = taken and bool(opened[1])
            active = not taken and holds(opened[2], facts)
            taken = taken or active
            continue
        if chain and line == "} else {":
            active = not taken
            continue
        if chain and line == "}":
            chain, taken, active = False, False, True
            continue
        if not active:
            continue
        m = re.match(r"\s*#assert\((size_of|offset_of)\((\w+)(?:, \"(\w+)\")?\) == (\d+)\);$", line)
        if m:
            found[(m[2], m[3])] = int(m[4])
    return found


class WebGPULayoutTests(unittest.TestCase):
    """The browser host's tables are written from the C layout, which `generated.jai` asserts for each pointer width."""

    def tables(self) -> dict:
        text = HOST_TABLES.split("export const STRUCTS = ", 1)[1].split(";\nexport const RECORD", 1)[0]
        return json.loads(text)

    def test_struct_layouts_are_what_the_headers_assert(self):
        for width, facts in TARGETS.items():
            asserted = layout_asserts(BINDINGS, facts)
            self.assertTrue(asserted, width)
            for name, info in self.tables()[width].items():
                struct = "WGPU" + name
                self.assertEqual(info["size"], asserted[(struct, None)], f"size of {struct}, {width}-byte pointers")
                for key, offset, kind, *_ in info["members"]:
                    member = key or ("chain" if "sType" in info else "nextInChain")
                    self.assertEqual(offset, asserted[(struct, member)], f"{struct}.{member}, {width}-byte pointers")
                    if kind[0] == "array":
                        count = gen.camel(gen.singular(gen_snake(key))) + "Count"
                        self.assertEqual(kind[2], asserted[(struct, count)], f"{struct}.{count}, {width}-byte pointers")

    def test_callback_record_layout_is_what_the_module_asserts(self):
        records = json.loads(HOST_TABLES.split("export const RECORD = ", 1)[1].split(";\n", 1)[0])
        for width, facts in TARGETS.items():
            asserted = layout_asserts(WASM_BINDINGS, facts)
            record = "Webgpu_Callback_Record"
            for key, value in records[width].items():
                expected = asserted[(record, None if key == "size" else key)]
                self.assertEqual(value, expected, f"{key}, {width}-byte pointers")


def gen_snake(camel: str) -> str:
    """`requiredFeatures` as the `required_features` of webgpu.yml."""
    return re.sub(r"([A-Z])", lambda m: "_" + m[1].lower(), camel)


class WebGPUGenTests(unittest.TestCase):
    def test_yaml_subset(self):
        doc = gen.parse_yaml(YAML)
        self.assertEqual(doc["doc"], "First line.\n\nAfter a blank line.\n")
        self.assertEqual(doc["typedefs"], [])
        enum = doc["enums"][0]
        self.assertEqual(enum["doc"], "Plain scalar continued here.")
        self.assertEqual(enum["entries"], [None, {"name": "1D"}, {"name": "2D"}])

    def test_names(self):
        self.assertEqual(
            gen.pascal("request_adapter_WebXR_options"), "RequestAdapterWebXROptions"
        )
        self.assertEqual(gen.pascal("unorm10_10_10_2"), "Unorm10_10_10_2")
        self.assertEqual(gen.camel("vendor_ID"), "vendorID")
        self.assertEqual(gen.singular("entries"), "entry")

    def test_webidl_enum_strings(self):
        cases = {
            "RGBA8_unorm_srgb": "rgba8unorm-srgb",
            "depth24_plus_stencil8": "depth24plus-stencil8",
            "BC1_RGBA_unorm": "bc1-rgba-unorm",
            "ASTC_10x10_unorm_srgb": "astc-10x10-unorm-srgb",
            "etc2_RGB8A1_unorm": "etc2-rgb8a1unorm",
            "RGB9E5_ufloat": "rgb9e5ufloat",
        }
        for entry, js in cases.items():
            self.assertEqual(gen.js_enum_string("texture_format", entry), js)
        self.assertEqual(
            gen.js_enum_string("vertex_format", "unorm10_10_10_2"), "unorm10-10-10-2"
        )
        self.assertEqual(
            gen.js_enum_string("texture_view_dimension", "2D_array"), "2d-array"
        )


if __name__ == "__main__":
    unittest.main()
