#!/usr/bin/env bash
# Download the most recent successful main build from GitHub Actions.
set -euo pipefail
repo=Night-And-Day-Software/bento
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
name=parcel-linux-x86_64
id=$(gh run list --repo "$repo" --workflow package.yml --branch main --status success --limit 1 --json databaseId --jq '.[0].databaseId // empty')
[[ -n "$id" ]] || { echo 'No successful main package build available.' >&2; exit 1; }
gh run download "$id" --repo "$repo" --name "$name"
sha256sum -c "$name.tar.gz.sha256"
tar -xzf "$name.tar.gz"
bash "$name/install.sh"
