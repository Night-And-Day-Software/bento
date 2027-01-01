"""Materialize the independent two-owner model for isolated compilers."""
from itertools import product
from pathlib import Path
import sys

from ownership_sequences import OPERATIONS, PRELUDE


def generate(directory):
    valid = []
    expected = []
    invalid = 0
    for steps in product(OPERATIONS, repeat=3):
        x, y = "A", "B"
        trace = []
        body = 'var x = "A"; var y = "B"; ' + "; ".join(op for op, _, _ in steps)
        for op, required, transition in steps:
            if required and {"x": x, "y": y}[required] is None:
                source = PRELUDE + "declare main() { " + body + " }"
                (directory / f"moved-{invalid}.parcel").write_text(source)
                invalid += 1
                break
            if op == "peek(ref x)":
                trace.append(x)
            x, y = transition(x, y)
        else:
            for name, value in (("x", x), ("y", y)):
                if value is not None:
                    body += f"; io.println({name})"
                    trace.append(value)
            valid.append(f"declare case{len(valid)}() {{ {body} }}")
            expected.extend(trace)

    if (len(valid), invalid) != (522, 207):
        raise AssertionError("ownership model coverage changed")
    # Bound peak compiler memory while preserving the enumeration order.
    for start in range(0, len(valid), 32):
        batch = valid[start : start + 32]
        calls = "; ".join(f"case{i}()" for i in range(start, start + len(batch)))
        program = PRELUDE + "\n".join(batch) + f"\ndeclare main() {{ {calls} }}"
        (directory / f"valid-{start:03}.parcel").write_text(program)
    (directory / "expected").write_text("\n".join(expected) + "\n")


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
