#!/usr/bin/env bash
set -euo pipefail

# Builds the static GitHub Pages dist/ bundle for apr-present-demos:
#   - Compiles hello_brick.wasm (--target wasm32-unknown-unknown --release)
#   - Copies site/index.html + hello_brick.wasm into dist/
#   - Stamps real measured gzipped byte count into dist/index.html
#   - Enforces Brick <= 65,536 B gz and anti-vacuity (must have >= 1 .wasm + index.html)

readonly BRICK_BUDGET_BYTES=65536

build_bundle() {
    local wasm_src="$1"
    local site_src="$2"
    local out_dir="$3"

    if [ ! -f "$wasm_src" ]; then
        printf 'FAIL: missing wasm artifact: %s\n' "$wasm_src" >&2
        return 1
    fi
    if [ ! -f "$site_src" ]; then
        printf 'FAIL: missing site template: %s\n' "$site_src" >&2
        return 1
    fi

    local gz_bytes=0
    gz_bytes="$(gzip -9 -c "$wasm_src" | wc -c | tr -d '[:space:]')"
    if [ "$gz_bytes" -gt "$BRICK_BUDGET_BYTES" ]; then
        printf 'FAIL: %s is %s B gz (limit %s B)\n' "$wasm_src" "$gz_bytes" "$BRICK_BUDGET_BYTES" >&2
        return 1
    fi

    mkdir -p "$out_dir"
    cp "$wasm_src" "${out_dir}/hello_brick.wasm"
    sed "s/__HELLO_BRICK_GZ_BYTES__/${gz_bytes}/g" "$site_src" > "${out_dir}/index.html"

    if grep -q '__HELLO_BRICK_GZ_BYTES__' "${out_dir}/index.html"; then
        printf 'FAIL: unstamped placeholder left in %s/index.html\n' "$out_dir" >&2
        return 1
    fi
    printf 'PASS [Pages]: built %s (hello_brick.wasm = %s B gz <= %s B)\n' \
        "$out_dir" "$gz_bytes" "$BRICK_BUDGET_BYTES"
}

run_self_test() {
    local work_base="${TMPDIR:-${RUNNER_TEMP:-$PWD/.tmp-pages-test}}"
    mkdir -p "$work_base"
    local scratch=""
    scratch="$(mktemp -d "${work_base%/}/apr-present-pages-selftest.XXXXXX")"
    if [ -z "$scratch" ] || [ "$scratch" = "/" ] || [ ! -d "$scratch" ]; then
        printf 'SELF-TEST FAIL: invalid scratch dir: %s\n' "$scratch" >&2
        return 1
    fi
    trap 'if [ -n "${scratch:-}" ] && [ "${scratch}" != "/" ] && [ -d "${scratch}" ]; then rm -rf -- "${scratch}"; fi' EXIT

    local tmpl="${scratch}/index.html"
    printf '<html><body>__HELLO_BRICK_GZ_BYTES__</body></html>\n' > "$tmpl"

    # 1. Missing wasm MUST fail
    if build_bundle "${scratch}/missing.wasm" "$tmpl" "${scratch}/out1" >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: missing wasm unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: missing wasm rejected\n'

    # 2. Planted oversized (>64 KiB) wasm MUST fail
    head -c 70000 /dev/urandom > "${scratch}/oversized.wasm"
    if build_bundle "${scratch}/oversized.wasm" "$tmpl" "${scratch}/out2" >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: oversized wasm unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: oversized wasm rejected\n'

    # 3. Valid small wasm MUST succeed and stamp byte count
    printf '\0asm\001\000\000\000' > "${scratch}/ok.wasm"
    build_bundle "${scratch}/ok.wasm" "$tmpl" "${scratch}/out3" >/dev/null
    if [ ! -f "${scratch}/out3/hello_brick.wasm" ] || [ ! -f "${scratch}/out3/index.html" ]; then
        printf 'SELF-TEST FAIL: expected dist artifacts not created\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: valid pages bundle built and stamped\n'
}

main() {
    if [ "${1:-}" = "--self-test" ]; then
        run_self_test
        return 0
    fi

    local target_dir="${CARGO_TARGET_DIR:-target}"
    local out_dir="${1:-dist}"
    local wasm_path="${target_dir%/}/wasm32-unknown-unknown/release/hello_brick.wasm"

    if [ ! -f "$wasm_path" ]; then
        cargo build -p hello-brick --target wasm32-unknown-unknown --release
    fi
    build_bundle "$wasm_path" "site/index.html" "$out_dir"
    cargo run -p gallery-core --bin gen_gallery -- registry/widgets.toml "$out_dir"
    bash scripts/ci-check-widget-gallery.sh --registry registry/widgets.toml --dist "$out_dir" --min-widgets 100
}

main "$@"
