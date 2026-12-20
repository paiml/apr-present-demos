#!/usr/bin/env bash
set -euo pipefail

# Enforces the widget gallery contract (contracts/widget-gallery-100-v1.yaml):
#   - Anti-vacuity: 0 thumbnails or missing manifest.json is a hard failure
#   - Minimum widget count (default 40 for Phase A; Phase C sets --min-widgets 100)
#   - Every registered slug in registry/widgets.toml has dist/thumbs/<slug>.svg
#   - Every thumbnail is <= 4,096 B and starts with <svg
#   - --self-test plants <min_widgets, missing-thumbnail, and >4 KiB fixtures that MUST fail

readonly MAX_THUMB_BYTES=4096

check_gallery() {
    local registry_file="$1"
    local dist_dir="$2"
    local min_widgets="$3"

    if [ ! -f "$registry_file" ]; then
        printf 'FAIL: missing registry file: %s\n' "$registry_file" >&2
        return 1
    fi
    if [ ! -f "${dist_dir}/manifest.json" ]; then
        printf 'FAIL: missing manifest.json in %s\n' "$dist_dir" >&2
        return 1
    fi

    local count=0
    local failures=0
    local slug=""
    local thumb=""
    local size=0

    while IFS= read -r slug; do
        [ -n "$slug" ] || continue
        count=$((count + 1))
        thumb="${dist_dir}/thumbs/${slug}.svg"
        if [ ! -f "$thumb" ]; then
            printf 'FAIL: missing thumbnail for widget %s: %s\n' "$slug" "$thumb" >&2
            failures=$((failures + 1))
            continue
        fi
        size="$(wc -c < "$thumb" | tr -d '[:space:]')"
        if [ "$size" -gt "$MAX_THUMB_BYTES" ]; then
            printf 'FAIL: thumbnail %s is %s B (limit %s B)\n' "$thumb" "$size" "$MAX_THUMB_BYTES" >&2
            failures=$((failures + 1))
        fi
        if ! grep -q '^<svg ' "$thumb"; then
            printf 'FAIL: thumbnail %s does not start with <svg\n' "$thumb" >&2
            failures=$((failures + 1))
        fi
    done < <(awk -F'"' '/^slug[[:space:]]*=/ { print $2 }' "$registry_file")

    if [ "$count" -eq 0 ]; then
        printf 'FAIL: anti-vacuity violation — 0 widgets in %s\n' "$registry_file" >&2
        return 1
    fi
    if [ "$count" -lt "$min_widgets" ]; then
        printf 'FAIL: widget count %s < required minimum %s\n' "$count" "$min_widgets" >&2
        return 1
    fi
    if [ "$failures" -gt 0 ]; then
        return 1
    fi
    printf 'PASS [Gallery]: %s widgets verified (min %s, all thumbs <= %s B)\n' \
        "$count" "$min_widgets" "$MAX_THUMB_BYTES"
}

run_self_test() {
    local work_base="${TMPDIR:-${RUNNER_TEMP:-$PWD/.tmp-gallery-test}}"
    mkdir -p "$work_base"
    local scratch=""
    scratch="$(mktemp -d "${work_base%/}/apr-present-gallery-selftest.XXXXXX")"
    if [ -z "$scratch" ] || [ "$scratch" = "/" ] || [ ! -d "$scratch" ]; then
        printf 'SELF-TEST FAIL: invalid scratch dir: %s\n' "$scratch" >&2
        return 1
    fi
    trap 'if [ -n "${scratch:-}" ] && [ "${scratch}" != "/" ] && [ -d "${scratch}" ]; then rm -rf -- "${scratch}"; fi' EXIT

    local d="${scratch}/dist"
    mkdir -p "${d}/thumbs"
    printf '[]\n' > "${d}/manifest.json"
    printf '[[widget]]\nslug = "w1"\n' > "${scratch}/reg1.toml"
    printf '<svg width="240" height="140"></svg>\n' > "${d}/thumbs/w1.svg"

    # 1. Planted 99-widget fixture (< 100 strict gate) MUST fail
    : > "${scratch}/reg99.toml"
    local i=1
    while [ "$i" -le 99 ]; do
        printf '[[widget]]\nslug = "w%s"\n' "$i" >> "${scratch}/reg99.toml"
        printf '<svg width="240" height="140"></svg>\n' > "${d}/thumbs/w${i}.svg"
        i=$((i + 1))
    done
    if check_gallery "${scratch}/reg99.toml" "$d" 100 >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: planted 99-widget fixture unexpectedly passed >= 100 gate\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: planted 99-widget fixture rejected (< 100)\n'

    # 2. Missing thumbnail MUST fail
    printf '[[widget]]\nslug = "w1"\n[[widget]]\nslug = "missing"\n' > "${scratch}/reg2.toml"
    if check_gallery "${scratch}/reg2.toml" "$d" 2 >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: missing thumbnail unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: missing thumbnail rejected\n'

    # 3. Oversized (>4 KiB) thumbnail MUST fail
    {
        printf '<svg width="240" height="140">'
        head -c 4500 /dev/zero | tr '\0' 'a'
        printf '</svg>\n'
    } > "${d}/thumbs/missing.svg"
    if check_gallery "${scratch}/reg2.toml" "$d" 2 >/dev/null 2>&1; then
        printf 'SELF-TEST FAIL: >4 KiB thumbnail unexpectedly passed\n' >&2
        return 1
    fi
    printf 'SELF-TEST PASS: >4 KiB thumbnail rejected\n'

    # 4. Valid 2-widget fixture MUST pass
    printf '<svg width="240" height="140"></svg>\n' > "${d}/thumbs/missing.svg"
    check_gallery "${scratch}/reg2.toml" "$d" 2 >/dev/null
    printf 'SELF-TEST PASS: valid 2-widget gallery fixture accepted\n'
}

main() {
    local registry="registry/widgets.toml"
    local dist="dist"
    local min_widgets=100

    while [ "$#" -gt 0 ]; do
        case "$1" in
            --self-test)
                run_self_test
                return 0
                ;;
            --registry)
                registry="$2"
                shift 2
                ;;
            --dist)
                dist="$2"
                shift 2
                ;;
            --min-widgets)
                min_widgets="$2"
                shift 2
                ;;
            *)
                printf 'FAIL: unknown argument: %s\n' "$1" >&2
                return 1
                ;;
        esac
    done

    check_gallery "$registry" "$dist" "$min_widgets"
}

main "$@"
