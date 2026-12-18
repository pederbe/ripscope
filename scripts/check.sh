#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

run_check() {
    case "$1" in
        application)
            if [[ ${RUNNER_OS:-Linux} == Linux ]]; then cargo fmt --all --check; fi
            cargo clippy --locked --all-targets -- -D warnings
            cargo test --locked
            cargo test --locked --features session-profile --test session_profile
            ;;
        release|media|website)
            local tool=$1
            if [[ $tool == website ]]; then tool=site; fi
            local manifest=tools/$tool/Cargo.toml
            (
                if [[ $1 == release ]]; then export RUSTFLAGS=''; fi
                cargo fmt --manifest-path "$manifest" --check
                cargo clippy --locked --all-targets --manifest-path "$manifest" -- -D warnings
                cargo test --locked --manifest-path "$manifest"
            )
            ;;
        *) exit 2 ;;
    esac
}

if [[ ${1:-} == --run ]]; then run_check "$2"; exit; fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rustc --edition 2024 scripts/check.rs -o "$tmp/select"
if [[ ${1:-} != --plan ]]; then
    bash -n scripts/check.sh
    rustfmt --edition 2024 --check scripts/check.rs
    rustc --edition 2024 --test scripts/check.rs -o "$tmp/test"
    "$tmp/test" >&2
fi
if [[ ${1:-} == --test-selector ]]; then exit 0; fi
if [[ ${1:-} == --github ]]; then "$tmp/select" --github; exit; fi
checks=$("$tmp/select")
printf '%s\n' "$checks"
if [[ ${1:-} == --plan ]]; then exit 0; fi
while IFS= read -r check; do
    [[ $check == CI\ * ]] && continue
    run_check "$check"
    if [[ $check == website ]]; then bash scripts/build-site.sh --dev; fi
done <<< "$checks"
