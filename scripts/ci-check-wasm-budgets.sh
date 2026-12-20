#!/usr/bin/env bash
set -euo pipefail

# Enforces the 2-tier WASM size & zero-bloat dependency budgets for apr-present-demos:
#   - Brick tier: <= 65,536 B (64 KiB) gzipped
#   - 3D cockpit tier (*3d* / *cockpit*): <= 614,400 B (600 KiB) gzipped
#   - Zero wgpu / naga in `cargo tree --target wasm32-unknown-unknown`
#   - Anti-vacuity: 0 .wasm files checked is a hard failure

readonly BRICK_BUDGET_BYTES=65536
readonly THREE_D_BUDGET_BYTES=614400

usage() {
    printf '%s\n' \
        "Usage: $0 [--self-test] [--wasm-dir DIR] [--skip-tree]" \
        "  --self-test     Run negative & positive self-tests (planted oversized/vacuous/wgpu fixtures)" \
        "  --wasm-dir DIR  Directory containing release .wasm artifacts (default: target/wasm32-unknown-unknown/release)" \
        "  --skip-tree     Skip cargo tree dependency check (used by --self-test)"
}

check_tree_text() {
    local tree_output="$1"
    if printf '%s\n' "$tree_output" | grep -Eq '(^|[[:space:]])(wgpu|naga)[[:space:]]+v[0-9]'; then
        printf 'FAIL: forbidden crate (wgpu/naga) detected in wasm32 dependency tree\n' >&2
        return 1
    fi
    return 0
}

check_wasm_dir() {
    local wasm_dir="$1"
    if [ ! -d "$wasm_dir" ]; then
        printf 'FAIL: wasm directory does not exist: %s\n' "$wasm_dir" >&2
        return 1
    fi

    local count=0
    local failures=0
    local wasm_file=""
    local base=""
    local gz_bytes=0
    local limit=0
    local tier=""

    while IFS= read -r wasm_file; do
        [ -n "$wasm_file" ] || continue
        count=$((count + 1))
        base="$(basename "$wasm_file")"
        gz_bytes="$(gzip -9 -c "$wasm_file" | wc -c | tr -d '[:space:]')"
        if printf '%s\n' "$base" | grep -Eq '(3d|cockpit)'; then
            limit="$THREE_D_BUDGET_BYTES"
            tier="3D"
        else
            limit="$BRICK_BUDGET_BYTES"
            tier="Brick"
        fi
        if [ "$gz_bytes" -gt "$limit" ]; then
            printf 'FAIL [%s]: %s is %s B gz (limit %s B)\n' "$tier" "$base" "$gz_bytes" "$limit" >&2
            failures=$((failures + 1))
        else
            printf 'PASS [%s]: %s is %s B gz (limit %s B)\n' "$tier" "$base" "$gz_bytes" "$limit"
        fi
    done < <(find "$wasm_dir" -maxdepth 1 -type f -name '*.wasm' | sort)

    if [ "$count" -eq 0 ]; then
        printf 'FAIL: anti-vacuity violation — 0 .wasm files found in %s\n' "$wasm_dir" >&2
        return 1
    fi
    if [ "$failures" -gt 0 ]; then
        return 1
    fi
    return 0
}

run_self_test() {
    local work_base="${TMPDIR:-${RUNNER_TEMP:-$PWD/.tmp-budget-test}}"
    mkdir -p "$work_base"
    local scratch=""
    scratch="$(mktemp -d "${work_base%/}/apr-present-budget-selftest.XXXXXX")"
    if [ -z "$scratch" ] || [ "$scratch" = "/" ] || [ ! -d "$scratch" ]; then
        printf 'SELF-TEST FAIL: invalid scratch dir: %s\n' "$scratch" >&2
        return 1
    fi
    trap 'if [ -n "${scratch:-}" ] && [ "${scratch}" != "/" ] && [ -d "${scratch}" ]; then rm -rf -- "${scratch}"; fi' EXIT

    local empty_dir="${scratch}/empty"
    local bad_brick_dir="${scratch}/bad-brick"
    local ok_brick_dir="${scratch}/ok-brick"
    mkdir -p "$empty_dir" "$bad_brick_dir" "$ok_brick_dir"

    # 1. Anti-vacuity: 0 files MUST fail
    if check_wasm_dir "$empty_dir" >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: empty wasm dir unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: empty dir rejected (anti-vacuity)\n'

    # 2. Planted oversized Brick (>64 KiB incompressible) MUST fail
    head -c 70000 /dev/urandom > "${bad_brick_dir}/planted_oversized_brick.wasm"
    if check_wasm_dir "$bad_brick_dir" >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: >64 KiB brick fixture unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: >64 KiB brick fixture rejected\n'

    # 3. Valid small Brick (<=64 KiB gz) MUST pass
    printf '\0asm\001\000\000\000' > "${ok_brick_dir}/hello_brick.wasm"
    if ! check_wasm_dir "$ok_brick_dir" >/dev/null; then
        printf 'SELF-TEST FAIL: valid small brick fixture failed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: valid small brick fixture accepted\n'

    # 4. Planted wgpu/naga dependency tree MUST fail
    local bad_tree=""
    bad_tree=$'hello-brick v0.1.0\n├── aprender-present-core v0.78.0\n└── wgpu v24.0.0\n    └── naga v24.0.0'
    if check_tree_text "$bad_tree" >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: planted wgpu/naga tree unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: planted wgpu/naga tree rejected\n'

    # 5. Clean dependency tree MUST pass
    local clean_tree=""
    clean_tree=$'hello-brick v0.1.0\n└── aprender-present-core v0.78.0\n    └── serde v1.0.219'
    if ! check_tree_text "$clean_tree"; then
        printf 'SELF-TEST FAIL: clean dependency tree failed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: clean dependency tree accepted\n'
    return 0
}

main() {
    local self_test=0
    local skip_tree=0
    local wasm_dir="target/wasm32-unknown-unknown/release"

    while [ "$#" -gt 0 ]; do
        case "$1" in
            --self-test)
                self_test=1
                shift
                ;;
            --skip-tree)
                skip_tree=1
                shift
                ;;
            --wasm-dir)
                if [ "$#" -lt 2 ]; then
                    printf 'FAIL: --wasm-dir requires a directory argument\n' >&2
                    return 1
                fi
                wasm_dir="$2"
                shift 2
                ;;
            -h|--help)
                usage
                return 0
                ;;
            *)
                printf 'FAIL: unknown argument: %s\n' "$1" >&2
                usage >&2
                return 1
                ;;
        esac
    done

    if [ "$self_test" -eq 1 ]; then
        run_self_test
        return 0
    fi

    check_wasm_dir "$wasm_dir"

    if [ "$skip_tree" -eq 0 ]; then
        local tree_out=""
        tree_out="$(cargo tree --workspace --target wasm32-unknown-unknown)"
        check_tree_text "$tree_out"
        printf 'PASS [Deps]: zero wgpu/naga in wasm32 dependency tree\n'
    fi
}

main "$@"
