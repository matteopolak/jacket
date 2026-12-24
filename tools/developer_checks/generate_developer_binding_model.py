#!/usr/bin/env python3
"""Generate the libclang bindings of Bindings_Generator from the clang-c headers of the LLVM SDK.

    python3 tools/developer_checks/generate_developer_binding_model.py [--check] [--formatter <jaifmt>]

The SDK's clang parses `clang-c/Index.h` (which includes the other public clang-c headers it needs) and
dumps its declarations as JSON. Every enum, struct, typedef and function declared in those headers becomes
a Jai declaration, except procedures that take Apple blocks. The procedures the generator itself calls go to
native-parser-api.jai and the types they reach to native-parser-model.jai; the rest of the public API goes
to native-extended-api.jai and native-extended-model.jai.

Translation rules:
- An enum's members drop the prefix they all share up to an underscore (`CXCursor_StructDecl` becomes
  `CXCursorKind.StructDecl`). Enums whose name ends in `Flags` are `enum_flags`.
- C gives an enum `unsigned int` storage on Unix when no member is negative, and `int` on Windows, so such
  enums use `Native_Unsigned_Enum`.
- `long` and `unsigned long` are 64 bits on Unix and 32 bits on Windows (`Native_Long`, `Native_Unsigned_Long`).
- Parameters without a name in the header are named `arg<N>`; names that are Jai keywords get a trailing `_`.
"""

import json
from pathlib import Path
import re
import subprocess
import tempfile

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_bindings
from generators.jai_codegen import emit_generated, generator_parser
from toolkit.repo import ROOT

OUTPUTS = [
    "stdlib/Bindings_Generator/native-parser-model.jai",
    "stdlib/Bindings_Generator/native-parser-api.jai",
    "stdlib/Bindings_Generator/native-extended-model.jai",
    "stdlib/Bindings_Generator/native-extended-api.jai",
]
FORMATTED = True

MODULE = ROOT / "stdlib/Bindings_Generator"
# The libclang names that programs using Bindings_Generator read; every other declaration is private to the module.
PUBLIC = {"CXFile", "clang_getCString", "clang_disposeString", "clang_getFileName"}
LIBRARY = '#library "../internal/developer-tools/generator_platform"; @native(packaged)'
# The functions the helper library forwards to the machine's libclang (generator-platform-libclang.c).
FORWARDED = ROOT / "stdlib/internal/developer-tools/generator-platform-libclang-symbols.h"

# The libclang procedures Bindings_Generator calls while it reads headers.
PARSER_FUNCTIONS = """
clang_createIndex clang_createIndexWithOptions clang_disposeIndex clang_parseTranslationUnit2
clang_disposeTranslationUnit clang_getTranslationUnitCursor clang_visitChildren clang_getCursorType
clang_getCursorSpelling clang_getCString clang_disposeString clang_Type_getSizeOf clang_Type_getAlignOf
clang_getTypeSpelling clang_getResultType clang_getArgType clang_getNumArgTypes clang_Cursor_getNumArguments
clang_Cursor_getArgument clang_getEnumDeclIntegerType clang_getEnumConstantDeclValue
clang_getEnumConstantDeclUnsignedValue clang_getNumDiagnostics clang_getDiagnostic clang_disposeDiagnostic
clang_formatDiagnostic clang_defaultDiagnosticDisplayOptions clang_getDiagnosticSeverity
clang_getDiagnosticSpelling clang_getDiagnosticLocation clang_getDiagnosticNumFixIts clang_getDiagnosticFixIt
clang_getDiagnosticNumRanges clang_getDiagnosticRange clang_getCursorLocation clang_Location_isFromMainFile
clang_Location_isInSystemHeader clang_getSpellingLocation clang_getFileName clang_getCursorSemanticParent
clang_getTypedefDeclUnderlyingType clang_getCanonicalType clang_getPointeeType clang_getTypeDeclaration
clang_getArrayElementType clang_getArraySize clang_Cursor_getOffsetOfField clang_isCursorDefinition
clang_isConstQualifiedType clang_isVolatileQualifiedType clang_isFunctionTypeVariadic clang_Cursor_isBitField
clang_getFieldDeclBitWidth clang_getCursorExtent clang_getRangeStart clang_getRangeEnd
clang_Cursor_getRawCommentText clang_getCursorDefinition clang_Cursor_isNull clang_tokenize clang_disposeTokens
clang_getTokenKind clang_getTokenSpelling clang_getTokenLocation clang_getTokenExtent clang_annotateTokens
clang_getCursor clang_getCursorKind clang_equalCursors clang_Cursor_Evaluate clang_EvalResult_getKind
clang_EvalResult_getAsInt clang_EvalResult_getAsLongLong clang_EvalResult_isUnsignedInt
clang_EvalResult_getAsUnsigned clang_EvalResult_getAsDouble clang_EvalResult_dispose clang_isExpression
clang_getFile clang_getFileContents clang_getNullCursor clang_free
clang_VirtualFileOverlay_create clang_VirtualFileOverlay_addFileMapping
clang_VirtualFileOverlay_setCaseSensitivity clang_VirtualFileOverlay_writeToBuffer
clang_VirtualFileOverlay_dispose clang_ModuleMapDescriptor_create
clang_ModuleMapDescriptor_setFrameworkModuleName clang_ModuleMapDescriptor_setUmbrellaHeader
clang_ModuleMapDescriptor_writeToBuffer clang_ModuleMapDescriptor_dispose
""".split()

