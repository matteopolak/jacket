#!/usr/bin/env python3
"""Pin recent upstream Jai sources as inert compatibility input, never run them."""

from __future__ import annotations
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import hashlib
import json
import os
import re
import shutil
import stat
from pathlib import Path, PurePosixPath
import subprocess
import sys
import threading
import time

from corpus import upstream_manifest
from repo_output import main_checkout, mark_upstream_standalone, shared_output_dir, upstream_root
from sources import exclusions
from toolkit.repo import ROOT

REPOSITORIES = (
    "focus-editor/focus",
    "Ivo-Balbaert/The_Way_to_Jai",
    "SogoCZE/Jails",
    "rluba/jaison",
    "ostef/Vk-Engine",
    "roeyb1/sgpu",
    "bqwstt/cutengine",
    # Smoke-test set: the language:Jai repositories with 20+ stars pushed since 2026-05-05
    # (docs/maintainers/tools/upstream-corpus.md explains how to refresh it). abhiramasonny/jaithon
    # matched too but is its own language that happens to use the .jai extension.
    "danieltan1517/chess-jai",
    "gabrielmfern/forbear",
    "rexim/rexim.github.io",
    "kooparse/ui_builder",
    "DavidColson/Photon",
    "kujukuju/KodaJai",
    "UnNabbo/no_api",
    "ahmedqarmout2/raylib-jai",
    "DemonKingSwarn/josh",
)
# Libraries the projects above import from git submodules: pinned like the
# projects but exempt from the recency cutoff.
DEPENDENCIES = (
    "SogoCZE/jai_parser",
    "ostef/Linalg",
    "ostef/Jolt-Jai",
    "ostef/JoltC",
    "wolfpld/tracy",
    "OrangeLightning219/jai_parser",
    # Modules KodaJai imports by name (no submodules or manifest: the newest commits).
    "kujukuju/JaiMath",
    "kujukuju/JaiGLFW",
    "kujukuju/KodaPhysics",
    "kujukuju/KodaSerializer",
    "kujukuju/JaiWasmGL",
    "kujukuju/JaiParallel",
    "kujukuju/JaiBoundingTree",
    "kujukuju/FixedStringJai",
    "kujukuju/ContiguousJsonJai",
    "kujukuju/BlockAllocatorJai",
    "kujukuju/lz4_static",
    "kujukuju/JaiSerializer",
    # Modules other pinned projects import by name.
    "WeirdBirds/Jay_Utils",
    "WeirdBirds/Jay_Core",
    "WeirdBirds/Jay_Logger",
    "jatinchowdhury18/clap-jai",
    "jatinchowdhury18/clap-jai-plugin-base",
    # Submodules of pinned projects, at the commit the consumer records.
    "tonadr1022/jai-sdl3",
    "tonadr1022/jai-box2d",
    "mattiebw/slang-jai",
    "4iwen/jassimp",
    "4iwen/jai-imgui",
    "4iwen/toml-jai",
    "kevinw/sgpu",
    "kevinw/Jai-Shader-Transpiler",
    "kevinw/jai-tracy",
    "tsoding/twitch_irc",
    "uncrumpled2/jai-toml-c",
    "WeirdBirds/tracy",
    "WeirdBirds/sgpu",
    "overlord-systems/jai-sdl3",
)
# Metaprogramming libraries that exercise the Compiler module's node API (typed
# compiler_get_nodes, compiler_get_code, TYPECHECKED bodies). Few change often, so they
# are exempt from the recency cutoff too.
LIBRARIES = (
    "sjorsdonkers/match-jai",
    "sjorsdonkers/yield-jai",
    "GufNZ/JaiModules-AST_Utils",
    "PixelRifts/Jai-Shader-Transpiler",
    "Stuart-Mouse/jai-utils",
    "n00bmind/unotest",
    # rluba's library family (jaison is a project above); several import each other.
    "rluba/jai-tracy",
    "rluba/jai-redis",
    "rluba/uniform",
    "rluba/cluster",
    "rluba/jai-csv",
    "rluba/jai-postgres",
    "rluba/stubborn",
    "rluba/hyperserve",
    "rluba/wait_group",
    "rluba/jai-date",
    # Libraries with their own test suites or self-checking examples: sweep cases check their
    # results (docs/maintainers/tools/upstream-corpus.md, "Recorded outputs").
    "sjorsdonkers/toml-jai",
    "OrangeLightning219/jai-format",
    "segcore/jai-protobuf",
    "n00bmind/reflector",
    "smari/jai-xml",
)
# Every language:Jai repository with at least STAR_THRESHOLD stars as of 2026-10-20, regardless of
# when it last changed (`gh search repos --language=Jai --stars=">=5"`), plus the code-search finds
# (`extension:jai` queries) whose language GitHub misreports or leaves empty. Exempt from the
# recency cutoff like LIBRARIES, but unreviewed: run tools/corpus/scan_upstream.py and read its
# high-risk findings before a repository is listed here, only text sources are taken (see
# `is_forbidden_file`), vendored copies of base-library modules are left out
# (`vendored_base_module`), and the cases of these repositories carry `"review": "pending"`
# in corpus/upstreams.json (docs/maintainers/tools/upstream-corpus.md, "Review gate").
STAR_THRESHOLD = 5
STAR_REPOSITORIES = (
    "valignatev/hitboxer",
    "rezich/Enumerated_Array",
    "charlesastaylor/jai-raddebugger",
    "onelivesleft/jai-string",
    "nick-celestin-zizic/joogle",
    "isaplane/sdl3-jai",
    "seg4lt/zed-jai",
    "asmvik/spaced",
    "mimhufford/AdventOfCode",
    "666rayen999/rjyv",
    "ostef/OhMyGUI",
    "roeyb1/jai-wavefront",
    "Breush/lava-jai",
    "dbechrd/jai-yojimbo",
    "filippocrocchini/Glyph_Cache",
    "isomorphic-tech/fuzzy-match-jai",
    "yasinkaraaslan/Gaco",
    "ostef/Jai-Win32",
    "bugulo/jai-glfw",
    "kujukuju/JaiSteamworks",
    "wrapperup/mew",
    "Sl3dge78/JaiBoy",
    "WeirdBirds/Jay_Math",
    "666rayen999/hash_map",
    "charlesastaylor/Performance_Monitoring_Counters",
    "smari/jai-crypto",
    "dbechrd/jai-simpler",
    "de-senk/Physics_AVBD_2D",
    "superjustin5000/tools_jai",
    "isomorphic-tech/jai-sodium",
    "Lunatoid/Rematch",
    "SamuelDeboni/Microui-Jai",
    "shiMusa/MathExtensions",
    "drshapeless/vulkan-jai-binding",
    "WeirdBirds/Jay_ECS",
    "isomorphic-tech/jai-sqlite",
    "666rayen999/qoa-jai",
    "kujukuju/KodaPathFinding",
    "tsoding/jaibreak",
    "valignatev/jai-on-linux",
    "SogoCZE/jai_wgpu_native",
    "danieltan1517/orange-xiangqi",
    "fda0/Treasure",
    "judah-caruso/base.jai",
    "rubenbala/uppies",
    "farzher/clipman",
    "qiekn/ootss-cmd",
    "TheGag96/raspberry-jai",
    "TraceMyers/vai",
    "MariuzM/jai-lsp-scratch",
    "Breush/sloubi-chess",
    "yanchith/editor",
    "QuattroMusic/6502-Simulator",
    # Found with GitHub code search (`extension:jai`) because GitHub labels them as another language
    # or none.
    "LuisThiamNye/ButteryTaskbar2",
    "daafu/sokoban",
    "dlandahl/theos-2",
    "randyprime/resources",
    "asbott/One-Std",
    "tsoding/jai-wasm",
    "farzher/Jai-HTTP-Server",
    "okmatija/Prizm",
    "tsoding/voronoi-browser",
    "nafonso/netrix",
    "acoto87/war1-jai",
    "rluba/jai-ctags",
    "666rayen999/x-math",
    "isomorphic-tech/jai-sdl3",
    "Chowdhury-DSP/wdf_compiler",
    "tsoding/rope-jai",
    "tsoding/tetris-jai",
    "valignatev/jai-control-flow",
    "rluba/smash",
    "rexim/aoc-2023",
    "onelivesleft/the-language",
    "tsoding/ditch",
    "nick-celestin-zizic/clay-jai",
    "onelivesleft/jai-steam",
    "kooparse/gltf_parser",
    "colinbellino/sokol-jai",
    "rexim/aoc-2022",
    "onelivesleft/jai-cookbook",
    "farzher/Bunnymark-Jai-D3D11",
    "smari/jai-simplehttp",
    "isomorphic-tech/jai-imgui",
    "rytc/enet-jai",
    "rezich/SQLite",
    "SogoCZE/jai_wasm",
    "PAYLHORSE-Software/Jodot",
    "tsoding/infinite-pong-jai-wasm64",
    "judah-caruso/jai-sokol",
    "charlesastaylor/jai-ffmpeg",
    "Cakez77/terraria_clone",
    "y3konline/bonk",
    "rluba/twitch_irc",
    "napina/jai_cgltf",
    "sivertjoe/Advent-of-Code",
    "rluba/bureaucrat",
    "kujukuju/PlaydateJai",
    "kevinw/jai-shooter",
    "forrestthewoods/aoc2022",
    "contextfreecode/jai-comparisons",
    "colinbellino/jai-code-hot-reloading-example",
    "FinochioM/Makis_ECS",
    "y3konline/jai-recastnavigation",
    "ryanneph/Jai-Code-Interop",
    "mathaou/jai-simpd",
    "kujukuju/JaiBullet",
    "dbechrd/jai-assertive",
    "acoto87/jai-modules",
    "LainLayer/XChatger",
    "CyanMARgh/jaigl",
    "Breush/lava-jai-bindings",
    "wijiler/Quartzz",
    "smari/Cavy",
    "kujukuju/JaiPhysX",
    "filippocrocchini/Harfbuzz",
    "666rayen999/recs",
    "rytc/slang-jai",
    "rluba/jai-unicode",
    "mimhufford/jaidoku",
    "kooparse/miniaudio-jai",
    "kevinw/jaitro",
    "jatinchowdhury18/clap-jai-example-plugin",
    "colinbellino/jai-sokol-wasm-playground",
    "baileysostek/Jai-Vulkan",
    "asmvik/assimp-jai",
    "arjenwitteveen/jai-midi",
    "Manquia/gns-jai",
    "CyanMARgh/raylib-jai-universal",
    "creikey/fastcord",
    "kevinw/jai-imgui",
    "saverio-cioccolini/no_api",
    "tsoding/markut",
    "gothamor/tokimeki-memorial-english-patch",
    "rluba/jason",
)
# Non-fork repositories under STAR_THRESHOLD stars whose Jai source changed since 2025-10-01, found with
# `gh search repos --language=Jai --stars=1..4`, `gh search code` (`extension:jai`) and the awesome-jai lists.
# Only those where Jai is the substance of the repository (a fifth of its files, or 20 or more
# files, and under 1500 files in all). Held to the --since cutoff like REPOSITORIES, unreviewed like
# STAR_REPOSITORIES: scan first, read the high-risk findings, `"review": "pending"` cases.
RECENT_REPOSITORIES = (
    "0x43eba/ouija",
    "0xab3/webrtc-jai",
    "4iwen/jai-glfw",
    "4iwen/jrhi",
    "4iwen/raytracing",
    "4iwen/Voxerra",
    "666rayen999/optimized_plugin",
    "aceinetx/dinojair",
    "aceinetx/jai-getrect-experiments",
    "acgollapalli/Kingdom-Core",
    "achmli/JaiLeetCode",
    "AkifSahn/jaiui",
    "AlecGoncharow/tinyrenderer-jai",
    "apilatosba/nvidia_sadeg",
    "apilatosba/vulkan_jai",
    "apilatosba/VulkanJaiImguiBackend",
    "ArnaudValensi/squirrel-whisperer",
    "asmvik/miniaudio-jai",
    "AutoLS/AutoLib",
    "AutoLS/BPMAnalyzer",
    "awayofmusic/awayofmusic",
    "bhattaraiashish/pixl",
    "bit69tream/nbtex",
    "BlankTiger/jai-lbp_serializer",
    "BlankTiger/jai-stb_truetype",
    "BlankTiger/thread_context",
    "bloeys/jassimp",
    "bSalmon842/bs_modules",
    "bSalmon842/loam",
    "bSalmon842/loam_asset_pipeline",
    "bSalmon842/ttrss",
    "c4llv07e/jai_projects",
    "cbouwense/dwarfs-clone",
    "cbouwense/xcom-clone",
    "churchianity/jaini",
    "clibc/JaiGameOfLife",
    "constantitus/jai_modules",
    "CoolDove/jl",
    "corruptmemory/jai-fun",
    "corruptmemory/jai-http",
    "corruptmemory/jai-wayland",
    "corruptmemory/understanding-graphics-apis",
    "danielcastelluccio/sat-solver",
    "danieltan1517/game_of_life",
    "das-frama/opushka-game",
    "DavidColson/UI",
    "dbechrd/jai-ip-address",
    "dbechrd/jai-modules",
    "dbechrd/jai-netcode",
    "dbechrd/jai-trivial",
    "de-senk/Multi_Core_By_Default",
    "de-senk/Pimp",
    "DemonKingSwarn/dix",
    "DemonKingSwarn/hermes",
    "DemonKingSwarn/jai-raylib",
    "DemonKingSwarn/jai-sin-wave-animation",
    "DemonKingSwarn/LDtkLoader.jai",
    "DemonKingSwarn/rtx-term",
    "DemonKingSwarn/smoothlife",
    "DemonKingSwarn/square-shoot-frenzy",
    "DemonKingSwarn/stream-timer",
    "DemonKingSwarn/twitch-game",
    "DemonKingSwarn/u128.jai",
    "Devacor/jaiscript",
    "Devacor/jaiscript_benchmarks",
    "digigrant/learnopengl_jai",
    "dinkelspiel/lavender",
    "dinkelspiel/prairie",
    "DirtHutGames/emberborn-voxel",
    "dro5ssin/jai-Chd",
    "drshapeless/xml-parser",
    "dstasio/Vulkan_Sandbox",
    "Electro593/just-an-idea",
    "ElianCordoba/Jai-Raylib-Hot-Module-Reload",
    "fda0/mati-engine",
    "feather-io/Falcon",
    "feather-io/Feather",
    "GioPat/kiwix-syncher",
    "Gitmobly/Jai_DearImGui_SDL2_D3D11",
    "Gitmobly/Tabula-SSG",
    "Grouflon/clox",
    "Grouflon/pluebrint",
    "Grouflon/yae-bootstrap",
    "Grouflon/yae-jai",
    "GufNZ/jai",
    "GufNZ/JaiModules-Jai_Parser",
    "GufNZ/JaiModules-Units",
    "Hadopire/adventofcode_2025",
    "happyplace/jolt-jai",
    "Hasexd/jai-test",
    "hfr4/Jai_Onefile_Applications",
    "HistoryBeginsAtSumer/jai-numerics",
    "IrvingWash/badcomp",
    "IrvingWash/Jai_GLTF",
    "IrvingWash/jaid3",
    "IrvingWash/Mechjet",
    "IrvingWash/metal",
    "isomorphic-tech/jai-pgquery",
    "isomorphic-tech/jai-tree-sitter",
    "isomorphic-tech/jai-uuid",
    "jai-toolbox/index_pool",
    "jai-toolbox/mwe_bsp_loading",
    "jai-toolbox/opengl",
    "jdiaz97/bombjai",
    "JonathanAckerman/project_boomerang",
    "JonathanAckerman/project_room",
    "JonathanAckerman/project_spit",
    "judah-caruso/bare-metal-jai",
    "Katajisto/trueno",
    "kevinw/jai-gpu",
    "kevinw/peel",
    "kooparse/Pixel_Maker",
    "kujukuju/KodaAudio",
    "kujukuju/KodaPhysicsUtilities",
    "kujukuju/MetaThreadSafe",
    "kujukuju/mongooseJai",
    "kujukuju/mongooseJaiHelpers",
    "lalishansh/GPU-RHI",
    "loochio/wheel",
    "lucasmeijer/once-campfire-jai",
    "lucidvisionsnet/wayland-xkb-bindings-jai",
    "lukejohnson04/Sokoban2048",
    "maladroitthief/advent-of-code",
    "maojiaxing/juice",
    "MightyBurger/Advent-of-Code-2026",
    "MightyBurger/performance-aware-programming",
    "mimhufford/jai-queue",
    "mimhufford/v4l2",
    "Murky15/codebase",
    "myri4/WC-Path-tracer",
    "nahuakang/handmade",
    "nathany/jai-examples",
    "NemoInfo/life",
    "NemoInfo/tensor",
    "nohenry/jai_os",
    "NullDonut/img_proc",
    "okmatija/agents",
    "onelivesleft/jai-gui",
    "onelivesleft/magispell",
    "OrangeLightning219/jai-modules",
    "ostef/Modules",
    "PetEngine/PetEngine",
    "psanan/jai_bandido",
    "qiekn/advent-of-code",
    "qiekn/enigmash",
    "qiekn/jai",
    "qiekn/mewlife",
    "qiekn/poison",
    "ragnarlodbrok1992/isometric-fantasy-economic",
    "RexarX/jecs",
    "rluba/tidy",
    "roeyb1/simple_entities",
    "ryanneph/Computer-Enhance-Coursework",
    "RyDawgE/jaivox",
    "Sanian-Creations/AdventOfCode",
    "saverio-cioccolini/aoc",
    "seg4lt/jai-c-compiler",
    "Sehgel/jai_snake",
    "ShadowCurse/tempest",
    "shiMusa/Jai-Tools",
    "simalei/aoc2025",
    "simalei/aste",
    "smari/jai-microz",
    "smari/jai-redis",
    "socatlolmeow/toml.jai",
    "socatlolmeow/typr",
    "SogoCZE/jai_yyjson",
    "spanzeri/jai-vulkan-bindings-generator",
    "spvky/negative-zero",
    "spvky/room",
    "Stuart-Mouse/jai-closure",
    "Stuart-Mouse/jai-dyncall",
    "Stuart-Mouse/jai-lsd",
    "Stuart-Mouse/jai-reflect",
    "Stuart-Mouse/lead-sheets",
    "Stvff/manyfold",
    "Stvff/MIV",
    "suidvandiewereld/JaiMtl",
    "t7ru/curl-jai",
    "Tackwin/Ground",
    "Tackwin/IceEscape",
    "Tackwin/Molecule",
    "tadeasandel/Jai-Dvent-Ure",
    "thepauljones/recordkeeper",
    "Thoq-jar/qai",
    "timosar/jaipur",
    "tojicorp/voxel-typeshit",
    "tonadr1022/ffarm",
    "tonadr1022/lol_world",
    "TraceMyers/Ack",
    "TraceMyers/Big-Mango",
    "valignatev/epic-fail",
    "weirdcodingdude/auto-youtube-downloader-thingy",
    "weirdcodingdude/pong",
    "xThuby/File_Async",
    "xThuby/jai_stb_rect_pack",
    "xThuby/xThuby-AOC-2025",
    "yanchith/jai-profiler",
    "yanchith/jai-serialize",
    "yanchith/jai-walloc",
    "yanchith/prototype",
    "yasinkaraaslan/sdk.jai",
    "YS-RAPTOR/stratum",
    "Zaddish/better-ss",
    "Zexyp/ruckus",
    "ziedbha/jai-superluminal",
    "ziedbha/jai-timelinefx",
    "DemonKingSwarn/pcg32",
    "gabrielmfern/Handmade-Hero",
    "corruptmemory/jai-wayland-handmade",
    "mattiebw/Tremble",
    "mattiebw/jai-box3d",
    "apilatosba/jai_to_spirv_compiler",
    "aceinetx/jai-zig-cc",
    "Mano-Liaoyan/jai",
)
# Repositories found by the searches above that are deliberately not pinned, with the reason.
EXCLUDED_REPOSITORIES = {
    "abhiramasonny/jaithon": "its own language that happens to use the .jai extension",
    "matteopolak/jacket": "this project",
    "sstadick/jaiverse": "built with jacket (it has a jacket.toml), so it is not a source",
    "MarkRebane/learn-jai-docs": "a documentation repository, not a project",
    "Stuart-Mouse/Stuart-Mouse.github.io": "a website repository with one small incidental game",
    "tim-programmer/ojay": "a language implementation; its .jai files are its own test programs, not a Jai project",
    "AlDanial/cloc": "its one .jai file is a test input for a line counter",
    "Chowdhury-DSP/BYOD": "an audio plugin in C++ with a small incidental Jai effect",
    "HGitMaster/geotools-osgi": "a Java project whose .jai files are unrelated registry files",
    "RobinWragg/JaiTools": "a syntax-highlighting test file",
    "Sharir/jai": "2016 pre-release syntax experiments, not Jai",
    "ThePrimeagen/ts-rust-zig-deez": "one of many language implementations in a comparison repository",
    "Thekla/thekla_atlas": "a C++ library with one incidental Jai binding file",
    "Zxynine/EvenBetterComments": "an editor extension with one sample file",
    "cirosantilli/china-dictatroship-7": "spam repository with a hello-world sample",
    "rytc/vulkan-jai": "a vendored copy of a base-library module",
    "cmuratori/computer_enhance": "a course repository whose only Jai is a generated bindings example",
    "constantitus/tree-sitter-jai": "a grammar repository whose only .jai file is a grammar test",
    "contextfreecode/boolerr": "a Haskell project with one incidental Jai file",
    "contextfreecode/procfun": "a Zig project with one incidental Jai file",
    "github-linguist/linguist": "language-detection samples, not a Jai project",
    "mRFWq7LwNPZjaVv5v6eo/cihna-dictattorshrip-8": "spam repository with a hello-world sample",
    "mmbase/mmbase": "a Java project whose .jai file is a licence text",
    "noqcks/generated": "file-detection samples, not a Jai project",
    "pixeldroid/jailang": "a documentation site with code snippets, written for pre-release Jai",
    "pmouraguedes/neodarcula.nvim": "an editor theme with one sample file",
    "seanpm2001/Git-Templates": "licence templates saved with a .jai extension",
    "subamanis/mezura": "a Rust tool whose only .jai file is a test fixture",
    "travisdoor/tine": "a compiler whose only .jai file is a syntax test",
    "tsoding/coroutines": "a C library whose one .jai file is an example",
    "willdoescode/hello-world": "one hello-world file in a multi-language repository",
    "OpenAgentsInc/openagents": "an agents platform in TypeScript with no .jai files; GitHub's Jai label comes from generated data",
    "AntonKast/LightZone": "a Java photo editor with three incidental .jai files",
    "acisoru/ctfcup2026-quals": "CTF writeups with a few Jai task files",
    "karriszou/dai": "a compiler project whose tree is mostly test inputs",
    "lucasmeijer/llvm-rewrite": "an LLVM rewrite with thousands of generated files",
    "hqnna/orangejuice": "a Rust reimplementation with Jai test inputs",
    "exercism/jai": "a language track of exercise stubs, not a project",
    "gmoshkin/dotfiles": "personal editor and shell configuration",
    "maladroitthief/knowledge-base": "notes with one incidental Jai file",
    "seanpm2001/Learn-Jai": "template-generated repository with licence and policy files",
    "seanpm2001/Bliss_Browser_Jai": "template-generated repository with licence and policy files",
    "seanpm2001/SNU_2D_ProgrammingTools_IDE_Jai": "template-generated repository with licence and policy files",
    "neichler-digital/automate-claude": "agent configuration with incidental Jai files",
    "p-w-rs/oc-knowhow": "a TypeScript plugin with Jai knowledge files",
    "highlightjs/highlightjs-jai": "a highlighter with sample files",
    "kevinw/Myth": "a C# project with a few Jai files",
    "Devacor/Bindstone": "a C++ game with a few Jai files",
}
# Dependencies pinned to the commit a consumer records for its submodule: dependency -> (consumer,
# path of the submodule in the consumer). The commit is read from the consumer's tree, so it moves
# with the consumer.
SUBMODULE_SOURCES = {
    "ostef/Linalg": ("ostef/Vk-Engine", "Modules/Linalg"),
    "ostef/Jolt-Jai": ("ostef/Vk-Engine", "Modules/JoltPhysics"),
    # Jolt-Jai's Source/JoltC submodule: the C wrapper around Jolt Physics that libJoltC is built from.
    "ostef/JoltC": ("ostef/Jolt-Jai", "Source/JoltC"),
    # rluba/jai-tracy's `tracy` submodule: libtracy is built from its client sources.
    "wolfpld/tracy": ("rluba/jai-tracy", "tracy"),
    # Jails' `modules/jai_parser` submodule.
    "SogoCZE/jai_parser": ("SogoCZE/Jails", "modules/jai_parser"),
    # jai-format's `modules/jai_parser` submodule (a fork of SogoCZE/jai_parser).
    "OrangeLightning219/jai_parser": ("OrangeLightning219/jai-format", "modules/jai_parser"),
    "tonadr1022/jai-sdl3": ("tonadr1022/ffarm", "third_party/jai-sdl3"),
    "tonadr1022/jai-box2d": ("tonadr1022/ffarm", "third_party/box2d"),
    "4iwen/jassimp": ("4iwen/Voxerra", "modules/jassimp"),
    "4iwen/jai-imgui": ("4iwen/Voxerra", "modules/jai-imgui"),
    "4iwen/toml-jai": ("4iwen/Voxerra", "modules/toml-jai"),
    "kevinw/sgpu": ("kevinw/peel", "modules/sgpu"),
    "kevinw/Jai-Shader-Transpiler": ("kevinw/peel", "modules/Jai-Shader-Transpiler"),
    "kevinw/jai-tracy": ("kevinw/peel", "modules/tracy"),
    "tsoding/twitch_irc": ("tsoding/ditch", "twitch_irc"),
    "uncrumpled2/jai-toml-c": ("uncrumpled2/uncrumpled-context-switcher", "modules/jai-toml-c"),
    "WeirdBirds/tracy": ("WeirdBirds/Jay", "modules/tracy"),
    "WeirdBirds/sgpu": ("WeirdBirds/Jay", "engine/sgpu"),
    # The modules of toolbox's `tbx` repository, at the commits it records.
    "jai-toolbox/opengl": ("jai-toolbox/tbx", "opengl"),
    "jai-toolbox/linear_algebra": ("jai-toolbox/tbx", "linear_algebra"),
    "jai-toolbox/turns": ("jai-toolbox/tbx", "turns"),
    "jai-toolbox/geometry": ("jai-toolbox/tbx", "geometry"),
    "jai-toolbox/camera": ("jai-toolbox/tbx", "camera"),
    "jai-toolbox/serialize": ("jai-toolbox/tbx", "serialize"),
    "jai-toolbox/time": ("jai-toolbox/tbx", "time"),
    "jai-toolbox/model_loading": ("jai-toolbox/tbx", "model_loading"),
    "jai-toolbox/collision": ("jai-toolbox/tbx", "collision"),
    "jai-toolbox/rectangle": ("jai-toolbox/tbx", "rectangle"),
    "jai-toolbox/engine": ("jai-toolbox/tbx", "engine"),
    "jai-toolbox/math": ("jai-toolbox/tbx", "math"),
    "jai-toolbox/temporal_binary_switch": ("jai-toolbox/tbx", "temporal_binary_switch"),
    "jai-toolbox/networked_interpolator": ("jai-toolbox/tbx", "networked_interpolator"),
    "jai-toolbox/configuration": ("jai-toolbox/tbx", "configuration"),
    "jai-toolbox/circular_array": ("jai-toolbox/tbx", "circular_array"),
    "jai-toolbox/frame_profiler": ("jai-toolbox/tbx", "frame_profiler"),
    "jai-toolbox/section_logger": ("jai-toolbox/tbx", "section_logger"),
    "jai-toolbox/texture_packing": ("jai-toolbox/tbx", "texture_packing"),
    "jai-toolbox/json": ("jai-toolbox/tbx", "json"),
    "jai-toolbox/random": ("jai-toolbox/tbx", "random"),
    "jai-toolbox/hash_table": ("jai-toolbox/tbx", "hash_table"),
    "jai-toolbox/ui": ("jai-toolbox/tbx", "ui"),
    "jai-toolbox/arena": ("jai-toolbox/tbx", "arena"),
    "jai-toolbox/assets": ("jai-toolbox/tbx", "assets"),
    "jai-toolbox/physically_based_rendering": ("jai-toolbox/tbx", "physically_based_rendering"),
    "jai-toolbox/text": ("jai-toolbox/tbx", "text"),
    "jai-toolbox/file": ("jai-toolbox/tbx", "file"),
    "jai-toolbox/array": ("jai-toolbox/tbx", "array"),
    "jai-toolbox/sort": ("jai-toolbox/tbx", "sort"),
    "overlord-systems/jai-sdl3": ("acgollapalli/Kingdom-Core", "modules/sdl3"),
    # Tremble's fork of slang-jai, at the commit it records.
    "mattiebw/slang-jai": ("mattiebw/Tremble", "Modules/slang-jai"),
}
# Repositories of which only these path prefixes are taken (plus licenses and READMEs): Tracy's
# profiler GUI, server and bundled libraries are not needed to build its client library.
SOURCE_PREFIXES = {
    "wolfpld/tracy": ("public/",),
}
# Largest file pinned, in bytes: a repository's asset-heavy files stay out of the corpus.
DEFAULT_MAX_FILE_BYTES = 10 * 1024 * 1024
# Per-repository cap where a needed data file is bigger than the default (chess-jai's network is
# 21 MB).
MAX_FILE_BYTES = {"danieltan1517/chess-jai": 32 * 1024 * 1024}
# Submodule mount points: (consumer directory link, target relative to corpus/upstream).
MODULE_LINKS = (
    ("SogoCZE--Jails/modules/jaison", "rluba--jaison"),
    ("SogoCZE--Jails/modules/unicode_utils", "rluba--jaison/unicode_utils"),
    ("SogoCZE--Jails/modules/jai_parser", "SogoCZE--jai_parser"),
    (
        "OrangeLightning219--jai-format/modules/jai_parser",
        "OrangeLightning219--jai_parser",
    ),
    ("ostef--Vk-Engine/Modules/Linalg", "ostef--Linalg"),
    ("ostef--Vk-Engine/Modules/JoltPhysics", "ostef--Jolt-Jai"),
    ("ostef--Jolt-Jai/Source/JoltC", "ostef--JoltC"),
    # Libraries that are imported as modules by name (`#import "AST_Utils"`).
    ("_modules/AST_Utils", "GufNZ--JaiModules-AST_Utils"),
    ("rluba--jai-tracy/tracy", "wolfpld--tracy"),
    # rluba's modules import each other by these names (`#import "date"`, `"wait_group"`...).
    ("_modules/uniform", "rluba--uniform"),
    ("_modules/wait_group", "rluba--wait_group"),
    ("_modules/cluster", "rluba--cluster"),
    ("_modules/date", "rluba--jai-date"),
    ("_modules/stubborn", "rluba--stubborn"),
    ("_modules/tracy", "rluba--jai-tracy"),
    ("_modules/hyperserve", "rluba--hyperserve"),
    # uniform's build file loads its test runner from its own `modules/stubborn`.
    ("rluba--uniform/modules/stubborn", "rluba--stubborn"),
    # jai-microz's test program loads the same runner from its own `modules/stubborn`.
    ("smari--jai-microz/modules/stubborn", "rluba--stubborn"),
    # KodaJai imports its author's modules by name.
    ("_modules/KodaJai", "kujukuju--KodaJai"),
    ("_modules/JaiMath", "kujukuju--JaiMath"),
    ("_modules/JaiGLFW", "kujukuju--JaiGLFW"),
    ("_modules/KodaPhysics", "kujukuju--KodaPhysics"),
    ("_modules/KodaSerializer", "kujukuju--KodaSerializer"),
    ("_modules/JaiWasmGL", "kujukuju--JaiWasmGL"),
    ("_modules/JaiParallel", "kujukuju--JaiParallel"),
    ("_modules/JaiBoundingTree", "kujukuju--JaiBoundingTree"),
    ("_modules/FixedStringJai", "kujukuju--FixedStringJai"),
    ("_modules/ContiguousJsonJai", "kujukuju--ContiguousJsonJai"),
    ("_modules/BlockAllocatorJai", "kujukuju--BlockAllocatorJai"),
    ("_modules/lz4_static", "kujukuju--lz4_static"),
    # Star-qualified repositories whose sources import their own module name (`#import "OhMyGUI"`).
    ("_modules/OhMyGUI", "ostef--OhMyGUI"),
    ("_modules/Yojimbo", "dbechrd--jai-yojimbo"),
    ("_modules/Jay_ECS", "WeirdBirds--Jay_ECS"),
    ("_modules/Jay_Math", "WeirdBirds--Jay_Math"),
    ("_modules/Jay_Utils", "WeirdBirds--Jay_Utils"),
    ("_modules/Jay_Core", "WeirdBirds--Jay_Core"),
    ("_modules/Jay_Logger", "WeirdBirds--Jay_Logger"),
    ("_modules/JaiSerializer", "kujukuju--JaiSerializer"),
    ("_modules/clap-jai", "jatinchowdhury18--clap-jai"),
    ("_modules/clap-jai-plugin-base", "jatinchowdhury18--clap-jai-plugin-base"),
    ("_modules/Win32", "ostef--Jai-Win32"),
    ("_modules/SDL3", "isaplane--sdl3-jai"),
    # Projects that import a raylib or imgui binding by name; the pinned binding repositories provide them.
    ("_modules/raylib", "ahmedqarmout2--raylib-jai/raylib"),
    ("_modules/jai-imgui", "4iwen--jai-imgui"),
    # DemonKingSwarn's repository is the `Raylib` module itself (its README clones it into `modules/Raylib`). It
    # has a folder of its own: `_modules/raylib` is the other binding, and the two names are one folder on macOS.
    ("_raylib_modules/Raylib", "DemonKingSwarn--jai-raylib"),
    ("CyanMARgh--clay-jai/modules/raylib-jai", "ahmedqarmout2--raylib-jai"),
    # Submodule mount points of projects whose repositories are pinned.
    ("4iwen--Voxerra/modules/glfw", "4iwen--jai-glfw"),
    ("4iwen--Voxerra/modules/jassimp", "4iwen--jassimp"),
    ("4iwen--Voxerra/modules/jai-imgui", "4iwen--jai-imgui"),
    ("4iwen--Voxerra/modules/toml-jai", "4iwen--toml-jai"),
    ("4iwen--Voxerra/modules/jai-imguizmo", "4iwen--jai-imguizmo"),
    ("AutoLS--TetrisTower/Physics", "yuugura--physics-engine-WHATTTTTT"),
    ("Breush--lava-jai/bindings", "Breush--lava-jai-bindings"),
    ("Breush--sloubi-chess/lava", "Breush--lava-jai"),
    ("DirtHutGames--emberborn-voxel/modules/sgpu", "roeyb1--sgpu"),
    ("GufNZ--jai_parser/cmd/modules/jaison", "rluba--jaison"),
    ("GufNZ--jai_parser/cmd/modules/Jai_Parser", "GufNZ--JaiModules-Jai_Parser"),
    ("IrvingWash--Jai_GLTF/modules/jaison", "rluba--jaison"),
    ("Jakenv--protonJai/modules/jaison", "rluba--jaison"),
    ("Jakenv--protonJai/modules/jai-libarchive", "Jakenv--jai-libarchive"),
    ("Thoq-jar--qai/modules/Jaison", "rluba--jaison"),
    ("WeirdBirds--Jay/engine/Jay_Core", "WeirdBirds--Jay_Core"),
    ("WeirdBirds--Jay/engine/Jay_ECS", "WeirdBirds--Jay_ECS"),
    ("WeirdBirds--Jay/engine/Jay_Math", "WeirdBirds--Jay_Math"),
    ("WeirdBirds--Jay/engine/Jay_Logger", "WeirdBirds--Jay_Logger"),
    ("WeirdBirds--Jay/engine/Jay_Render", "WeirdBirds--Jay_Render"),
    ("WeirdBirds--Jay/engine/jai-sdl3", "NickTsaizer--jai-sdl3"),
    ("WeirdBirds--Jay/engine/Jay_Utils", "WeirdBirds--Jay_Utils"),
    ("WeirdBirds--Jay/modules/tracy", "WeirdBirds--tracy"),
    ("WeirdBirds--Jay/engine/sgpu", "WeirdBirds--sgpu"),
    ("acgollapalli--Kingdom-Core/modules/sdl3", "overlord-systems--jai-sdl3"),
    # Tremble's Modules/ submodules. jaison and jai-sdl3 are pinned at the commits their other consumers record.
    ("mattiebw--Tremble/Modules/jaison", "rluba--jaison"),
    ("mattiebw--Tremble/Modules/jai-sdl3", "overlord-systems--jai-sdl3"),
    ("mattiebw--Tremble/Modules/assimp-jai", "asmvik--assimp-jai"),
    ("mattiebw--Tremble/Modules/slang-jai", "mattiebw--slang-jai"),
    ("mattiebw--Tremble/Modules/JaiSteamworks", "kujukuju--JaiSteamworks"),
    ("mattiebw--Tremble/Modules/jai-box3d", "mattiebw--jai-box3d"),
    ("acgollapalli--Kingdom-Core/modules/jai-crypto", "smari--jai-crypto"),
    ("candtechsoftware--jai-format/modules/jai_parser", "SogoCZE--jai_parser"),
    # The loam asset pipeline imports its shared modules from a `bs_modules` folder beside the project folders,
    # and that folder holds the loam repository as `loam`.
    ("bs_modules", "bSalmon842--bs_modules"),
    ("bSalmon842--bs_modules/loam", "bSalmon842--loam"),
    ("cjmines--server/src/tbx", "jai-toolbox--tbx"),
    ("cjmines--server/src/shared", "cjmines--shared"),
    ("drshapeless--vulkan-jai-binding/XML", "drshapeless--xml-parser"),
    ("dstasio--Vulkan_Sandbox/modules/slang", "rytc--slang-jai"),
    ("feather-io--Falcon/modules/Feather", "feather-io--Feather"),
    ("gorevojd--my-jai-core/my-jai-hash-set", "gorevojd--my-jai-hash-set"),
    ("gorevojd--my-jai-core/my-jai-name", "gorevojd--my-jai-name"),
    ("gorevojd--my-jai-core/my-jai-blob", "gorevojd--my-jai-blob"),
    ("gorevojd--my-jai-core/my-jai-math", "gorevojd--my-jai-math"),
    ("gorevojd--my-jai-core/my-jai-curve", "gorevojd--my-jai-curve"),
    ("gorevojd--my-jai-core/my-jai-batcher", "gorevojd--my-jai-batcher"),
    ("gorevojd--my-jai-core/my-jai-config", "gorevojd--my-jai-config"),
    ("gorevojd--my-jai-core/my-jai-events", "gorevojd--my-jai-events"),
    ("gorevojd--my-jai-core/my-jai-reflection", "gorevojd--my-jai-reflection"),
    ("gorevojd--my-jai-core/my-jai-serializer", "gorevojd--my-jai-serializer"),
    ("jai-toolbox--mwe_3d_world/src/tbx/opengl", "jai-toolbox--opengl"),
    ("jai-toolbox--mwe_3d_world/src/tbx/geometry", "jai-toolbox--geometry"),
    ("jai-toolbox--mwe_3d_world/src/tbx/turns", "jai-toolbox--turns"),
    ("jai-toolbox--mwe_3d_world/src/tbx/linear_algebra", "jai-toolbox--linear_algebra"),
    ("jai-toolbox--mwe_3d_world/math", "jai-toolbox--math"),
    ("jai-toolbox--mwe_3d_world/src/tbx/math", "jai-toolbox--math"),
    ("jai-toolbox--mwe_3d_world/src/tbx/camera", "jai-toolbox--camera"),
    ("jai-toolbox--mwe_bsp_loading/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_collision/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_engine/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_lighting/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_model_loading/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_opengl/src/tbx/opengl", "jai-toolbox--opengl"),
    ("jai-toolbox--mwe_profiler/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_section_logger/src/tbx/section_logger", "jai-toolbox--section_logger"),
    ("jai-toolbox--mwe_serialize/src/tbx/serialize", "jai-toolbox--serialize"),
    ("jai-toolbox--mwe_spatial_sound/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--mwe_ui/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--tbx/opengl", "jai-toolbox--opengl"),
    ("jai-toolbox--tbx/linear_algebra", "jai-toolbox--linear_algebra"),
    ("jai-toolbox--tbx/turns", "jai-toolbox--turns"),
    ("jai-toolbox--tbx/geometry", "jai-toolbox--geometry"),
    ("jai-toolbox--tbx/camera", "jai-toolbox--camera"),
    ("jai-toolbox--tbx/serialize", "jai-toolbox--serialize"),
    ("jai-toolbox--tbx/time", "jai-toolbox--time"),
    ("jai-toolbox--tbx/model_loading", "jai-toolbox--model_loading"),
    ("jai-toolbox--tbx/collision", "jai-toolbox--collision"),
    ("jai-toolbox--tbx/rectangle", "jai-toolbox--rectangle"),
    ("jai-toolbox--tbx/engine", "jai-toolbox--engine"),
    ("jai-toolbox--tbx/math", "jai-toolbox--math"),
    ("jai-toolbox--tbx/temporal_binary_switch", "jai-toolbox--temporal_binary_switch"),
    ("jai-toolbox--tbx/networked_interpolator", "jai-toolbox--networked_interpolator"),
    ("jai-toolbox--tbx/configuration", "jai-toolbox--configuration"),
    ("jai-toolbox--tbx/circular_array", "jai-toolbox--circular_array"),
    ("jai-toolbox--tbx/frame_profiler", "jai-toolbox--frame_profiler"),
    ("jai-toolbox--tbx/section_logger", "jai-toolbox--section_logger"),
    ("jai-toolbox--tbx/texture_packing", "jai-toolbox--texture_packing"),
    ("jai-toolbox--tbx/json", "jai-toolbox--json"),
    ("jai-toolbox--tbx/random", "jai-toolbox--random"),
    ("jai-toolbox--tbx/hash_table", "jai-toolbox--hash_table"),
    ("jai-toolbox--tbx/ui", "jai-toolbox--ui"),
    ("jai-toolbox--tbx/arena", "jai-toolbox--arena"),
    ("jai-toolbox--tbx/assets", "jai-toolbox--assets"),
    ("jai-toolbox--tbx/physically_based_rendering", "jai-toolbox--physically_based_rendering"),
    ("jai-toolbox--tbx/text", "jai-toolbox--text"),
    ("jai-toolbox--tbx/file", "jai-toolbox--file"),
    ("jai-toolbox--tbx/array", "jai-toolbox--array"),
    ("jai-toolbox--tbx/sort", "jai-toolbox--sort"),
    ("jai-toolbox--tbx_foundry/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--tbx_light_baker/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--tbx_light_baker/src/external/xatlas", "Jai-Ports--xatlas"),
    ("jai-toolbox--tbx_music/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--tbx_raytracing/src/tbx", "jai-toolbox--tbx"),
    ("jai-toolbox--tbx_section_logger_visualizer/src/tbx", "jai-toolbox--tbx"),
    ("kevinw--peel/modules/sgpu", "kevinw--sgpu"),
    ("kevinw--peel/modules/Jai-Shader-Transpiler", "kevinw--Jai-Shader-Transpiler"),
    ("kevinw--peel/modules/tracy", "kevinw--jai-tracy"),
    ("okmatija--Prizm/modules/tracy/tracy", "wolfpld--tracy"),
    ("olehlo--jai-format/modules/jai_parser", "SogoCZE--jai_parser"),
    ("tonadr1022--ffarm/third_party/jai-sdl3", "tonadr1022--jai-sdl3"),
    ("tonadr1022--ffarm/third_party/Vulkan", "tonadr1022--vulkan-jai-binding"),
    ("tonadr1022--ffarm/third_party/jaison", "rluba--jaison"),
    ("tonadr1022--ffarm/third_party/box2d", "tonadr1022--jai-box2d"),
    ("tonadr1022--ffarm/third_party/xml", "tonadr1022--jai-xml"),
    ("tonadr1022--lol_world/modules/Vulkan", "tonadr1022--vulkan-jai-binding"),
    ("tonadr1022--lol_world/modules/SDL", "tonadr1022--jai-sdl3"),
    ("tonadr1022--vulkan-jai-binding/XML", "drshapeless--xml-parser"),
    ("tsoding--ditch/twitch_irc", "tsoding--twitch_irc"),
    ("tsoding--ditch/unicode_utils", "rluba--jai-unicode"),
    ("tsoding--ditch/jason", "rluba--jason"),
    ("uncrumpled2--uncrumpled-context-switcher/modules/jason", "rluba--jason"),
    ("uncrumpled2--uncrumpled-context-switcher/modules/jai-toml-c", "uncrumpled2--jai-toml-c"),
    ("uncrumpled2--uncrumpled-context-switcher/modules/jai-system-hotkey", "uncrumpled2--jai-system-hotkey"),
    ("valignatev--jai-on-linux/modules/jai-xml", "smari--jai-xml"),
    # Modules other pinned projects import by name.
    ("_modules/Utils", "Stuart-Mouse--jai-utils"),
    ("_modules/Assertive", "dbechrd--jai-assertive"),
    ("_modules/Code_Format", "Stuart-Mouse--jai-code-format"),
    ("_modules/Sodium", "isomorphic-tech--jai-sodium"),
    ("_modules/MetaThreadSafe", "kujukuju--MetaThreadSafe"),
    ("_modules/mongooseJai", "kujukuju--mongooseJai"),
    ("_modules/Trivial", "dbechrd--jai-trivial"),
    ("_modules/IPAddress", "dbechrd--jai-ip-address"),
    ("_modules/jaison", "rluba--jaison"),
    ("_modules/jason", "rluba--jason"),
    ("_modules/Jai_Parser", "GufNZ--JaiModules-Jai_Parser"),
    ("_modules/Simp_Extended", "spvky--simpe_extended"),
    ("_modules/LibAV", "0xab3--jai-libav"),
    ("_modules/ApilaDispatch", "apilatosba--nvidia_sadeg/modules/ApilaDispatch"),
    ("_modules/Ground", "Tackwin--Ground"),
    ("_modules/tbx", "jai-toolbox--tbx"),
    # Pimp's examples load the project by its own folder name, two levels up.
    ("Pimp", "de-senk--Pimp"),
    ("jai-toolbox--tbx/proof", "jai-toolbox--proof"),
    ("jai-toolbox--tbx/graph", "jai-toolbox--graph"),
    ("_modules/InputBuffer", "spvky--input"),
    ("_modules/Lead_Sheets", "Stuart-Mouse--lead-sheets"),
    ("_modules/Reflect", "Stuart-Mouse--jai-reflect"),
    ("_modules/Units", "GufNZ--JaiModules-Units"),
    ("_modules/JaiBullet", "kujukuju--JaiBullet"),
    ("_modules/Netcode", "dbechrd--jai-netcode"),
    ("_modules/my-jai-events", "gorevojd--my-jai-events"),
    ("_modules/my-jai-name", "gorevojd--my-jai-name"),
    ("_modules/my-jai-math", "gorevojd--my-jai-math"),
    ("_modules/my-jai-core", "gorevojd--my-jai-core"),
    ("_modules/my-jai-reflection", "gorevojd--my-jai-reflection"),
    ("_modules/my-jai-serializer", "gorevojd--my-jai-serializer"),
    ("_modules/my-jai-config", "gorevojd--my-jai-config"),
    ("_modules/my-jai-curve", "gorevojd--my-jai-curve"),
    ("_modules/my-jai-batcher", "gorevojd--my-jai-batcher"),
    ("_modules/my-jai-blob", "gorevojd--my-jai-blob"),
    ("_modules/my-jai-hash-set", "gorevojd--my-jai-hash-set"),
)

