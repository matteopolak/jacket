import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
FOLDER = ROOT / "stdlib/POSIX/declarations"
CPUS = ["x64", "x86", "arm", "arm64", "powerpc64", "s390x"]

DEFINITION = re.compile(r"^\s*([A-Za-z_]\w*)\s*::")
# A name used as a type, value or callee: not a member or parameter being declared (`name:`), not behind a `.` or a `,`
# (`cast,trunc`).
WORD = re.compile(r"(?<![\w.,])([A-Za-z_]\w*)(?!\w)(?!\s*:(?!:))")


def without_comments_and_strings(text):
    text = re.sub(r"//[^\n]*", "", text)
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.DOTALL)
    return re.sub(r'"(?:\\.|[^"\\])*"', '""', text)


def scan(text):
    """The names declared at file scope (also inside the `#if` blocks, not inside a record or an enum), the names
    declared anywhere, and the names used with whether each use is at file scope."""
    top, anywhere, uses, nesting = set(), set(), [], []

    for line in without_comments_and_strings(text).splitlines():
        stripped = line.strip()

        if stripped.startswith("}") and nesting:
            nesting.pop()

        at_file_scope = all(kind == "if" for kind in nesting)
        match = DEFINITION.match(line)

        if match:
            anywhere.add(match.group(1))

            if at_file_scope:
                top.add(match.group(1))

        # What follows `::` is the value; what comes before it is the name being declared.
        uses.extend(
            (name, at_file_scope)
            for name in WORD.findall(line[match.end() :] if match else line)
        )

        if stripped.endswith("{"):
            nesting.append(
                "if" if re.match(r"(\}\s*)?(else\s+)?#if\b", stripped) else "other"
            )

    return top, anywhere, uses


def definitions(text):
    return scan(text)[0]


class PosixCore(unittest.TestCase):
    """`internal/bindings/posix-core` loads the `core` file alone, so it may name nothing that only the module's own
    file declares."""

    def test_the_core_file_names_only_what_it_declares_or_the_language_provides(self):
        for cpu in CPUS:
            top, anywhere, uses = scan((FOLDER / f"linux-{cpu}-core.jai").read_text())
            only_own = definitions((FOLDER / f"linux-{cpu}.jai").read_text()) - top
            # A name inside a record or an enum may be one of its own members.
            missing = sorted(
                {
                    name
                    for name, file_scope in uses
                    if name in only_own and (file_scope or name not in anywhere)
                }
            )
            self.assertEqual(
                missing,
                [],
                f"linux-{cpu}-core.jai names declarations of linux-{cpu}.jai",
            )

    def test_the_modules_every_program_loads_import_the_core_alone(self):
        # Basic, the allocators and the threads are in every program's prelude: one of them importing the whole of
        # `posix-api` would make every program parse the declarations that `posix-core` leaves out.
        for folder in [
            "Basic",
            "Shared_Memory_Channel",
            "Unmapping_Allocator",
            "internal/allocation",
            "internal/thread",
        ]:
            for file in (ROOT / "stdlib" / folder).rglob("*.jai"):
                if "tests" in file.relative_to(ROOT / "stdlib").parts:
                    continue
                self.assertNotIn(
                    'internal/bindings/posix-api"',
                    file.read_text(),
                    str(file.relative_to(ROOT)),
                )


if __name__ == "__main__":
    unittest.main()