SCALARS = {
    "void": "void", "char": "u8", "signed char": "s8", "unsigned char": "u8", "_Bool": "bool",
    "short": "s16", "unsigned short": "u16", "int": "s32", "unsigned int": "u32", "unsigned": "u32",
    "long": "Native_Long", "unsigned long": "Native_Unsigned_Long",
    "long long": "s64", "unsigned long long": "u64", "float": "float32", "double": "float64",
    "size_t": "u64", "time_t": "time_t",
}
JAI_KEYWORDS = {"cast", "context", "defer", "else", "enum", "for", "if", "inline", "it", "null", "return",
                "string", "struct", "type", "union", "using", "while", "case", "break", "continue", "size_of",
                "type_of", "true", "false", "xx", "push_context", "remove", "operator", "interface"}


class GenError(Exception):
    pass


def ast(prefix):
    """The top-level declarations of the public clang-c headers, in header order, with their header text."""
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / "libclang.c"
        source.write_text("#include <clang-c/Index.h>\n", encoding="utf-8")
        # Blocks are on so the headers declare their block types on every host, not only where clang enables
        # them by default (Apple targets); the procedures that take them are then left out everywhere.
        dump = subprocess.run([str(prefix / "bin/clang"), "-I", str(prefix / "include"), "-fsyntax-only", "-fblocks",
                               "-Xclang", "-ast-dump=json", str(source)],
                              capture_output=True, text=True, check=True, encoding="utf-8").stdout
    current = None
    found = []
    for node in json.loads(dump)["inner"]:
        location = node.get("loc", {})
        current = location.get("file") or location.get("spellingLoc", {}).get("file") or current
        if current and "/clang-c/" in current and not node.get("isImplicit"):
            found.append((Path(current), node))
    return found


def jai_name(name):
    return name + "_" if name in JAI_KEYWORDS else name


