# Ours: the generated declarations import only the parts of the Windows API they use.
import unittest

import windows_imports
from toolkit.repo import ROOT

OWNERS = {"HANDLE": "types", "HRESULT": "types", "CloseHandle": "kernel", "IUnknown": "com", "GUID": "com"}


class NarrowImports(unittest.TestCase):
    def test_a_file_imports_the_parts_that_declare_what_it_names(self):
        text = '#scope_file\n\n#import "Windows";\n\n#scope_export\n\nf :: (h: HANDLE) -> HRESULT #foreign x;\nCloseHandle(h);\n'
        narrowed = windows_imports.narrow(text, OWNERS)
        self.assertIn('#import "internal/bindings/windows-api/types";\n#import "internal/bindings/windows-api/kernel";\n', narrowed)
        self.assertNotIn('#import "Windows"', narrowed)

    def test_an_import_inside_a_block_keeps_its_indent(self):
        text = '#if OS == .WINDOWS {\n    #import "internal/bindings/windows-api";\n}\nf :: (g: *GUID) {}\n'
        self.assertEqual(
            windows_imports.narrow(text, OWNERS),
            '#if OS == .WINDOWS {\n    #import "internal/bindings/windows-api/com";\n}\nf :: (g: *GUID) {}\n',
        )

    def test_names_in_comments_and_strings_do_not_count(self):
        text = '#import "Windows";\n// HANDLE\nname :: "CloseHandle";\n'
        self.assertEqual(windows_imports.narrow(text, OWNERS), '// HANDLE\nname :: "CloseHandle";\n')

    def test_a_name_the_file_declares_is_not_imported(self):
        text = '#import "Windows";\nHANDLE :: *void;\nf :: (h: HANDLE) {}\n'
        self.assertEqual(windows_imports.narrow(text, OWNERS), 'HANDLE :: *void;\nf :: (h: HANDLE) {}\n')

    def test_a_file_without_the_import_is_unchanged(self):
        text = "f :: (h: HANDLE) {}\n"
        self.assertEqual(windows_imports.narrow(text, OWNERS), text)


class GeneratedFiles(unittest.TestCase):
    def test_no_generated_file_imports_the_whole_windows_api(self):
        owners = windows_imports.owners()
        stale = []
        for file in (ROOT / "stdlib").rglob("*.jai"):
            if "tests" in file.relative_to(ROOT / "stdlib").parts or "internal/bindings/windows-api" in file.as_posix():
                continue
            text = file.read_text(encoding="utf-8")
            if "Regenerate with tools/bindings/generator/generate.py" in text and windows_imports.narrow(text, owners) != text:
                stale.append(str(file.relative_to(ROOT)))
        self.assertEqual(stale, [])


if __name__ == "__main__":
    unittest.main()
