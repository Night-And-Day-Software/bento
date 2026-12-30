"""Compare guarded MIR against native destructor output on both paths."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

SOURCE = """@bake(std.io)
declare class Owner {
    pub id:int
    declare drop(ref mut self) { io.println(self.id) }
}
declare main() {
    var x = Owner { id:1 }
    const y = x
    x = Owner { id:2 }
    if FLAG {
        const z = Owner { id:3 }
        return
    }
    x = Owner { id:4 }
}
"""


def replay(dump, branch):
    rows = [line.split() for line in dump.splitlines()]
    pc = max(int(row[0]) for row in rows if row[1] == "Entry")
    # The fixture allocates consecutive identities on each path. A move
    # transfers the original identity without allocating a fresh owner.
    fresh = iter([1, 2, 3 if branch else 4])
    live = {}
    pending = None
    trace = []
    seen = set()
    while pc >= 0:
        if pc in seen:
            raise AssertionError("unexpected cycle")
        seen.add(pc)
        _, kind, _, root, _, yes, no = rows[pc]
        if kind == "Move":
            pending = live.pop(root)
        elif kind in ("Init", "Write"):
            if root in live:
                raise AssertionError("owner overwritten without destruction")
            live[root] = next(fresh) if pending is None else pending
            pending = None
        elif kind == "DropLive" and root in live:
            trace.append(live.pop(root))
        pc = int(no if kind == "Branch" and not branch else yes)
    if live or pending is not None or next(fresh, None) is not None:
        raise AssertionError("missing owner transfer or destruction")
    return "".join(f"{value}\n" for value in trace)


def compare_fields(compiler, driver, path):
    prefix = "declare type Pair { a:string; b:string }\ndeclare f(flag:boolean) { var p:Pair; "
    cases = [
        ('p.a = "a"; const x = p.a', True),
        ('p.a = "a"; const x = p.b', False),
        ('if flag { p.a = "a" }; const x = p.a', False),
        ('if flag { p.a = "a" } else { p.a = "z" }; p.b = "b"; const x = p', True),
    ]
    for body, accepted in cases:
        path.write_text(prefix + body + " }\ndeclare main() { f(true); f(false) }")
        env = dict(os.environ, KELDRO_MIR="1", KELDRO_SOURCE=str(path))
        for key in ("KELDRO_AST_ONLY", "KELDRO_CLEANUP"):
            env.pop(key, None)
        rust = subprocess.run([compiler, "check", path], capture_output=True, text=True)
        dump = subprocess.check_output([driver], env=env, text=True)
        if accepted and (rust.returncode or " Entry " not in dump):
            raise AssertionError((body, rust.stderr, dump))
        diagnostic = "dead slot" if body.startswith("if flag") else "uninitialized"
        if not accepted and (rust.returncode != 1 or diagnostic not in rust.stderr
                             or not dump.startswith("Error ") or "uninitialized" not in dump):
            raise AssertionError((body, rust.stderr, dump))


def compare(compiler, driver):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "cleanup.b"
        compare_fields(compiler, driver, path)
        for branch in (True, False):
            path.write_text(SOURCE.replace("FLAG", str(branch).lower()))
            env = dict(os.environ, KELDRO_MIR="1", KELDRO_SOURCE=str(path))
            for key in ("KELDRO_AST_ONLY", "KELDRO_CLEANUP"):
                env.pop(key, None)
            dump = subprocess.check_output([driver], env=env, text=True)
            trace = replay(dump, branch)
            native = subprocess.check_output([compiler, "run", path], text=True)
            if native != trace:
                raise AssertionError(f"{branch=} {native=} {trace=}")
    print("Both MIR cleanup paths matched native destructor output")


if __name__ == "__main__":
    compare(*sys.argv[1:])
