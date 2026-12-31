#!/usr/bin/env bash
# Run from keldro/ with the desired compiler and its native environment.
set -euo pipefail
ulimit -c 0
compiler=${1:?pass the compiler executable}
for suite in examples/{*_tests,tests}.b bootstrap/tests/*.b; do
    echo "Testing $suite"
    "$compiler" test "$suite"
done
