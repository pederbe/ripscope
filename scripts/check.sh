#!/usr/bin/env bash
# Run from any directory. The selector reads the worktree without changing the index.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rustc --edition 2024 scripts/check.rs -o "$tmp/select"
checks=$("$tmp/select")
printf '%s\n' "$checks"
if [[ ${1:-} == --plan ]]; then exit 0; fi
rustfmt --edition 2024 --check scripts/check.rs
rustc --edition 2024 --test scripts/check.rs -o "$tmp/test"
"$tmp/test"
mapfile -t selected <<< "$checks"
for check in "${selected[@]}"; do
    case "$check" in
        application)
            cargo fmt --all --check
            cargo clippy --locked --all-targets -- -D warnings
            cargo test --locked
            ;;
        release|media|website)
            tool=$check
            if [[ $check == website ]]; then tool=site; fi
            manifest=tools/$tool/Cargo.toml
            cargo fmt --manifest-path "$manifest" --check
            (
                if [[ $check == release ]]; then export RUSTFLAGS=''; fi
                cargo clippy --locked --all-targets --manifest-path "$manifest" -- -D warnings
                cargo test --locked --manifest-path "$manifest"
            )
            if [[ $check == website ]]; then bash scripts/build-site.sh --dev; fi
            ;;
        *) exit 1 ;;
    esac
done
