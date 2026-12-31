#!/usr/bin/env bash
set -euo pipefail
cargo build --locked -p keldro -p keldro-clif
mkdir -p target/bootstrap
target/debug/keldro build bootstrap/cli/main.b -L target/debug -l keldro_clif -o target/bootstrap/keldro
bash bootstrap/tools/package.sh cli