class Translator:
    def __init__(self, nodes):
        self.nodes = nodes
        self.texts = {}
        self.anonymous = {}  # id of an unnamed enum/struct -> the typedef that names it
        self.blocks = set()  # typedefs of Apple block types, which have no Jai form
        for _, node in nodes:
            if node["kind"] == "TypedefDecl":
                owned = owned_tag(node)
                if owned:
                    self.anonymous[owned["id"]] = node["name"]

    def header_text(self, path, node):
        if path not in self.texts:
            self.texts[path] = path.read_bytes()
        span = node["range"]
        start = span["begin"].get("offset", span["begin"].get("spellingLoc", {}).get("offset"))
        end = span["end"].get("offset", span["end"].get("spellingLoc", {}).get("offset"))
        return self.texts[path][start:end + span["end"].get("tokLen", 1)].decode()

    def type(self, spelling):
        """The Jai spelling of a C type."""
        text = re.sub(r"\b(const|volatile|restrict)\b", "", spelling)
        text = re.sub(r"\b(struct|enum|union)\s+", "", text)
        text = " ".join(text.split())
        if "(*)" in text:
            result, params = re.match(r"^(.*?)\s*\(\*\)\s*\((.*)\)$", text).groups()
            return self.procedure_type(result, [p for p in split_params(params)], [])
        array = re.match(r"^(.*?)\s*\[(\d+)\]$", text)
        if array:
            return f"[{array.group(2)}] {self.type(array.group(1))}"
        stars = 0
        while text.endswith("*"):
            stars += 1
            text = text[:-1].strip()
        base = SCALARS.get(text, text)
        if re.search(r"[^A-Za-z0-9_]", base):
            raise GenError(f"unsupported C type: {spelling}")
        return "*" * stars + base

    def procedure_type(self, result, params, names):
        if params == ["void"]:
            params = []
        args = []
        for index, param in enumerate(params):
            name = jai_name(names[index]) if index < len(names) and names[index] else f"arg{index}"
            args.append(f"{name}: {self.type(param)}")
        return f"#type ({', '.join(args)}) -> {self.type(result)} #c_call"

    def enum(self, name, node):
        members, value = [], -1
        for constant in node.get("inner", []):
            if constant["kind"] != "EnumConstantDecl":
                continue
            given = find_value(constant)
            value = int(given) if given is not None else value + 1
            members.append((constant["name"], value))
        if not members:
            raise GenError(f"empty enum: {name}")
        stripped = strip_prefix([member for member, _ in members])
        flags = name.endswith("Flags")
        negative = any(v < 0 for _, v in members)
        storage = "s32" if negative else "Native_Unsigned_Enum"
        lines = [f"{name} :: {'enum_flags' if flags else 'enum'} {storage} {{"]
        for (_, v), short in zip(members, stripped):
            lines.append(f"    {short} :: {v};")
        lines.append("}")
        return "\n".join(lines)

    def struct(self, name, path, node):
        fields = [f for f in node.get("inner", []) if f["kind"] == "FieldDecl"]
        if not node.get("completeDefinition"):
            return f"{name} :: struct {{}}"
        lines = [f"{name} :: struct {{"]
        bits, storage_line = [], None
        for field in fields:
            spelling = field["type"].get("qualType")
            if field.get("isBitfield"):
                if storage_line is not None and lines[-1] is not None:
                    raise GenError(f"{name} has more than one run of bit fields")
                if storage_line is None:
                    storage_line = len(lines)
                    lines.append(None)
                bits.append((field.get("name"), int(find_value(field))))
                continue
            lines.append(f"    {jai_name(field['name'])}: {self.type(spelling)};")
        if bits:
            # Jai has no bit fields: a run of C bit fields is one integer (see binding-native-options.jai).
            total = sum(width for _, width in bits)
            storage = next((t for t, size in (("u8", 8), ("u16", 16), ("u32", 32)) if total <= size), None)
            if storage is None:
                raise GenError(f"bit fields of {name} need more than 32 bits")
            lines[storage_line] = f"    __bitfield: {storage}; // Bit fields from the lowest bit: " + ", ".join(
                f"{field or 'unnamed'} ({width})" for field, width in bits) + "."
        lines.append("}")
        return "\n".join(lines)

    def typedef(self, path, node):
        name = node["name"]
        if owned_tag(node):
            return None  # Declared under the typedef's name by its enum or struct.
        spelling = node["type"]["qualType"]
        if "^" in spelling:
            self.blocks.add(name)
            return None
        target = re.sub(r"\b(struct|enum|union)\s+", "", spelling).strip()
        if target == name:
            return None  # `typedef struct X X;`: the struct already has the name.
        if "(*)" in spelling:
            text = self.header_text(path, node)
            names = param_names(text)
            result, params = re.match(r"^(.*?)\s*\(\*\)\s*\((.*)\)$", " ".join(
                re.sub(r"\b(const|volatile)\b", "", spelling).split())).groups()
            return f"{name} :: {self.procedure_type(result, split_params(params), names)};"
        return f"{name} :: {self.type(spelling)};"

    def function(self, node):
        spelling = node["type"]["qualType"]
        params = [p for p in node.get("inner", []) if p["kind"] == "ParmVarDecl"]
        if "^" in spelling or any(re.search(r"\b(" + "|".join(self.blocks) + r")\b", p["type"]["qualType"])
                                  for p in params if self.blocks):
            return None  # Takes an Apple block.
        result = re.match(r"^(.*?)\s*\(", spelling).group(1)
        args = []
        for index, param in enumerate(params):
            args.append(f"{jai_name(param.get('name') or f'arg{index}')}: {self.type(param['type']['qualType'])}")
        if node.get("variadic"):
            raise GenError(f"variadic procedure: {node['name']}")
        return f"{node['name']} :: ({', '.join(args)}) -> {self.type(result)} #foreign libclang;"


