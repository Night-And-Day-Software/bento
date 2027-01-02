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


def check_cleanup(dump, body):
    """Replay the straight-line main independently of the compiler's loan analysis."""
    rows = [line.split() for line in dump.splitlines()]
    pc = max(int(row[0]) for row in rows if row[1] == "Entry")
    live, seen, declarations = set(), set(), []
    while pc >= 0:
        if pc in seen:
            raise AssertionError(f"unexpected cycle in {body}")
        seen.add(pc)
        _, kind, _, root, _, successor, _ = rows[pc]
        if kind in ("Init", "Write"):
            if root in live:
                raise AssertionError(f"overwrite of live {root} in {body}")
            live.add(root)
            if kind == "Init":
                declarations.append(root)
        elif kind == "Move":
            live.remove(root)
        elif kind == "DropLive":
            live.discard(root)
        elif kind == "Dead":
            if root in live or declarations.pop() != root:
                raise AssertionError(f"missing or disordered cleanup in {body}")
        pc = int(successor)
    if live or declarations or len(seen) < 3:
        raise AssertionError(f"incomplete cleanup in {body}")


def check_mir(driver, source, body, accepted):
    source.write_text(PRELUDE + "declare main() { " + body + " }")
    env = dict(os.environ, PARCEL_SOURCE=str(source), PARCEL_MIR="1")
    env.pop("PARCEL_AST_ONLY", None)
    env.pop("PARCEL_CLEANUP", None)
    dump = subprocess.check_output([driver], env=env, text=True)
    if accepted:
        if " Entry " not in dump:
            raise AssertionError(f"{body} expected valid MIR, got {dump}")
        check_cleanup(dump, body)
    elif not dump.startswith("Error ") or "moved" not in dump:
        raise AssertionError(f"{body} expected a move diagnostic, got {dump}")


def check_exit_paths(driver, source):
    """Explore both successors, including a repeated loop state."""
    source.write_text("""declare paths(flag:boolean, again:boolean) {
    const outer = "outer"
    loop {
        const inner = "inner"
        if flag { return }
        if again { continue }
        break
    }
}""")
    env = dict(os.environ, PARCEL_SOURCE=str(source), PARCEL_MIR="1")
    env.pop("PARCEL_AST_ONLY", None)
    env.pop("PARCEL_CLEANUP", None)
    dump = subprocess.check_output([driver], env=env, text=True)
    rows = [line.split() for line in dump.splitlines()]
    entry, = (int(row[0]) for row in rows if row[1] == "Entry")
    pending = [(entry, ())]
    seen = set()
    visited = set()
    returns = set()
    while pending:
        pc, live = pending.pop()
        if (pc, live) in seen:
            continue
        seen.add((pc, live))
        _, kind, _, root, _, successor, alternate = rows[pc]
        visited.add(kind)
        if kind == "Init":
            if root in live:
                raise AssertionError(f"loop overwrote {root}")
            live += (root,)
        if kind == "DropLive" and root in live:
            if root != live[-1]:
                raise AssertionError(f"out-of-order destruction of {root}")
            live = live[:-1]
        if kind == "Dead" and root in live:
            raise AssertionError(f"scope leaked {root}")
        if kind == "Return":
            if live:
                raise AssertionError(f"return leaked {live}")
            returns.add(pc)
        for edge in (successor, alternate):
            if int(edge) >= 0:
                pending.append((int(edge), live))
    if len(returns) != 2 or not {"Break", "Continue", "DropLive"} <= visited:
        raise AssertionError(dump)


def exercise(compiler, directory, valgrind, mir_driver=None, self_hosted=False):
    source = directory / "sequence.parcel"
    if mir_driver:
        check_exit_paths(mir_driver, source)
    binary = directory / "sequences"
    valid, expected = [], []
    rejected = 0
    for steps in itertools.product(OPERATIONS, repeat=3):
        x, y = "A", "B"
        output = []
        bindings = 'var x = "A"; var y = "B"; '
        body = bindings + "; ".join(op for op, _, _ in steps)
        prefix = PRELUDE + "declare main() { "
        offset = len(prefix + bindings)
        for op, required, transition in steps:
            if required and {"x": x, "y": y}[required] is None:
                source.write_text(prefix + body + " }")
                result = subprocess.run([compiler, "check", source], capture_output=True, text=True)
                message = f"use of moved binding '{required}'"
                diagnostic = result.stderr
                if self_hosted:
                    # The generated source is ASCII. The last occurrence is the
                    # read in assignments such as x = x.
                    start = offset + op.rindex(required)
                    message = f"bytes {start}..{start + 1} error[E0382]: use of moved value"
                    diagnostic = result.stdout
                if result.returncode != 1 or message not in diagnostic:
                    raise AssertionError(f"{body} expected {message}, got {result.stdout}{result.stderr}")
                if mir_driver:
                    check_mir(mir_driver, source, body, False)
                rejected += 1
                break
            if op == "peek(ref x)":
                output.append(x)
            offset += len(op) + 2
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
    parser.add_argument("--self-hosted", action="store_true", help="check Parcel CLI diagnostic spans")
    parser.add_argument("--valgrind", action="store_true")
    parser.add_argument("--mir-driver", type=Path, help="compiled compiler/drivers/check.parcel")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        exercise(args.compiler.resolve(), Path(temp), args.valgrind, args.mir_driver, args.self_hosted)