# Repositories from the GitHub inventory of public Jai code that are neither listed above nor
# excluded. Unreviewed and held to --since, like RECENT_REPOSITORIES.
INVENTORY_REPOSITORIES = (
    "ismyhc/jai-lsp",
    "vblanco20-1/stb_image_jai",
    "MariuzM/bench",
    "not-jakob/blog_builder",
    "PashaUkolov/Jai-OpenGL-Triangle",
    "DanielDK05/raster",
    "danieltan1517/game_of_life_hashlife",
    "ethanthoma/jlsblk",
    "hfr4/Jai_Aseprite_File_Loader",
    "jackson-bourne/jai",
    "0xab3/jai-libav",
    "4iwen/jai-imguizmo",
    "4iwen/jai-vscode-template",
    "52Hells/Build",
    "52Hells/cgltf-jai",
    "52Hells/D3D12-Jai",
    "52Hells/D3D12-preview-Jai",
    "52Hells/D3D12.DXC-Preview-Jai",
    "52Hells/D3D12MA-Jai",
    "52Hells/dxgi-Jai",
    "52Hells/Meshoptimizer-Jai",
    "52Hells/Renderdoc-Jai",
    "52Hells/Streamline-Jai",
    "52Hells/ufbx-Jai",
    "52Hells/Volk-Jai",
    "52Hells/Vulkan-Jai",
    "52Hells/VulkanMemoryAllocator-Jai",
    "52Hells/WinPixRuntime-Jai",
    "666rayen999/xxh3",
    "aceinetx/jaixpr",
    "aceinetx/raylib-gamma-correction",
    "acrilique/benji",
    "alexover1/physics_test_slopes",
    "Alf-Grindel/shytan",
    "amelco/online-game",
    "AmitPress/jpm",
    "anna-cherno/raylib-platformer",
    "apilatosba/DynamicDispatch",
    "apilatosba/jai_dispatch",
    "apilatosba/jai_ecs",
    "apilatosba/jai_queue",
    "apilatosba/jai_spirv_headers_bindings",
    "apilatosba/jai_stable_index_array",
    "asu4net/stb_image_jai",
    "asu4net/stb_truetype_jai",
    "aug16th/CmdRPG",
    "AutoLS/HellClownG2MazeSim",
    "AutoLS/TetrisTower",
    "AutoLS/TR_BingoOptimizer",
    "berdal84/serialijai",
    "BlankTiger/enum_array",
    "BlankTiger/handle_map",
    "BlankTiger/maybe",
    "BlankTiger/obj",
    "BlankTiger/static_hash_table",
    "carterhall/ender",
    "caseyavila/recorder",
    "cbouwense/buckley",
    "cjmines/server",
    "cjmines/shared",
    "clorl/chai-8",
    "clorl/spreadsheet",
    "clorl/wm",
    "colinbellino/kill_tabs",
    "CyanMARgh/clay-jai",
    "das-frama/tamagotchi",
    "DaseinPhaos/jai-outliner",
    "de-senk/Overlay_Realtime_Darkener",
    "de-senk/SIMD_Math",
    "DemonKingSwarn/aoc2026",
    "deondreE/Framework",
    "digigrant/totsugeki-3d",
    "dinkelspiel/argon2-jai",
    "drshapeless/Anyx",
    "drshapeless/jai-lsp",
    "drshapeless/json-parser",
    "dstasio/kb_jai",
    "dstasio/Rect_Repack",
    "DSVDiniz/habit-tracker",
    "easierbycode/jai-sandbox",
    "Electro593/jai-json",
    "Electro593/JAMM",
    "engharat/abyss_descent",
    "etodanik/glob",
    "Eugnee/jai-import-linker-maybe-bug",
    "f1234k/jdefense",
    "frading/jai-2-029-NaN-handling",
    "frading/jai-2-030-regression-x64",
    "frading/manifold_jai",
    "FranciscoZacarias/Imgui-Jai",
    "FranciscoZacarias/imgui-jai-presentation",
    "FranciscoZacarias/Jai_Lexer",
    "gabrielmfern/Calculator",
    "gabrielmfern/count-lines",
    "gabrielmfern/dummy",
    "gabrielmfern/writing",
    "gmoshkin/log_viewer",
    "gorevojd/my-jai-batcher",
    "gorevojd/my-jai-blob",
    "gorevojd/my-jai-config",
    "gorevojd/my-jai-core",
    "gorevojd/my-jai-curve",
    "gorevojd/my-jai-events",
    "gorevojd/my-jai-hash-set",
    "gorevojd/my-jai-math",
    "gorevojd/my-jai-name",
    "gorevojd/my-jai-reflection",
    "gorevojd/my-jai-serializer",
    "GufNZ/JaiModules-Bucket_Allocator",
    "guyo380/mi-scrip-de-jai",
    "Hankik/hank_modules",
    "hcnelson99/aoc25",
    "hywlzx/breakout-jai",
    "iaobardar/jaichess",
    "IrvingWash/pcompa",
    "isaplane/vial",
    "ismyhc/jcat",
    "isomorphic-tech/jai-llhttp",
    "isomorphic-tech/jai-pgvector",
    "isomorphic-tech/rw-mutex",
    "Jai-Ports/enet",
    "Jai-Ports/libvpx",
    "Jai-Ports/libwebm",
    "Jai-Ports/libyuv",
    "Jai-Ports/opus",
    "Jai-Ports/xatlas",
    "jai-toolbox/arena",
    "jai-toolbox/array",
    "jai-toolbox/assets",
    "jai-toolbox/camera",
    "jai-toolbox/circular_array",
    "jai-toolbox/collision",
    "jai-toolbox/configuration",
    "jai-toolbox/engine",
    "jai-toolbox/file",
    "jai-toolbox/find_definition",
    "jai-toolbox/find_usages",
    "jai-toolbox/frame_profiler",
    "jai-toolbox/geometry",
    "jai-toolbox/graph",
    "jai-toolbox/hash_table",
    "jai-toolbox/jaidoc",
    "jai-toolbox/json",
    "jai-toolbox/light_baker",
    "jai-toolbox/linear_algebra",
    "jai-toolbox/math",
    "jai-toolbox/model_loading",
    "jai-toolbox/mwe_3d_world",
    "jai-toolbox/mwe_collision",
    "jai-toolbox/mwe_engine",
    "jai-toolbox/mwe_lighting",
    "jai-toolbox/mwe_model_loading",
    "jai-toolbox/mwe_opengl",
    "jai-toolbox/mwe_periodic_loop",
    "jai-toolbox/mwe_profiler",
    "jai-toolbox/mwe_proof",
    "jai-toolbox/mwe_section_logger",
    "jai-toolbox/mwe_serialize",
    "jai-toolbox/mwe_spatial_sound",
    "jai-toolbox/mwe_ui",
    "jai-toolbox/networked_interpolator",
    "jai-toolbox/physically_based_rendering",
    "jai-toolbox/proof",
    "jai-toolbox/random",
    "jai-toolbox/rectangle",
    "jai-toolbox/rename",
    "jai-toolbox/section_logger",
    "jai-toolbox/serialize",
    "jai-toolbox/sort",
    "jai-toolbox/string_invocation",
    "jai-toolbox/tbx",
    "jai-toolbox/tbx_foundry",
    "jai-toolbox/tbx_fs",
    "jai-toolbox/tbx_light_baker",
    "jai-toolbox/tbx_music",
    "jai-toolbox/tbx_raytracing",
    "jai-toolbox/tbx_section_logger_visualizer",
    "jai-toolbox/temporal_binary_switch",
    "jai-toolbox/text",
    "jai-toolbox/texture_packing",
    "jai-toolbox/time",
    "jai-toolbox/turns",
    "jai-toolbox/ui",
    "jai-toolbox/utf8",
    "Jakenv/protonJai",
    "Jakenv/SnakeJai",
    "joaobzrr/jot_core",
    "joeriedel/claude-skills",
    "Josniii/aoc2025",
    "kcajeel/guessing_game",
    "kevinw/sdl-metal-example",
    "KonnorTimmons1297/code_searcher",
    "kujukuju/ArenaAllocator",
    "kujukuju/JaiBox3D",
    "kujukuju/MetaAssertDiscard",
    "kujukuju/PixelScanJai",
    "Kyn21kx/Total-Chaos-Remastered",
    "LainLayer/debugging-jai-bullshit",
    "loochio/ez",
    "loochio/ez2",
    "loochio/jeng2",
    "loochio/jeng3",
    "loochio/jeng4",
    "loochio/jeng5",
    "loochio/jeng6",
    "loochio/jeng7",
    "loochio/jengA12",
    "lukejohnson04/LeukDemo",
    "lungsin/advent-of-code",
    "lungsin/jai-cbrt",
    "lungsin/jai-color-space",
    "lungsin/jai-quine",
    "lungsin/we-have-splitwise-at-home",
    "michaelsmiller/jai-chem",
    "michaelsmiller/mystery",
    "Mike430/JaiShooter",
    "mimhufford/flipflop",
    "mohankumargupta/shortcuts",
    "MykytaRachynskyi/jai-init",
    "nahuakang/sdl3gpu",
    "neichler-digital/1brc-ai-results",
    "ninadsachania/chip-8-jai",
    "ninadsachania/elementary-cellular-automaton",
    "ninadsachania/game-of-life-jai",
    "ninadsachania/lmc",
    "ninadsachania/snake-game-jai",
    "ninadsachania/snowflake-recursion",
    "nmsobri/Ceaser-Cypher",
    "nmsobri/jai-http-server",
    "not-jakob/jai_3d_software_renderer",
    "NotStrahinja/count_friday_13ths",
    "NotStrahinja/file_hasher",
    "NotStrahinja/jaicat",
    "NotStrahinja/win9x-keygen",
    "ntaulbut/npp_jai_completion",
    "NullDonut/tm",
    "paylanon/bbfov",
    "PiggybankStudios/MyJai",
    "QCgeneral29/jai-screen-saver",
    "qiekn/image-viewer",
    "qiekn/jai-software-rasterizer",
    "qiekn/jai-software-raytracer",
    "quan-nh/jai-by-example",
    "rmtew/amiga-experiments",
    "RobotPajamas/tree-sitter-jai",
    "saalineo/Basic-Jai",
    "Sam-Hedges/Advent-of-Code-2026",
    "Sam-Hedges/Editor",
    "segcore/jai-lua",
    "segcore/jai-protobuf-timings",
    "simalei/notcurses-jai",
    "sir-pinecone/MC_Basic",
    "spvky/custom_jai_modules",
    "spvky/divine-baby",
    "spvky/entities",
    "spvky/input",
    "spvky/simpe_extended",
    "Stuart-Mouse/ImJSON",
    "Stuart-Mouse/jai-any-hash-table",
    "Stuart-Mouse/jai-code-format",
    "Stuart-Mouse/jai-convert",
    "T-a-n-d-E-m/jai_audio_decoders",
    "TheGag96/jai-egl",
    "thepauljones/number-bowl",
    "toolateralus/tali",
    "uncrumpled2/jai-system-hotkey",
    "uncrumpled2/uncrumpled-context-switcher",
    "urholaukkarinen/advent-of-code-2025",
    "weanty0/aoc",
    "WeirdBirds/Jay",
    "WeirdBirds/Jay_Render",
    "worstprgr/context-thing",
    "WZ-Wahffle/controller-fix",
    "WZ-Wahffle/gba",
    "WZ-Wahffle/n64",
    "xThuby/jai-fmodstudio",
    "xyaman/breakout",
    "xyaman/chip8-jai",
    "yasinkaraaslan/box3d-jai",
    "yudkowsky/jai-game",
    "yuugura/ctb-test",
    "yuugura/physics-engine-WHATTTTTT",
    "GufNZ/jai_parser",
    "SJBarras/gltf_parser",
    "BeattieCameron/gltf_parser",
    "BlankTiger/jai-sdl3",
    "candtechsoftware/jai-format",
    "d-hain/jai-walloc",
    "dinkelspiel/jai-sqlite",
    "Jakenv/jai-libarchive",
    "ksnnacar/enet-jai",
    "NickTsaizer/jai-sdl3",
    "olehlo/jai-format",
    "onelivesleft/Bunnymark",
    "ostef/jaison",
    "Pursche/hyperserve",
    "Pursche/wait_group",
    "qiekn/jaison",
    "reshen/jai-wavefront",
    "supplee/jai-lsp",
    "tonadr1022/jai-xml",
    "tonadr1022/vulkan-jai-binding",
    "worstprgr/jai-ctags",
    "xThuby/Aseprite_Loader",
    "xThuby/jai-sdl3",
)