def owned_tag(node):
    """The unnamed enum or struct a typedef declares in place, or None."""
    inner = node.get("inner", [{}])[0]
    if "ownedTagDecl" in inner:
        return inner["ownedTagDecl"]
    return inner["decl"] if inner.get("isTagOwned") and not inner["decl"].get("name") else None


def find_value(node):
    """The constant value clang computed for an enum initializer or bit-field width, or None."""
    for child in node.get("inner", []):
        if "value" in child:
            return child["value"]
        found = find_value(child)
        if found is not None:
            return found
    return None


def split_params(text):
    params, depth, start = [], 0, 0
    for index, char in enumerate(text):
        depth += char == "("
        depth -= char == ")"
        if char == "," and depth == 0:
            params.append(text[start:index].strip())
            start = index + 1
    if text[start:].strip():
        params.append(text[start:].strip())
    return params


def param_names(text):
    """The parameter names in the header text of a function-pointer typedef."""
    params = text[text.rindex("(") + 1:text.rindex(")")]
    names = []
    for param in split_params(params):
        match = re.search(r"([A-Za-z_]\w*)\s*$", param)
        word = match.group(1) if match else None
        type_only = word is None or re.fullmatch(r"[\w\s]+", param) and len(param.split()) == 1
        names.append(None if type_only or word in SCALARS else word)
    return names


def strip_prefix(names):
    """`names` without the prefix they all share, cut after an underscore."""
    if len(names) == 1:
        cut = names[0].find("_") + 1
        return [names[0][cut:] if cut and re.match(r"[A-Za-z]", names[0][cut:]) else names[0]]
    common = names[0]
    for name in names[1:]:
        while not name.startswith(common):
            common = common[:-1]
    cut = common.rfind("_") + 1
    while cut and not all(re.match(r"[A-Za-z_]", name[cut:]) and name[cut:] for name in names):
        cut = common.rfind("_", 0, cut - 1) + 1
    return [name[cut:] for name in names]


def referenced(text):
    return set(re.findall(r"\b(CX\w+)\b", text))


