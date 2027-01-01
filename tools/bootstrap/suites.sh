#!/usr/bin/env bash
# Run from the repository root with the desired compiler and its native environment.
set -euo pipefail
ulimit -c 0
compiler=${1:?pass the compiler executable}
for suite in examples/{*_tests,tests}.parcel compiler/tests/*.parcel; do
    echo "Testing $suite"
    "$compiler" test "$suite"
done
