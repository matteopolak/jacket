# Ours: Direct3D 12 methods that return a struct are declared as returning it, not through a trailing pointer.
import re
import unittest
from pathlib import Path

import generate
from toolkit.repo import ROOT

DECLARATIONS = (ROOT / "stdlib/d3d12/declarations.jai").read_text(encoding="utf-8")


class StructReturningMethods(unittest.TestCase):
    def test_the_module_is_read_in_the_by_value_form(self):
        self.assertIn("d3d12", generate.BY_VALUE_RETURNS)
        arguments = generate.by_value_returns(["--target=x86_64-w64-mingw32"])
        header = Path(arguments[arguments.index("-include") + 1])
        self.assertTrue(header.is_file())
        self.assertIn("#undef WIDL_EXPLICIT_AGGREGATE_RETURNS", header.read_text(encoding="utf-8"))

    def test_no_method_takes_a_result_pointer(self):
        self.assertNotIn("__ret", DECLARATIONS)

    def test_a_descriptor_handle_comes_back_as_a_value(self):
        self.assertIn(
            "GetCPUDescriptorHandleForHeapStart: #type (this: *ID3D12DescriptorHeap) -> D3D12_CPU_DESCRIPTOR_HANDLE #cpp_method;",
            DECLARATIONS,
        )
        self.assertIn(
            "ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart :: inline (this: *ID3D12DescriptorHeap) -> D3D12_CPU_DESCRIPTOR_HANDLE {",
            DECLARATIONS,
        )

    def test_every_struct_result_is_a_cpp_method_that_returns_the_struct(self):
        results = re.findall(r"(?m)^    (\w+): #type \(this: [^)]*\) -> (D3D12_\w+_DESC|D3D12_\w+_HANDLE|D3D12_\w+_INFO|D3D12_HEAP_PROPERTIES|LUID) #cpp_method;", DECLARATIONS)
        self.assertGreaterEqual(len(results), 10)
        self.assertIn(("GetDesc", "D3D12_RESOURCE_DESC"), results)
        self.assertIn(("GetResourceAllocationInfo", "D3D12_RESOURCE_ALLOCATION_INFO"), results)
        self.assertIn(("GetAdapterLuid", "LUID"), results)

    def test_the_shader_mapping_macros_are_procedures_and_the_default_stays_a_constant(self):
        self.assertIn("D3D12_ENCODE_SHADER_4_COMPONENT_MAPPING :: inline (x: s32, y: s32, z: s32, w: s32) -> u32 {", DECLARATIONS)
        self.assertIn("D3D12_DECODE_SHADER_4_COMPONENT_MAPPING :: inline (i: s32, mapping: u32) -> D3D12_SHADER_COMPONENT_MAPPING {", DECLARATIONS)
        self.assertIn("D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING :: 5768;", DECLARATIONS)

    def test_the_filter_macros_that_name_enumerators_are_procedures(self):
        for name in ("D3D12_ENCODE_ANISOTROPIC_FILTER", "D3D12_DECODE_IS_ANISOTROPIC_FILTER", "D3D12_DECODE_IS_COMPARISON_FILTER"):
            self.assertIn(f"{name} :: inline (", DECLARATIONS)
