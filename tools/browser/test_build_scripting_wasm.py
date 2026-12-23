"""Check configured wasm artifact discovery and staging with authored inert bytes."""

import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import build_scripting_wasm as wasm
from toolkit.hashing import sha256_file
from toolkit.repo import ROOT


class ScriptingWasmBuildTests(unittest.TestCase):
    def test_release_module_loses_only_its_name_section(self):
        header = b"\x00asm\x01\x00\x00\x00"
        code = b"\x0a\x03abc"
        names = b"\x00\x05\x04name"
        producers = b"\x00\x0a\x09producers"
        self.assertEqual(wasm.without_names(header + code + names + producers), header + code + producers)
        self.assertEqual(wasm.without_names(header + code), header + code)
        with self.assertRaises(ValueError):
            wasm.without_names(b"not wasm")
        with self.assertRaises(ValueError):
            wasm.without_names(header + b"\x0a\x09ab")

    def test_raymarch_bundle_contains_shared_scene(self):
        root = ROOT
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary)
            files, _ = wasm.stage_example(root / "examples/raymarch-gpu", output,
                                          "raymarch-gpu", "main.jai")
            self.assertIn("scene.jai", files)
            self.assertEqual((output / "raymarch-gpu/scene.jai").read_bytes(),
                             (root / "examples/raymarch-gpu/scene.jai").read_bytes())

    def test_metadata_target_drives_build_staging_and_receipt(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            root = base / "source"
            root.mkdir()
            target = base / "external-apfs/cache"
            compiled = target / "wasm32-unknown-unknown/release/jai_wasm.wasm"
            compiled.parent.mkdir(parents=True)
            compiled.write_bytes(b"\x00asm\x01\x00\x00\x00")
            glue = root / "crates/jai-wasm/js"
            glue.mkdir(parents=True)
            (glue / "engine.mjs").write_text("// authored inert staging fixture\n", encoding="utf-8")
            (glue / "webgpu_host.mjs").write_text("// own WebGPU host fixture\n", encoding="utf-8")
            (glue / "webgpu_bindings.generated.mjs").write_text(
                "// own bindings fixture\n", encoding="utf-8"
            )
            (glue / "canvas_input.mjs").write_text("// own canvas input fixture\n", encoding="utf-8")
            (glue / "audio_host.mjs").write_text("// own audio host fixture\n", encoding="utf-8")
            (glue / "websocket_host.mjs").write_text("// own WebSocket host fixture\n", encoding="utf-8")
            (glue / "README.md").write_text("own bundle readme fixture\n", encoding="utf-8")
            (glue / "unrelated.mjs").write_text("not part of the bundle\n", encoding="utf-8")
            driver = root / "jaifmt/playground.jai"
            driver.parent.mkdir(parents=True)
            driver.write_text("// own formatter driver fixture\n", encoding="utf-8")
            example = root / "examples/walk"
            (example / "part").mkdir(parents=True)
            (example / "main.jai").write_text('#load "part/one.jai";\n', encoding="utf-8")
            (example / "part/one.jai").write_text("// own nested example fixture\n", encoding="utf-8")
            (example / ".hidden").write_text("editor state, not shipped\n", encoding="utf-8")
            (root / "examples/jacket.toml").write_text("[format]\nindent-width = 2\n", encoding="utf-8")
            (root / "tests/corpus").mkdir(parents=True)
            (root / "tests/corpus/examples.json").write_text(
                json.dumps(
                    {
                        "cases": [
                            {
                                "id": "walk",
                                "bundle": True,
                                "directory": "examples/walk",
                                "main": "main.jai",
                                "title": "Walk",
                                "summary": "Loads a nested file.",
                            },
                            {
                                "id": "native-only",
                                "directory": "examples/walk",
                                "main": "main.jai",
                            },
                        ]
                    }
                ), encoding="utf-8"
            )
            prefix = ["/own/rustup", "run", "nightly-2026-08-29", "cargo"]
            with (
                patch.object(wasm, "ROOT", root),
                patch.dict(
                    os.environ, {"JACKET_OUTPUT_DIR": str(root / "target")}, clear=True
                ),
                patch.object(wasm, "pinned_cargo_command", return_value=prefix),
                patch.object(
                    wasm.subprocess,
                    "check_output",
                    return_value=json.dumps({"target_directory": str(target)}),
                ) as metadata,
                patch.object(wasm.subprocess, "run") as build,
                patch.object(
                    wasm.shutil,
                    "disk_usage",
                    return_value=SimpleNamespace(free=8 * 1024**3),
                ),
                patch("sys.argv", ["build_scripting_wasm.py", "--release"]),
                patch("builtins.print"),
            ):
                wasm.main()
            command = build.call_args_list[0].args[0]
            self.assertEqual(command[: len(prefix)], prefix)
            notices = build.call_args_list[1].args[0]
            self.assertIn("rust_notices.py", notices[1])
            self.assertEqual(notices[-1], str(root / "target/scripting-runtime/THIRD_PARTY_RUST.txt"))
            self.assertEqual(command[command.index("--target-dir") + 1], str(target))
            self.assertEqual(
                build.call_args_list[0].kwargs["env"]["CARGO_TARGET_DIR"], str(target)
            )
            self.assertIn("--offline", command)
            self.assertIn("--locked", command)
            self.assertEqual(metadata.call_args.args[0][: len(prefix)], prefix)
            output = root / "target/scripting-runtime"
            self.assertEqual(
                (output / "jai_wasm.wasm").read_bytes(), compiled.read_bytes()
            )
            receipt = json.loads((output / "build-metadata.json").read_text(encoding="utf-8"))
            self.assertEqual(receipt["target_directory"]["path"], str(target))
            self.assertEqual(receipt["wasm_build_path"], str(compiled))
            self.assertEqual(receipt["wasm_sha256"], sha256_file(compiled))
            self.assertFalse((root / "target/wasm32-unknown-unknown").exists())
            self.assertEqual(
                sorted(path.name for path in output.iterdir()),
                [
                    "README.md",
                    "audio_host.mjs",
                    "build-metadata.json",
                    "canvas_input.mjs",
                    "engine.mjs",
                    "examples.json",
                    "jai_wasm.wasm",
                    "jaifmt-playground.jai",
                    "walk",
                    "webgpu_bindings.generated.mjs",
                    "webgpu_host.mjs",
                    "websocket_host.mjs",
                ],
            )
            self.assertEqual(
                (output / "jaifmt-playground.jai").read_text(encoding="utf-8"),
                "// own formatter driver fixture\n",
            )
            # Bundled examples are copied as a tree (without dotfiles) and indexed.
            self.assertEqual(
                json.loads((output / "examples.json").read_text(encoding="utf-8")),
                {
                    "schema_version": 2,
                    "examples": [
                        {
                            "name": "walk",
                            "title": "Walk",
                            "summary": "Loads a nested file.",
                            "main": "main.jai",
                            "files": ["main.jai", "jacket.toml", "part/one.jai"],
                            "assets": [],
                        }
                    ],
                },
            )
            self.assertEqual(
                (output / "walk/jacket.toml").read_text(encoding="utf-8"), "[format]\nindent-width = 2\n"
            )
            self.assertEqual(
                (output / "walk/part/one.jai").read_text(encoding="utf-8"),
                "// own nested example fixture\n",
            )
            self.assertFalse((output / "walk/.hidden").exists())

    def test_example_assets_are_listed_apart_and_capped(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            source = base / "example"
            (source / "assets").mkdir(parents=True)
            (source / "main.jai").write_text("main :: () {}\n", encoding="utf-8")
            (source / "assets/texture.png").write_bytes(b"\x89PNG")
            output = base / "out"
            output.mkdir()
            files, assets = wasm.stage_example(source, output, "example", "main.jai")
            self.assertEqual(files, ["main.jai"])
            self.assertEqual(assets, ["assets/texture.png"])
            self.assertEqual((output / "example/assets/texture.png").read_bytes(), b"\x89PNG")

            (source / "assets/notes.txt").write_text("not an asset type", encoding="utf-8")
            with self.assertRaises(SystemExit):
                wasm.stage_example(source, output, "example", "main.jai")
            (source / "assets/notes.txt").unlink()
            (source / "assets/huge.png").write_bytes(bytes(wasm.MAX_ASSET_BYTES + 1))
            with self.assertRaises(SystemExit):
                wasm.stage_example(source, output, "example", "main.jai")

    def test_separate_build_volume_floor_refuses_build(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve() / "source"
            root.mkdir()
            target = Path(temporary).resolve() / "external-target"
            target.mkdir()
            with (
                patch.object(wasm, "ROOT", root),
                patch.dict(os.environ, {"CARGO_TARGET_DIR": str(target)}),
                patch.object(wasm, "pinned_cargo_command", return_value=["own-cargo"]),
                patch.object(
                    wasm.shutil,
                    "disk_usage",
                    side_effect=lambda path: SimpleNamespace(
                        free=1 if path == target else 8 * 1024**3
                    ),
                ),
                patch.object(wasm.subprocess, "run") as build,
                patch("sys.argv", ["build_scripting_wasm.py"]),
            ):
                with self.assertRaisesRegex(SystemExit, "each used volume"):
                    wasm.main()
                build.assert_not_called()

    def test_jaifmt_wasm_is_compiled_by_the_given_native_jaic(self):
        command = wasm.jaifmt_wasm_command(
            Path("/own/jaic"), Path("/src"), Path("/out/jaifmt.wasm")
        )
        self.assertEqual(command[:2], ["/own/jaic", "/src/jaifmt/wasm.jai"])
        self.assertEqual(command[command.index("-os") + 1], "wasm")
        self.assertEqual(command[command.index("-exe") + 1], "/out/jaifmt.wasm")
        self.assertIn("-O2", command)

    def test_explicit_external_target_is_in_the_pinned_build_command(self):
        prefix = ["own-rustup", "run", "nightly-2026-08-29", "cargo"]
        command = wasm.build_command(
            prefix, Path("/build/target"), False
        )
        self.assertEqual(
            command[command.index("--target-dir") + 1],
            "/build/target",
        )
        self.assertNotIn("--release", command)