DATA = main_checkout()
DEFAULT_UPSTREAM_ROOT = DATA / "corpus/upstream"
# Repositories whose newest Jai change may predate --since.
UNREVIEWED_REPOSITORIES = STAR_REPOSITORIES + RECENT_REPOSITORIES + INVENTORY_REPOSITORIES
RECENCY_EXEMPT = DEPENDENCIES + LIBRARIES + STAR_REPOSITORIES



def git(cache: Path, *args: str) -> str:
    return subprocess.check_output(
        ["git", "--git-dir", str(cache), *args], text=True, encoding="utf-8"
    ).strip()


def safe_path(path: str) -> PurePosixPath:
    p = PurePosixPath(path)
    if p.is_absolute() or ".." in p.parts or not p.parts:
        raise ValueError(f"unsafe upstream path: {path}")
    return p


def read_blobs(cache: Path, oids: list[str]):
    """Yields the content of each Git object in `oids`, in order, read from `cache` (which holds them
    after `fetch_missing_blobs`). Nothing is requested from GitHub per file."""
    if not oids:
        return
    with subprocess.Popen(
        ["git", "--git-dir", str(cache), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as proc:

        def feed() -> None:
            proc.stdin.write(b"".join(o.encode() + b"\n" for o in oids))
            proc.stdin.close()

        feeder = threading.Thread(target=feed, daemon=True)
        feeder.start()
        for oid in oids:
            header = proc.stdout.readline().split()
            if len(header) != 3 or header[1] != b"blob":
                raise ValueError(f"object missing from the cache: {oid}")
            data = proc.stdout.read(int(header[2]))
            proc.stdout.read(1)
            yield data
        feeder.join()


# Rate limits and transient server errors in a git client's message.
TRANSIENT_GIT_ERRORS = re.compile(
    r"\b(429|500|502|503|504)\b|rate limit|too many requests|timed out|could not resolve host|"
    r"connection (reset|refused)|early eof|unexpected disconnect|remote end hung up",
    re.IGNORECASE,
)
RETRY_FIRST_WAIT = 5.0
RETRY_MAX_WAIT = 120.0
RETRY_TOTAL_WAIT = 900.0


class Backoff:
    """One pause shared by every worker: when any git call is rate limited, all of them wait."""

    def __init__(self, clock=time.monotonic, sleep=time.sleep):
        self.clock, self.sleep = clock, sleep
        self.lock = threading.Lock()
        self.resume_at = 0.0

    def wait(self) -> None:
        delay = self.resume_at - self.clock()
        while delay > 0:
            self.sleep(delay)
            delay = self.resume_at - self.clock()

    def slow_down(self, seconds: float) -> None:
        with self.lock:
            self.resume_at = max(self.resume_at, self.clock() + seconds)


BACKOFF = Backoff()


def retry_after(message: str) -> float | None:
    """The delay in seconds a git error message asks for ("Retry-After: 30"), if it names one."""
    found = re.search(r"retry-after:?\s*(\d+)", message, re.IGNORECASE)
    return float(found.group(1)) if found else None


class GitNetworkError(subprocess.CalledProcessError):
    """A git command that failed, with what git said in its message: a traceback shows the command
    and exit status only, and the reason is in stderr.

    Example: `str(GitNetworkError(128, ["git", "fetch"], b"", "fatal: not our ref"))`."""

    def __str__(self) -> str:
        return f"{super().__str__()}: {str(self.stderr).strip()}"


def git_network(args: list[str], backoff: Backoff | None = None, run=None, **options) -> subprocess.CompletedProcess:
    """Runs a git command that talks to GitHub and returns it with its output captured. A rate limit
    or transient server error is a wait (the delay GitHub names, else doubling from RETRY_FIRST_WAIT,
    shared by all workers), not a failure. The command fails once the waits total RETRY_TOTAL_WAIT
    seconds, or at once for any other error.

    Example: `git_network(["git", "ls-remote", url, "HEAD"], encoding="utf-8").stdout`."""
    backoff = backoff or BACKOFF
    run = run or subprocess.run
    waited = 0.0
    delay = RETRY_FIRST_WAIT
    while True:
        backoff.wait()
        result = run(args, capture_output=True, **options)
        if result.returncode == 0:
            return result
        err = result.stderr.decode(errors="replace") if isinstance(result.stderr, bytes) else (result.stderr or "")
        if not TRANSIENT_GIT_ERRORS.search(err) or waited >= RETRY_TOTAL_WAIT:
            raise GitNetworkError(result.returncode, args, result.stdout, err)
        pause = min(retry_after(err) or delay, RETRY_MAX_WAIT)
        print(f"git is rate limited or unreachable; waiting {pause:.0f}s", flush=True)
        backoff.slow_down(pause)
        waited += pause
        delay = min(delay * 2, RETRY_MAX_WAIT)


# C-family sources a project builds its own helper libraries from (never prebuilt binaries).
NATIVE_SOURCE_SUFFIXES = (".c", ".h", ".m", ".mm", ".cpp", ".cc", ".hpp", ".inl")
# Never pinned from any repository: compiled code, object files, archives and installers.
# (Fonts, images and data files are pinned.)
BINARY_SUFFIXES = (
    ".dll", ".so", ".dylib", ".exe", ".a", ".lib", ".o", ".obj", ".bin", ".pdb", ".sys", ".node",
    ".wasm", ".jar", ".class", ".apk", ".ipa", ".msi", ".dmg", ".pkg", ".deb", ".rpm", ".app",
    ".zip", ".tar", ".gz", ".tgz", ".bz2", ".xz", ".zst", ".7z", ".rar", ".cab", ".iso", ".pyc",
    ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".epub", ".whl", ".nupkg", ".tmp",
)
# Leading bytes of executables, libraries and archives: refused even under a harmless name.
BINARY_MAGIC = (
    b"MZ", b"\x7fELF", b"\xfe\xed\xfa\xce", b"\xfe\xed\xfa\xcf", b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"!<arch>", b"PK\x03\x04", b"\x1f\x8b",
    b"\x00asm", b"7z\xbc\xaf", b"Rar!",
)
# Names of the base-library modules, as they appear in public repositories that vendor copies of them.
# A repository that vendors a copy keeps it out of the pin: the corpus holds only each project's own code.
BASE_MODULE_NAMES = frozenset(
    """Basic Math String File File_Utilities Hash_Table Hash Random Thread Process Socket Simp GL Input
    Window_Creation Window_Type Compiler Reflection Sort Unicode Command_Line Bit_Operations Bit_Array
    Bucket_Array Pool Flat_Pool Atomics System Runtime_Support Default_Allocator Memory Print_Color
    Text_File_Handler Wav_File Sound_Player Debug Check Clipboard Curl Deep_Copy Gamepad GetRect
    Jai_Lexer Keymap Machine_X64 POSIX Windows Linux X11 SDL freetype stb_image stb_image_write
    stb_image_resize stb_vorbis Vulkan ImGui Metal Objective_C MacOS_Bundler Base64 Crc md5 xxHash
    meow_hash lz4 Program_Print Iprof Treemap IntroSort RadixSort Relative_Pointers
    Remap_Context Soa SIMD Srgb Subtitles Tracy PCG Float16 Code_Visit Color_Interpolation
    Default_Metaprogram Minimal_Metaprogram Metaprogram_Plugins Bindings_Generator Generate_C_Header
    Project_Generator Windows_Registry Windows_Resources Windows_Utf8 Autorun BuildCpp Icon Ico_File
    Mail File_Watcher Debug_Info Overwriting_Allocator Unmapping_Allocator Performance_Report
    Print_Vars Rewrite Sloppy_Math Codex d3d11 d3d12 dxgi d3d_compiler dxc_compiler rpmalloc meshoptimizer
    nvtt pl_mpeg MojoShader Android iOS macOS""".split()
)


def is_forbidden_file(path: str, data: bytes | None = None) -> bool:
    """Binary artefacts: by suffix, and (once downloaded) by magic bytes."""
    name = PurePosixPath(path).name.lower()
    if name.endswith(BINARY_SUFFIXES) or re.search(r"\.so\.\d", name):
        return True
    return data is not None and data.startswith(BINARY_MAGIC)


# The same names compared without case: a vendored copy is often renamed to lower case
# (`modules/autorun.jai`, `curl/module.jai`).
BASE_MODULE_KEYS = frozenset(name.lower() for name in BASE_MODULE_NAMES)


def vendored_base_module(path: str, paths: list[str]) -> bool:
    """Whether `path` is, by its location alone, part of a vendored copy of a base-library module. Only
    the names of files and directories are looked at, compared without case:

    - a directory named after a base-library module that holds its own `module.jai` (a vendored
      copy), and everything below it;
    - a directory named after one that sits directly inside a `modules` directory, with or
      without a `module.jai` (copies often keep the module's own file names instead);
    - the single-file form of one, directly inside a `modules` directory (`modules/Basic.jai`)."""
    parts = PurePosixPath(path).parts
    for i, part in enumerate(parts[:-1]):
        if part.lower() not in BASE_MODULE_KEYS:
            continue
        if "/".join(parts[: i + 1] + ("module.jai",)) in paths:
            return True
        if i > 0 and parts[i - 1].lower() == "modules":
            return True
    stem = PurePosixPath(path).stem
    return (
        len(parts) > 1
        and parts[-2].lower() == "modules"
        and stem.lower() in BASE_MODULE_KEYS
        and path.endswith(".jai")
    )


# Directories whose names match a base-library module (without case) but that are the repository's
# own work: bindings for third-party C libraries, or a project's own parser. Reviewed by their
# place in the repository (a sokol binding next to the other sokol bindings, a module inside an
# operating system project's own `modules` directory).
OWN_MODULE_PREFIXES = {
    "colinbellino/jai-sokol-wasm-playground": ("src/modules/sokol-jai/sokol/gl/",),
    "colinbellino/sokol-jai": ("sokol/gl/", "sokol/imgui/"),
    "dlandahl/theos-2": ("kernel/modules/debug_info/",),
    "okmatija/Prizm": ("modules/tracy/",),
    "ostef/OhMyGUI": ("GL/",),
}


# Files never written to the corpus, by repository and path: listings of the official modules'
# declarations, which the clean-room rules keep out of every search and sweep.
LEFT_OUT_FILES = {
    "cbouwense/dwarfs-clone": ("tags",),
    "jai-toolbox/jaidoc": ("jai_core_api.txt", "jai_modules_api.txt"),
}


def blob_id(data: bytes) -> str:
    """The Git object id of a file's content."""
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def tree_blobs(cache: Path, revision: str, sizes: dict[str, int] | None = None) -> dict[str, str]:
    """path -> Git object id of every file at `revision` (submodules excluded). Needs no file
    contents, so it works on the blobless cache. `sizes`, when given, gets each path's size, which
    git reads from the blob itself: call `fetch_missing_blobs` first, or each blob is fetched alone."""
    blobs = {}
    flags = ["-l"] if sizes is not None else []
    for entry in git(cache, "ls-tree", "-r", *flags, "-z", revision).split("\0"):
        if entry:
            meta, path = entry.split("\t", 1)
            _mode, kind, oid, *size = meta.split()
            if kind == "blob":
                blobs[path] = oid
                if sizes is not None:
                    sizes[path] = int(size[0])
    return blobs


def select_paths(repo: str, paths: list[str], sizes: dict[str, int] | None = None) -> list[str]:
    """The files of a repository that are pinned: every file, except `LEFT_OUT_FILES`, binaries, vendored
    base-library modules, `.psd` files and files over the repository's size cap (when `sizes` says how big they are)."""
    if repo in SOURCE_PREFIXES:
        paths = [p for p in paths if p.startswith(SOURCE_PREFIXES[repo]) or "/" not in p]
    every_path = set(paths)
    return sorted(
        p
        for p in paths
        if not is_forbidden_file(p)
        and p not in LEFT_OUT_FILES.get(repo, ())
        and not (
            repo in UNREVIEWED_REPOSITORIES
            and vendored_base_module(p, every_path)
            and not p.startswith(OWN_MODULE_PREFIXES.get(repo, ()))
        )
        and not p.endswith(".psd")
        and (sizes is None or sizes.get(p, 0) <= MAX_FILE_BYTES.get(repo, DEFAULT_MAX_FILE_BYTES))
    )


def fetch_missing_blobs(cache: Path, revision: str) -> None:
    """Fetches, in one batch, the files of `revision` that the blobless cache lacks. Reading a
    missing blob's size fetches it on its own, which takes minutes for a repository of thousands
    of files; with the blobs here first, sizes come from the cache. Blobs of older commits stay
    unfetched."""
    wanted = set(tree_blobs(cache, revision).values())
    missing = [
        line[1:]
        for line in git(cache, "rev-list", "--objects", "--missing=print", "--no-object-names", revision).splitlines()
        if line.startswith("?")
    ]
    needed = [oid for oid in missing if oid in wanted]
    if needed:
        git_network(
            [
                # Without the noop negotiation the client advertises the commit it holds, and the
                # server leaves out the blobs it takes the client to have through that commit.
                "git", "--git-dir", str(cache), "-c", "fetch.negotiationAlgorithm=noop", "fetch", "--quiet", "--no-tags", "--no-write-fetch-head",
                "--recurse-submodules=no", "--filter=blob:none", "--stdin", "origin",
            ],
            # Bytes, so Windows does not turn each newline into CRLF and git read the CR as part of the id.
            input=("\n".join(needed) + "\n").encode(),
        )


def pinned_blobs(cache: Path, repo: str, revision: str) -> dict[str, str]:
    """The pinned files of `repo` at `revision` with their Git object ids. The manifest records only
    the revision: the commit fixes every file's content, and this selection fixes which files."""
    fetch_missing_blobs(cache, revision)
    sizes: dict[str, int] = {}
    blobs = tree_blobs(cache, revision, sizes)
    return {p: blobs[p] for p in select_paths(repo, list(blobs), sizes)}


def cache_dir(repo: str) -> Path:
    return shared_output_dir("cache", "upstream") / f"{repo.replace('/', '--')}.git"


CLONE_TIMEOUT = 900


def remove_tree(path: Path) -> None:
    """Delete the folder `path` and everything in it, read-only files included: Git writes its packs
    read-only and Windows refuses to delete those. A missing folder is fine.

    For example `remove_tree(cache.with_suffix(".partial"))`."""

    def make_writable_and_retry(function, failed, _error):
        os.chmod(failed, stat.S_IWRITE)
        function(failed)

    if sys.version_info >= (3, 12):
        shutil.rmtree(path, ignore_errors=not path.exists(), onexc=make_writable_and_retry)
    else:
        shutil.rmtree(path, ignore_errors=not path.exists(), onerror=make_writable_and_retry)


def clone_bare(repo: str, cache: Path) -> None:
    """Clone `repo` as the bare `cache`. A clone that stalls (a slow network) is stopped after
    CLONE_TIMEOUT seconds, and a partial clone never takes the place of the cache."""
    partial = cache.with_suffix(".partial")
    remove_tree(partial)
    git_network(
        ["git", "clone", "--bare", "--filter=blob:none", "--depth=128", f"https://github.com/{repo}.git", str(partial)],
        timeout=CLONE_TIMEOUT,
    )
    partial.rename(cache)


def remote_head(repo: str) -> str:
    """The commit `repo`'s default branch points at on GitHub now."""
    out = git_network(
        ["git", "ls-remote", f"https://github.com/{repo}.git", "HEAD"], text=True, timeout=CLONE_TIMEOUT
    ).stdout
    return out.split()[0]


def ensure_commit(repo: str, revision: str) -> Path:
    """The blobless cache of `repo`, cloned if missing and holding `revision`."""
    cache = ensure_cache(repo)
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError(f"invalid revision: {revision}")
    if subprocess.run(
        ["git", "--git-dir", str(cache), "cat-file", "-e", revision + "^{commit}"],
        capture_output=True,
    ).returncode:
        git_network(["git", "--git-dir", str(cache), "fetch", "--filter=blob:none", "--depth=128", "origin", revision])
    return cache


def gitlink_commit(consumer: str, revision: str, path: str) -> str:
    """The commit that `consumer` records at `revision` for the submodule at `path`.

    ```python
    gitlink_commit("SogoCZE/Jails", pinned_revision, "modules/jai_parser")  # a 40-digit commit id
    ```
    """
    cache = ensure_commit(consumer, revision)
    entry = git(cache, "ls-tree", revision, "--", path)
    meta = entry.split("\t", 1)[0].split()
    if len(meta) != 3 or meta[0] != "160000":
        raise ValueError(f"{consumer} records no submodule at {path} in {revision}")
    return meta[2]


def pin_revision(repo: str, pinned: dict | None, update: bool, pins: dict | None = None) -> str | None:
    """The commit to pin `repo` at: its manifest pin, or with `update` the default branch's head.
    A dependency held at a consumer's submodule commit goes to the commit the consumer's pin records,
    which is the consumer's new pin on update. `pins` is the manifest's pins by repository.
    `None`: a new repository with no fixed commit, which takes the cache's head."""
    if repo in SUBMODULE_SOURCES and (update or not pinned):
        consumer, path = SUBMODULE_SOURCES[repo]
        consumer_pin = (pins or {}).get(consumer)
        revision = pin_revision(consumer, consumer_pin, update, pins)
        if revision is None:
            revision = git(ensure_cache(consumer), "rev-parse", "HEAD")
        return gitlink_commit(consumer, revision, path)
    if update:
        return remote_head(repo)
    if pinned:
        return pinned["revision"]
    return None


def ensure_cache(repo: str) -> Path:
    """The blobless cache of `repo`, cloned if missing."""
    cache = cache_dir(repo)
    cache.parent.mkdir(parents=True, exist_ok=True)
    if not cache.exists():
        clone_bare(repo, cache)
    return cache


def refuse_excluded(repo: str, reason: str | None = None) -> None:
    """Raise when `repo` may not be in the corpus: its owner or the repository is listed in
    `docs/sources/excluded-owners.tsv`, or `reason` (from `exclusions.files_use`) says it uses jacket and
    `docs/sources/allowed-repos.tsv` does not cover it.

    ```py
    refuse_excluded("owner/repo")  # before cloning
    ```
    """
    listed = f"https://github.com/{repo}" in exclusions.Exclusions(exclusions.load_owners())
    if listed or (reason and not exclusions.allowed_entry(repo, reason, exclusions.load_allowed())):
        why = "listed in docs/sources/excluded-owners.tsv" if listed else f"{reason}: add it to docs/sources/excluded-owners.tsv"
        raise ValueError(f"{repo} used jacket and stays out of the corpus ({why})")


def commit_stamp(stamp: str) -> str:
    """git's `%cI` date in the manifest's form: newer git writes UTC as `Z`, older as `+00:00`.

    ```
    commit_stamp("2026-01-02T03:04:05+00:00")  # "2026-01-02T03:04:05Z"
    ```
    """
    return stamp.removesuffix("+00:00") + "Z" if stamp.endswith("+00:00") else stamp


def fetch(repo: str, since: datetime, pinned: dict | None = None, update: bool = False, pins: dict | None = None) -> dict:
    refuse_excluded(repo)
    key = repo.replace("/", "--")
    cache = ensure_cache(repo)
    # Existing manifest pins win even on a machine with no cache, unless `update` moves them.
    revision = pin_revision(repo, pinned, update, pins) or git(cache, "rev-parse", "HEAD")
    cache = ensure_commit(repo, revision)
    stamp = git(cache, "log", "-1", "--format=%cI", revision, "--", "*.jai")
    if not stamp and repo in DEPENDENCIES + LIBRARIES:
        stamp = git(
            cache, "log", "-1", "--format=%cI", revision
        )  # native-only dependency (no .jai files)
    if not stamp:
        raise ValueError(f"no Jai source changes in 128 commits: {repo}")
    source_date = datetime.fromisoformat(stamp.replace("Z", "+00:00"))
    stamp = commit_stamp(stamp)
    record = {
        "repository": repo,
        "revision": revision,
        "latest_jai_change": stamp,
        "source_of_truth": f"https://github.com/{repo}/tree/{revision}",
    }
    if source_date < since and repo not in RECENCY_EXEMPT:
        return record | {"selection": "stale-excluded", "file_count": 0}
    blobs = pinned_blobs(cache, repo, revision)
    # A commit the manifest does not hold yet is checked for jacket before any of it reaches the corpus.
    if not pinned or pinned.get("revision") != revision:
        paths = sorted(blobs)
        contents = read_blobs(cache, [blobs[p] for p in paths])
        refuse_excluded(repo, exclusions.files_use((path, lambda data=data: data) for path, data in zip(paths, contents)))
    destination = upstream_root() / key

    refused: list[str] = []
    stale = []
    for path in sorted(blobs):
        target = destination.joinpath(*safe_path(path).parts)
        if not (target.is_file() and blob_id(target.read_bytes()) == blobs[path]):
            stale.append(path)
    # The files come from the cache, which already holds the pinned commit's blobs.
    for path, data in zip(stale, read_blobs(cache, [blobs[p] for p in stale])):
        if is_forbidden_file(path, data):
            # A binary under a plain name (an executable without a suffix): never written.
            refused.append(path)
            continue
        if blob_id(data) != blobs[path]:
            raise ValueError(f"cache object differs from its id: {repo}/{path}")
        target = destination.joinpath(*safe_path(path).parts)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    remove_unpinned(destination, set(blobs) - set(refused))
    for path in sorted(refused):
        print(f"{repo}: binary content left out: {path}", flush=True)
    return record | {"selection": "recent-source", "file_count": len(blobs) - len(refused)}


def remove_unpinned(destination: Path, keep: set[str]) -> None:
    """Delete what is in `destination` but not in `keep` (paths relative to it, `/`-separated): build
    outputs and other leftovers, so the folder is the pinned tree. Module links (symlinks) stay, and
    the folders they point into are never entered."""
    for folder, dirnames, filenames in os.walk(destination, topdown=False):
        here = Path(folder)
        for name in filenames:
            path = here / name
            if not path.is_symlink() and path.relative_to(destination).as_posix() not in keep:
                path.unlink()
        for name in dirnames:
            path = here / name
            if not path.is_symlink() and not any(path.iterdir()):
                path.rmdir()


# Windows: "A required privilege is not held by the client" (creating a symlink).
ERROR_PRIVILEGE_NOT_HELD = 1314


def link_target(path: Path, target: Path) -> str:
    """The text a symlink at `path` records for `target`: relative, so the link survives the checkout moving, except
    across Windows drives (`D:` to `C:`), where only the absolute path can name the target."""
    target, folder = target.resolve(), path.parent.resolve()
    if os.path.splitdrive(str(target))[0].lower() != os.path.splitdrive(str(folder))[0].lower():
        return str(target)
    return os.path.relpath(target, folder)


def make_junction(path: Path, target: Path) -> None:
    """Make `path` a Windows directory junction to `target`, which needs no privilege."""
    subprocess.run(["cmd", "/c", "mklink", "/J", str(path), str(target)], check=True, capture_output=True)


def link_folder(path: Path, target: Path, junction: bool = False) -> None:
    """Point `path` at the folder `target` with a symlink (see `link_target`). Windows refuses symlinks without
    Developer Mode or elevation, so there it holds a copy of the folder instead: a junction would record the
    absolute host path, which dangles once the checkout is mapped or moved elsewhere. A scratch folder that
    lives and dies on this machine passes `junction=True` and gets that junction, so linking every corpus
    repository into it costs nothing.

    For example `link_folder(work / "owner--repo", UPSTREAM / "owner--repo", junction=True)`."""
    if path.is_symlink():
        path.unlink()
    elif path.is_dir():
        try:
            os.rmdir(path)  # a junction from an earlier run
        except OSError:
            remove_tree(path)  # a copy from an earlier run
    elif path.exists():
        path.unlink()
    try:
        path.symlink_to(link_target(path, target), target_is_directory=True)
    except OSError as error:
        if getattr(error, "winerror", None) != ERROR_PRIVILEGE_NOT_HELD:
            raise
        if junction:
            make_junction(path, target)
        else:
            shutil.copytree(target, path)


def report_unfetched(repo: str, error: Exception) -> None:
    """One line naming the repository and the last thing git or the fetcher said about it; on GitHub
    Actions also as an error annotation of the run."""
    said = str(error).strip()
    reason = said.splitlines()[-1] if said else type(error).__name__
    print(f"{repo}: not fetched: {said or reason}", flush=True)
    if os.environ.get("GITHUB_ACTIONS"):
        print(f"::error title=upstream repository not fetched::{repo}: {reason}", flush=True)


def main() -> None:
    # A deleted or private repository makes git ask for a password; fail with its message instead.
    os.environ.setdefault("GIT_TERMINAL_PROMPT", "0")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--since",
        default="2025-10-01",
        help="minimum Jai source modification date (UTC); STAR_REPOSITORIES, DEPENDENCIES and LIBRARIES are exempt",
    )
    parser.add_argument(
        "--only",
        nargs="+",
        metavar="OWNER/REPO",
        help="fetch just these repositories (`_modules` stands for the libraries linked there); "
        "their manifest records are replaced, the others are kept",
    )
    parser.add_argument(
        "--update",
        action="store_true",
        help="move each selected pin to the latest commit of the repository's default branch",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        default=1,
        help="repositories fetched at once (default 1)",
    )
    args = parser.parse_args()
    since = datetime.fromisoformat(args.since).replace(tzinfo=timezone.utc)
    manifest = ROOT / "corpus/upstreams.json"
    old = json.loads(manifest.read_text(encoding="utf-8")) if manifest.exists() else {"projects": []}
    pins = {p["repository"]: p for p in old["projects"]}
    projects = []
    wanted = None
    if args.only:
        wanted = set(args.only)
        if "_modules" in wanted:
            wanted |= {
                t.replace("--", "/", 1)
                for line, t in MODULE_LINKS
                if line.startswith("_modules/")
            }
        # Submodule mount points name their targets (Jails needs jaison and jai_parser).
        for link, target in MODULE_LINKS:
            if link.split("/")[0].replace("--", "/", 1) in wanted:
                wanted.add(target.split("/")[0].replace("--", "/", 1))
    selected = [
        repo
        for repo in REPOSITORIES + DEPENDENCIES + LIBRARIES + STAR_REPOSITORIES + RECENT_REPOSITORIES + INVENTORY_REPOSITORIES
        if wanted is None or repo in wanted
    ]

    def fetch_one(repo: str) -> tuple[str, dict | None, Exception | None]:
        try:
            record = fetch(repo, since, pins.get(repo), args.update, pins)
            # The hand-edited lists stay with the repository's entry.
            kept = {k: pins[repo][k] for k in ("cases", "smoke") if repo in pins and k in pins[repo]}
            return repo, record | kept, None
        except Exception as error:  # reported by name below; the other repositories are still fetched
            return repo, None, error

    failed = []
    with ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        for repo, record, error in pool.map(fetch_one, selected):
            if error is not None:
                failed.append(repo)
                report_unfetched(repo, error)
                if repo in pins:
                    projects.append(pins[repo])  # its pin, cases and checks stay in the manifest
                continue
            projects.append(record)
            print(
                f"{repo}: {record['selection']}, {record['file_count']} text files at {record['revision']}",
                flush=True,
            )
    upstream = upstream_root()
    mark_upstream_standalone(upstream)
    # Module links are relative to the default root; another root holds only its own repositories.
    links = MODULE_LINKS if upstream == DEFAULT_UPSTREAM_ROOT else ()
    for link, target in links:
        path = upstream / link
        # A repository that was not fetched gets no link: neither an empty folder in its place nor a
        # link to a folder that is not there.
        if not (
            (upstream / target).exists()
            and (
                link.startswith("_") or "/" not in link or (upstream / link.split("/")[0]).exists()
            )
        ):
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        link_folder(path, upstream / target)
    if wanted is not None:
        # Records of the repositories fetched now replace theirs; the rest of the manifest stays.
        merged = {p["repository"]: p for p in old["projects"]}
        merged.update({p["repository"]: p for p in projects})
        projects = list(merged.values())
    upstream_manifest.save({"format": 3, "minimum_source_date": since.isoformat(), "projects": projects}, manifest)
    if failed:
        print(f"not fetched ({len(failed)}): {', '.join(failed)}", flush=True)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
