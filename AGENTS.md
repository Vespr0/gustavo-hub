# AGENTS.md

Operational guide for AI agents and developers working on **gustavo-hub**.

## Target Environment & Hard Rules

- **Host:** Ubuntu 24.04 (`x86_64` / `linux/amd64`), 1 GB RAM (`VM.Standard.E2.1.Micro`)
- **Service user:** `ubuntu`
- **Install root:** `/opt/gustavo-hub`
- **Systemd unit:** `gustavo-hub.service`
- **Bind address:** `127.0.0.1:8000` (configurable via `GUSTAVO_ADDR`)
- **HARD RULE:** **NEVER** run `cargo build` or `cargo build --release` on the 1 GB target VM. It will OOM the host. All release binaries are compiled in GitHub Actions as a static `x86_64-unknown-linux-musl` binary and copied to the VM.
- **Native dependencies:** Keep the dependency tree pure Rust (no OpenSSL/C libraries) so `x86_64-unknown-linux-musl` static linking remains trivial.

## Repository Architecture

```
gustavo-hub/
├── Cargo.toml                  # Rust manifest + LTO/strip release profile
├── Makefile                    # Local dev & check shortcuts
├── AGENTS.md                   # This file
├── scripts/
│   ├── develop.ps1             # Windows: fmt/clippy/test + cargo run (-CheckOnly, -Fix)
│   ├── develop.sh              # Linux/macOS: fmt/clippy/test + cargo run (--check-only, --fix)
│   ├── deploy.ps1              # Windows: verify + push main (+ optional -Tag vX.Y.Z)
│   └── deploy.sh               # Linux/macOS: verify + push main (+ optional --tag vX.Y.Z)
├── static/
│   ├── index.html              # Embedded UI shell using Pico CSS (include_str!)
│   ├── app.css                 # Minimal layout & status badge overrides
│   └── app.js                  # Dashboard polling & DOM updates
├── src/
│   ├── main.rs                 # Entrypoint, static HTML serving, graceful shutdown, router tests
│   └── routes/
│       ├── mod.rs              # /api router composition (/api/health, /api/system, ...)
│       └── system.rs           # GET /api/system metrics & systemd unit status
└── .github/workflows/
    └── ci-release.yml          # fmt/clippy/test, musl build, release, optional SSH deploy
```

## Local Verification (Required Before Pushing)

Always run these locally before committing or pushing:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Or use the cross-platform helper scripts:
- **Windows (PowerShell):** `.\scripts\develop.ps1` (supports `-Fix`, `-CheckOnly`) and `.\scripts\deploy.ps1` (supports `-Tag vX.Y.Z`)
- **Linux/macOS:** `./scripts/develop.sh` (supports `--fix`, `--check-only`) and `./scripts/deploy.sh` (supports `--tag vX.Y.Z`), or `make check` / `make develop` / `make deploy`.

## How to Add a New `/api/<module>` Route & Dashboard Card

1. **Create the route module** in `src/routes/<module>.rs`:
   - Export an async handler (or a sub-router `pub fn router() -> Router`) returning `axum::Json<...>`.
   - Keep module state self-contained (e.g., `OnceLock` or local helpers) so `routes::api_router()` stays `Router<()>`.
2. **Register it** in `src/routes/mod.rs`:
   - Add `pub mod <module>;`
   - Mount it inside `api_router()`:
     ```rust
     .route("/<module>", get(<module>::handler))
     // or .nest("/<module>", <module>::router())
     ```
3. **Add a router test** in `src/main.rs` (using `tower::ServiceExt::oneshot`) verifying `StatusCode::OK` and the JSON shape.
4. **Add a matching card** in `static/index.html` and `static/app.js`:
   - Add an `<article>` card inside `<div class="dashboard-grid">` in `static/index.html`.
   - Fetch `/api/<module>` in `static/app.js` on a `setInterval` (or alongside `refreshSystem`) and update the card DOM.
5. **Verify** with `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.

## Deploy, Health-Check & Rollback Conventions

Releases are deployed under `/opt/gustavo-hub/releases/<git-sha>/gustavo-hub-linux-amd64` with `/opt/gustavo-hub/current` symlinked to the active release directory (or binary).

1. **Stage & verify checksum:**
   ```sh
   mkdir -p /opt/gustavo-hub/releases/<sha>
   # copy gustavo-hub-linux-amd64 and gustavo-hub-linux-amd64.sha256 into that directory
   cd /opt/gustavo-hub/releases/<sha> && sha256sum -c gustavo-hub-linux-amd64.sha256
   chmod +x /opt/gustavo-hub/releases/<sha>/gustavo-hub-linux-amd64
   ```
2. **Record previous target & swap symlink:**
   ```sh
   PREV_TARGET=$(readlink -f /opt/gustavo-hub/current || true)
   ln -sfn /opt/gustavo-hub/releases/<sha>/gustavo-hub-linux-amd64 /opt/gustavo-hub/current
   sudo systemctl restart gustavo-hub
   ```
3. **Health check:**
   ```sh
   curl -sf http://127.0.0.1:8000/api/system > /dev/null
   ```
4. **Rollback if health check fails:**
   ```sh
   if [ -n "$PREV_TARGET" ]; then
     ln -sfn "$PREV_TARGET" /opt/gustavo-hub/current
     sudo systemctl restart gustavo-hub
   fi
   ```
