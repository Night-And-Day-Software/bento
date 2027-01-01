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
        env = dict(os.environ, PARCEL_MIR="1", PARCEL_SOURCE=str(path))
        for key in ("PARCEL_AST_ONLY", "PARCEL_CLEANUP"):
            env.pop(key, None)
        rust = subprocess.run([compiler, "check", path], capture_output=True, text=True)
        dump = subprocess.check_output([driver], env=env, text=True)
        if accepted and (rust.returncode or " Entry " not in dump):
            raise AssertionError((body, rust.stderr, dump))
        diagnostic = "dead slot" if body.startswith("if flag") else "uninitialized"
        if not accepted and (rust.returncode != 1 or diagnostic not in rust.stderr
                             or not dump.startswith("Error ") or "uninitialized" not in dump):
            raise AssertionError((body, rust.stderr, dump))


def compare_projections(compiler, driver, path):
    # Owner identity follows source construction order. Derive projections
    # and field release order from the checked graph.
    path.write_text(SOURCE.split("declare main")[0] + """
declare type Pair { a:Owner; b:Owner }
declare main() {
    var p:Pair
    p.a = Owner { id:1 }
    p.b = Owner { id:2 }
    const x = p.a
    p.a = Owner { id:3 }
    p.b = Owner { id:4 }
}
""")
    env = dict(os.environ, PARCEL_MIR="1", PARCEL_SOURCE=str(path), PARCEL_CLEANUP="1")
    env.pop("PARCEL_AST_ONLY", None)
    dump = subprocess.check_output([driver], env=env, text=True)
    rows, projections, fields = {}, {}, {}
    for line in dump.splitlines():
        pc, kind, *args = line.split()
        if kind == "Projection":
            projections[pc] = args[0]
        elif kind == "Field" and args[-1] == "Owner":
            fields.setdefault(pc, []).append("." + args[1])
        elif len(args) == 5:
            rows[pc] = (kind, args[1], args[3])
    pc = max((i for i in rows if rows[i][0] == "Entry"), key=int)
    live, trace = {}, []
    pending = None
    fresh = iter(range(1, 5))
    for _ in range(len(rows)):
        kind, root, successor = rows[pc]
        key = root + projections.get(pc, "")
        if kind == "Move":
            pending = live.pop(key)
        elif kind in ("Write", "Init"):
            if key in live:
                raise AssertionError(f"overwrite of live {key}")
            live[key] = next(fresh) if pending is None else pending
            pending = None
        elif kind == "DropLive":
            for suffix in fields.get(pc, [""]):
                if key + suffix in live:
                    trace.append(live.pop(key + suffix))
        elif kind == "Return":
            break
        pc = successor
    native = subprocess.check_output([compiler, "run", path], text=True)
    if live or pending is not None or trace != [2, 1, 4, 3] or native != "".join(f"{i}\n" for i in trace):
        raise AssertionError((live, trace, native, dump))


def compare_propagation(compiler, driver, path):
    path.write_text(SOURCE.split("declare main")[0] + """
declare fall(flag:boolean):Option<int> { if flag { return Some(3) }; return none }
declare run(flag:boolean):Option<int> {
    const x = Owner { id:1 }
    const n = fall(flag)?
    const y = Owner { id:2 }
    return Some(n)
}
declare main() { run(false); run(true) }
""")
    env = dict(os.environ, PARCEL_MIR="1", PARCEL_SOURCE=str(path))
    for key in ("PARCEL_AST_ONLY", "PARCEL_CLEANUP"):
        env.pop(key, None)
    dump = subprocess.check_output([driver], env=env, text=True)
    rows = [line.split() for line in dump.splitlines()]
    unwrap, = (int(row[0]) for row in rows if row[1] == "Unwrap")
    entry = min(int(row[0]) for row in rows if row[1] == "Entry" and int(row[0]) > unwrap)
    owners = {row[3] for row in rows if row[1] == "DropLive"}
    trace = []
    for success in (False, True):
        live = {}
        pc = entry
        for _ in rows:
            _, kind, _, root, _, yes, no = rows[pc]
            if kind == "Init" and root in owners:
                live[root] = len(live) + 1
            if kind == "DropLive" and root in live:
                trace.append(live.pop(root))
            if kind == "Return":
                break
            pc = int(no if kind == "Unwrap" and not success else yes)
        if live or kind != "Return":
            raise AssertionError(dump)
    native = subprocess.check_output([compiler, "run", path], text=True)
    if trace != [1, 2, 1] or native != "".join(f"{i}\n" for i in trace):
        raise AssertionError((native, trace, dump))


def compare(compiler, driver):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "cleanup.parcel"
        compare_fields(compiler, driver, path)
        compare_projections(compiler, driver, path)
        compare_propagation(compiler, driver, path)
        for branch in (True, False):
            path.write_text(SOURCE.replace("FLAG", str(branch).lower()))
            env = dict(os.environ, PARCEL_MIR="1", PARCEL_SOURCE=str(path))
            for key in ("PARCEL_AST_ONLY", "PARCEL_CLEANUP"):
                env.pop(key, None)
            dump = subprocess.check_output([driver], env=env, text=True)
            trace = replay(dump, branch)
            native = subprocess.check_output([compiler, "run", path], text=True)
            if native != trace:
                raise AssertionError(f"{branch=} {native=} {trace=}")
    print("MIR branch, projection and propagation traces matched native destructor output")


if __name__ == "__main__":
    compare(*sys.argv[1:])