def generate(prefix):
    nodes = ast(prefix)
    translator = Translator(nodes)
    types, functions, order = {}, {}, []
    for path, node in nodes:
        kind = node["kind"]
        if kind == "EnumDecl":
            name = node.get("name") or translator.anonymous.get(node["id"])
            if not name:
                text = "\n".join(f"{c['name']} :: {find_value(c)};" for c in node.get("inner", []))
                raise GenError("unnamed enum without a typedef: " + text[:80])
            types[name] = translator.enum(name, node)
            order.append(name)
        elif kind == "RecordDecl":
            name = node.get("name") or translator.anonymous.get(node["id"])
            if name in types and not node.get("completeDefinition"):
                continue
            types[name] = translator.struct(name, path, node)
            if name not in order:
                order.append(name)
        elif kind == "TypedefDecl":
            text = translator.typedef(path, node)
            if text and node["name"] not in types:
                types[node["name"]] = text
                order.append(node["name"])
        elif kind == "FunctionDecl":
            text = translator.function(node)
            if text:
                functions[node["name"]] = text
    missing = [name for name in PARSER_FUNCTIONS if name not in functions]
    if missing:
        raise GenError(f"libclang procedures the generator calls are missing from the headers: {missing}")

    # The parser model is every type the parser procedures reach, followed transitively.
    wanted, pending = set(), set()
    for name in PARSER_FUNCTIONS:
        pending |= referenced(functions[name])
    while pending:
        name = pending.pop()
        if name in types and name not in wanted:
            wanted.add(name)
            pending |= referenced(types[name]) - wanted

    version = {}
    index_h = (prefix / "include/clang-c/Index.h").read_text(encoding="utf-8")
    for part in ("MAJOR", "MINOR"):
        version[part] = re.search(rf"#define CINDEX_VERSION_{part} (\d+)", index_h).group(1)

    source = "the clang-c headers of the LLVM SDK"
    head = f"// Generated from {source} by tools/developer_checks/generate_developer_binding_model.py.\n\n"

    def split(names, texts):
        public = [texts[name] for name in names if name in PUBLIC]
        private = [texts[name] for name in names if name not in PUBLIC]
        return public, private

    def scoped(public, private, tail=""):
        parts = list(public)
        parts.append("#scope_module")
        parts += private
        return "\n\n".join(part for part in parts if part) + tail

    helpers = (
        "// C enums without negative members have unsigned storage on Unix and signed storage on Windows.\n"
        "Native_Unsigned_Enum :: #ifx OS == .WINDOWS then s32 else u32;\n"
        "// C `long`: 64 bits on Unix, 32 bits on Windows.\n"
        "Native_Long :: #ifx OS == .WINDOWS then s32 else s64;\n"
        "Native_Unsigned_Long :: #ifx OS == .WINDOWS then u32 else u64;")
    public, private = split([name for name in order if name in wanted], types)
    parser_model = head + scoped(public, [helpers] + private) + "\n"
    public, private = split([name for name in order if name not in wanted], types)
    extended_model = head + scoped(public, private) + "\n"
    public, private = split([name for name in functions if name in PARSER_FUNCTIONS], functions)
    parser_api = head + scoped(["\n".join(public)], [f"CINDEX_VERSION_MAJOR :: {version['MAJOR']};\nCINDEX_VERSION_MINOR :: {version['MINOR']};", "\n".join(private)],
                               f"\n\n#scope_file\n\nlibclang :: {LIBRARY}\n")
    public, private = split([name for name in functions if name not in PARSER_FUNCTIONS], functions)
    extended_api = head + scoped(["\n".join(public)] if public else [], ["\n".join(private)],
                                 "\n\n#scope_file\n\n#if OS == .WINDOWS {\n    time_t :: s64;\n} else {\n    POSIX :: #import \"POSIX\";\n"
                                 "    time_t :: POSIX.time_t;\n}\n\nlibclang :: " + LIBRARY + "\n")
    return {
        "native-parser-model.jai": parser_model,
        "native-parser-api.jai": parser_api,
        "native-extended-model.jai": extended_model,
        "native-extended-api.jai": extended_api,
    }


def forwarded(outputs):
    r"""The list of the functions `outputs` declare, for the helper library to forward.

    >>> forwarded({"a.jai": "clang_b :: () #foreign libclang;\nclang_a :: () #foreign libclang;\n"})
    '// Generated by tools/developer_checks/generate_developer_binding_model.py.\nGP_CLANG(clang_a)\nGP_CLANG(clang_b)\n'
    """
    names = sorted({name for text in outputs.values()
                    for name in re.findall(r"^(clang_\w+) ::.*#foreign libclang;", text, re.M)})
    lines = ["// Generated by tools/developer_checks/generate_developer_binding_model.py."]
    lines += [f"GP_CLANG({name})" for name in names]
    return "\n".join(lines) + "\n"


def main():
    args = generator_parser(__doc__.splitlines()[0]).parse_args()
    try:
        outputs = generate(build_developer_bindings.llvm_prefix())
    except GenError as error:
        raise SystemExit(f"generate_developer_binding_model: {error}")
    for name, text in outputs.items():
        emit_generated(MODULE / name, text, args.formatter, args.check)
    listed = forwarded(outputs)
    if args.check:
        if FORWARDED.read_text(encoding="utf-8") != listed:
            raise SystemExit(f"{FORWARDED} is stale; run {Path(__file__).name}")
    else:
        FORWARDED.write_text(listed, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
