# Rune Mobile — Rune UI, Estampe DA and Desktop companion (22 December 2026)

## Scope

- Android app rewritten with the **Rune** UI framework (Rust, `ui/`), replacing the
  Compose/Kotlin screen and ViewModel. `app/src/main/java/dev/rune/` holds the Rune
  Android host (`RuneActivity`/`RuneView`) at the same revision as Rune Desktop 3;
  `tech.rune.android.MainActivity` and `RuneHost` only provide private directories,
  device label and time-zone offset over JNI.
- **Art direction:** Trellis Desktop 3 default **Estampe (Woodcut)**: graphite `#1C1C1B`
  canvas, `#151514` sidebar, `#212120` composer, `#F2F1EE` ink, amber `#E3A25F` live
  signal, book-serif headings, Schibsted Grotesk/OpenMono text and the typeset landscape
  with local-time sun (06:00–20:00) or crescent. The phone generates the plate once per
  theme from `estampe.ascii` into RGBA pixels (no shader cost on the phone) and exposes
  light/dark/system themes.
- **Local LFM3 chat:** the previous flock/ViewModel capabilities are preserved in Rust:
  model import from SAF multi-file picker (bounded copy, 4 GiB total, config 1 MiB,
  tokenizer 64 MiB), validation, staged load, cancellation, greedy reply (max 256 tokens,
  context 2048), benchmark 32/128, copied diagnostics, and every engine option + S24
  default/migration behaviour from `PerformanceDefaults.kt`.
- **Desktop companion:** phone ↔ Rune Desktop 3 over LAN HTTP with pairing. The desktop
  server lives in `apps/MLXL3Rune/src/mobile.rs`; its Server page has a
  **Téléphone** section with address(es), six-digit code, start/stop and errors.
- **Rename:** package/application ID `tech.rune.android`, crate `rune-engine` +
  `rune-mobile`, library `librune_mobile.so`, app label/UI brand **Rune**, artifact
  `Rune-Android-<sha>.apk`, repository references `rune-android` (GitHub repository
  renamed separately).

## Companion protocol (v1)

The desktop listener binds `0.0.0.0:47831` by default (`RUNE_MOBILE_PORT` overrides;
port ≥ 1024). Pairing code regenerates each launch; the 32-hex bearer token persists in
the desktop defaults (`studio.mobileToken`). Android stores URL + token in
`settings.json` in its private directory. LAN transport is HTTP; pairing is required for
all data routes, failures are rate-limited with a 200 ms delay and all responses are
`application/json` with `Cache-Control: no-store`. Requests are bounded (16 KiB headers,
128 KiB body, 5 s socket timeout).

| Route | Auth | Purpose |
| --- | --- | --- |
| `GET /api/ping` | no | `{ok,name:"Rune",version,protocol:1}` |
| `POST /api/pair` | code | `{code}` → `{token,name,version}`; 403 `invalid_code` |
| `GET /api/sessions` | bearer | server/engine status, projects, recent folders, task summaries, revision |
| `GET /api/session/<id>` | bearer | task messages with reasoning, answer, processing status, tool activities and stats |
| `POST /api/sessions` | bearer | `{prompt,mode:"agent"|"plan",folder?,project_id?}`; launches a task |
| `POST /api/session/<id>/message` | bearer | `{prompt,mode}`; follow-up when idle |
| `POST /api/session/<id>/stop` | bearer | stop the active turn |

The phone polls the task list every 650 ms and the open task every 650 ms while
connected, with a 1.6 s retry after network loss. Actions are applied on the desktop UI
thread (same `State::send`/`stop` as the composer); a busy PC returns `busy` and no
concurrent turn is started. The protocol tests cover pairing/auth/route parsing, HTTP
framing and a mock server round-trip (pair, list, open, create, message, stop, disconnect).
Security limits: anyone with the pairing code or token on the LAN can read tasks and
launch agent turns; use only on a trusted network and stop the server when not pairing.

## Verification performed (22 December 2026)

- `cargo test --manifest-path ui/Cargo.toml --locked --lib`: **21 tests passed** —
  landscape marks/sun/crescent/theme determinism, HTTP URL parsing/JSON/chunked/errors,
  preferences round-trip and S24 defaults/overrides/migration, model-import names/bounds/
  validation, local worker import→load→send→error, remote parsers and mock-server
  pairing/polling/launch/message/stop/disconnect, headless Rune UI tests for home,
  tabs, streaming tool timeline and settings/theme/engine cycle.
- Rune dependency uses `default-features = false` with `accessibility` and `tooling` only (no audio/video/PNG/SVG/embedded-fonts/desktop backends), which shortens Android builds and removes unused APK code.
- `cargo clippy --manifest-path ui/Cargo.toml --locked --all-targets -- -D warnings`
  (host) and `cargo check --manifest-path ui/Cargo.toml --lib --target
  aarch64-linux-android`: compiled the Android target (including `engine`) with a host
  cross-clang shim for the C dependency; see limitations below.
- Desktop companion: `cargo test --manifest-path apps/MLXL3Rune/Cargo.toml --bin
  mlxl3-rune-prototype mobile::` plus the State snapshot/action test in `main.rs`.
- Not verified here: Android APK assembly/installation (Android SDK/NDK/kotlinc absent
  in this environment), real Android rendering/IME behaviour, physical S24 inference
  parity/performance, and a phone connected to a running Desktop app. The host
  `aarch64` check used temporary headers/wrapper for `blake3`'s C compiler because the
  NDK was unavailable; CI uses NDK 27.2.12479018. The Web/desktop preview was not run.
