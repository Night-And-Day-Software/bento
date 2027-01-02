#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo fmt --all -- --check
shellcheck --severity=warning tools/docker.sh tools/bootstrap/isolated.sh tools/bootstrap/{lint,tooling,cli,llvm,llvm_check,debug,from-release,profile,suites}.sh \
    tools/distribution/*.sh tools/distribution/parcel
