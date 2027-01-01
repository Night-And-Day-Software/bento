#!/usr/bin/env bash
set -euo pipefail
cargo build --locked -p parcel -p parcel-clif
mkdir -p target/bootstrap
target/debug/parcel build compiler/cli/main.parcel -L target/debug -l parcel_clif -o target/bootstrap/parcel
bash tools/bootstrap/package.sh cli
