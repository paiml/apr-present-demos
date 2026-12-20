# apr-present-demos

Live 2D/3D WASM visualization, simulation, and reactive UX gallery — and the **candidate-commit pre-publish gate** for `aprender-present-*` crates in [`paiml/aprender`](https://github.com/paiml/aprender).

## 2-Tier WASM Size & Dependency Budgets

Every demo is checked in CI by [`scripts/ci-check-wasm-budgets.sh`](scripts/ci-check-wasm-budgets.sh):

| Tier | Crates | Max `.wasm.gz` Budget | Backends | Forbidden Deps |
|---|---|---|---|---|
| **Brick Tier** | `aprender-present-core`, `aprender-present-lib` | `<= 65,536 B` (64 KiB) | `Canvas2D`, `SvgCanvas`, thin `WebGL2` | `wgpu`, `naga`, `--cfg=web_sys_unstable_apis` |
| **3D Cockpit Tier** | `aprender-present-3d` (opt-in) | `<= 614,400 B` (600 KiB) | WebGPU (thin JS externs) -> WebGL2 -> Canvas2D | `wgpu`, `naga`, `--cfg=web_sys_unstable_apis` |

## 4 Canonical Demos Roadmap

| Wave | Demo Crate | Tier | Proof Target | Status |
|---|---|---|---|---|
| **Wave 0** | `demos/hello-brick` | Brick (`<= 64 KiB` gz) | Candidate-commit `[patch.crates-io]` scaffold + budget gate | Active |
| **Wave 1** | 2D ML Chart + 2D PDE Sim | Brick (`<= 64 KiB` gz) | Extended `DrawCommand` (`ImageData`, gradients, Beziers) + `SvgCanvas` + `DirtySubtreeTracker` | Planned |
| **Wave 2** | 3D Orbital / Kernel Cockpit | 3D (`<= 600 KiB` gz) | `aprender-present-3d` (WebGPU -> WebGL2 -> Canvas2D) + `Camera3D` + CPU raycast | Planned |
| **Wave 3** | Linked 2D+3D Dashboard | 3D (`<= 600 KiB` gz) | `SelectionBus`, `UrlCodec`, `window.__paimlSim`, 1-click SVG/PNG/JSON export | Planned |

## Candidate-Commit Pre-Publish Gate

`Cargo.toml` pins `[patch.crates-io]` directly to a candidate `paiml/aprender` commit SHA so `aprender-present-*` changes are verified **before** publishing to `crates.io` (zero release deadlock).

## Quickstart

```bash
# 1. Verify CI budget script self-tests (oversized fixture, anti-vacuity, wgpu/naga ban)
bash scripts/ci-check-wasm-budgets.sh --self-test

# 2. Run native unit tests
cargo test --workspace

# 3. Build WASM demos and enforce size + dependency budgets
cargo build --workspace --target wasm32-unknown-unknown --release
bash scripts/ci-check-wasm-budgets.sh
```

## CI Gates

- `bash -n scripts/ci-check-wasm-budgets.sh`
- `shellcheck -S error scripts/ci-check-wasm-budgets.sh`
- `bashrs lint --level error scripts/ci-check-wasm-budgets.sh`
- `bash scripts/ci-check-wasm-budgets.sh --self-test`
- `cargo test --workspace` & `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo build --workspace --target wasm32-unknown-unknown --release` + `scripts/ci-check-wasm-budgets.sh`
