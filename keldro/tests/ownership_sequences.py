"""Exhaustive length-three traces over two string owners. Requires Python 3.10+."""

import argparse
import itertools
import os
import subprocess
import tempfile
from pathlib import Path

PRELUDE = """@bake(std.io)
declare sink(x:string) {}
declare peek(x:ref string) { io.println(x) }
declare edit(y:ref mut string) { y = "E" }
"""

# Source operation, required live binding, transition on observable contents.
# None represents a moved binding. Clones copy contents but preserve the source.
OPERATIONS = [
    ("x = y", "y", lambda x, y: (y, None)),
    ("y = x", "x", lambda x, y: (None, x)),
    ("x = x", "x", lambda x, y: (x, y)),
    ("x = y.clone()", "y", lambda x, y: (y, y)),
    ('x = "C"', None, lambda x, y: ("C", y)),
    ('y = "D"', None, lambda x, y: (x, "D")),
    ("sink(x)", "x", lambda x, y: (None, y)),
    ("peek(ref x)", "x", lambda x, y: (x, y)),
    ("edit(ref mut y)", "y", lambda x, y: (x, "E")),
]


def check_mir(driver, source, body, accepted):
    source.write_text(PRELUDE + "declare main() { " + body + " }")
    env = dict(os.environ, KELDRO_SOURCE=str(source), KELDRO_MIR="1")
    env.pop("KELDRO_AST_ONLY", None)
    dump = subprocess.check_output([driver], env=env, text=True)
    if accepted:
        if " Entry " not in dump:
            raise AssertionError(f"{body} expected valid MIR, got {dump}")
    elif not dump.startswith("Error ") or "moved" not in dump:
        raise AssertionError(f"{body} expected a move diagnostic, got {dump}")


def exercise(compiler, directory, valgrind, mir_driver=None):
    source = directory / "sequence.b"
    binary = directory / "sequences"
    valid, expected = [], []
    rejected = 0
    for steps in itertools.product(OPERATIONS, repeat=3):
        x, y = "A", "B"
        output = []
        body = 'var x = "A"; var y = "B"; ' + "; ".join(op for op, _, _ in steps)
        for op, required, transition in steps:
            if required and {"x": x, "y": y}[required] is None:
                source.write_text(PRELUDE + "declare main() { " + body + " }")
                result = subprocess.run([compiler, "check", source], capture_output=True, text=True)
                message = f"use of moved binding '{required}'"
                if result.returncode != 1 or message not in result.stderr:
                    raise AssertionError(f"{body} expected {message}, got {result.stderr}")
                if mir_driver:
                    check_mir(mir_driver, source, body, False)
                rejected += 1
                break
            if op == "peek(ref x)":
                output.append(x)
            x, y = transition(x, y)
        else:
            for name, value in (("x", x), ("y", y)):
                if value is not None:
                    body += f"; io.println({name})"
                    output.append(value)
            if mir_driver:
                check_mir(mir_driver, source, body, True)
            valid.append(f"declare case{len(valid)}() {{ {body} }}")
            expected.extend(output)

    # Compile all valid traces together, each with independent function scope.
    calls = "; ".join(f"case{i}()" for i in range(len(valid)))
    source.write_text(PRELUDE + "\n".join(valid) + f"\ndeclare main() {{ {calls} }}")
    subprocess.run([compiler, "build", source, "-o", binary], check=True)
    command = [binary]
    if valgrind:
        command = ["valgrind", "--leak-check=full", "--error-exitcode=99", binary]
    result = subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True)
    if result.stdout.splitlines() != expected:
        raise AssertionError("Native output differs from the ownership model")
    print(f"{len(valid)} native traces matched, {rejected} rejected at first invalid access")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--valgrind", action="store_true")
    parser.add_argument("--mir-driver", type=Path, help="compiled bootstrap/drivers/check.b")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        exercise(args.compiler.resolve(), Path(temp), args.valgrind, args.mir_driver)
