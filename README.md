# Rune Mobile

Rune Mobile is the Android app for **Rune**: talk to **LFM3 1.7B EXL3 on the phone** and,
when paired with Rune Desktop, follow and launch the **agent tasks running on your Mac**.
The UI is written in [Rune](https://github.com/anomalyco/rune) (Rust, retained GPU UI) and
follows Trellis Desktop 3's default **Estampe / Woodcut** art direction: warm graphite
neutrals, Schibsted Grotesk text, OpenMono details and the typeset mountain landscape with
its local-time sun or crescent.

The repository and app were renamed from MLXL3 Android to **Rune Mobile**; package,
artifacts, CI and UI brand use `rune` / `Rune` throughout.

## Features

- **Local — LFM3 on the phone.** An experimental, custom LFM3-1.7B EXL3 inference engine
  for Android in Rust and Vulkan Compute. The APK contains no model weights; import the
  `config.json`, `tokenizer.json` and `.safetensors` files of a 4bpw or 8bpw variant from
  [LFM3-1.7B-EXL3](https://huggingface.co/0xzknw/LFM3-1.7B-EXL3). Models are copied to the
  app's private storage. Chat, stop/cancel, benchmark, copied diagnostics and the
  experimental engine options from the previous Android build are preserved in
  **Réglages → Options du moteur LFM3** (applied on the next model load).
- **Agent — your PC's agent in your pocket.** Rune Desktop 3 exposes a companion server
  on the local network (Server → Téléphone). Enter the displayed address and six-digit
  pairing code on the phone: list tasks, open one to watch streamed reasoning, tool
  calls and answers live, launch a new **Agent** or **Plan** task, send follow-ups and
  stop a running turn. The bearer token is saved for reconnecting; the pairing code
  changes each launch. LAN traffic is plain HTTP with pairing; do not use it on an
  untrusted network. Local chat works offline; internet permission is used only for the
  paired PC on your network.
- **Réglages.** Theme (Système / Sombre / Clair), paired PC management, local model
  import/load/benchmark/diagnostics and the engine experiments.

## Status and limits

The Vulkan engine is experimental. Component checks pass in CI; full-checkpoint numeric
parity, memory usage and sustained thermal behaviour on a physical S24 have **not been
validated** here. Exploratory fixed-input S24 measurements exist, but do not establish
full-model correctness or sustained production performance. This is not a performance
release.

The phone companion was verified by Rust unit/UI tests and an aarch64 Rust `cargo check`;
the APK was not built or installed locally in this environment because the Android
SDK/NDK are absent. Real device behaviour (rendering, IME, Vulkan inference, network
against a running Desktop app) remains to be checked on hardware. See
[docs/rune-mobile-2026-12-22.md](docs/rune-mobile-2026-12-22.md) for the architecture,
protocol, checks and exact limits, and [opti.md](opti.md) for the engine history.

The engine implements the LFM3 text path: cached EXL3 codebooks, register-window
matrix-vector multiplication and GPU Hadamard/scales, gated width-7 convolution,
full/sliding grouped attention, zero-tail partial RoPE, per-head sigmoid gates,
sandwich RMSNorm, SwiGLU and greedy generation. Projections run on Vulkan; small operators
and attention/cache control currently run on CPU. On qualified shaderFloat16 devices,
paired FP16 codebook additions and fixed-bit shaders replace lookup gathers for
Default/MCG. Startup checks codebook states in both lanes against CPU before enabling the
native path. See the engine investigation notes in `docs/` and the S24 protocol in
[docs/s24-validation.md](docs/s24-validation.md).

One model, one local conversation, context capped at 2048 tokens and up to 256 generated
tokens per UI request. Thinking is disabled through the official text-only chat-template
convention. No vision, speculative decoding, remote inference or model downloader.

## Install on a phone

1. Use the **Android APK** workflow artifact (`Rune-Android-<commit>.apk`, a single file,
   not a ZIP). Install it on an ARM64 Android 9+ device with Vulkan 1.1.
2. **Local model:** Réglages → *Importer*, then select `config.json`, `tokenizer.json`
   and every `.safetensors` shard of the variant together in the Android file picker
   (the picker is multi-file, not a folder picker).
   Wait for the import and load; then chat in **Local**.
3. **PC companion:** on the Mac, open Rune Desktop → **Server → Téléphone**, start it if
   needed and note the `http://…:47831` address and six-digit code. Both devices must be
   on the same Wi-Fi. On the phone open **Agent**, enter the address and code, and tap
   **Se connecter**.

The debug APK is signed with a CI test key, not a production release key. Separate CI
runs can use different keys; Android may require uninstalling a previous debug build.

## Build locally

Prerequisites: Rust 1.98.1 with target `aarch64-linux-android`, JDK 17, Gradle wrapper
9.3.1, Android SDK `platforms;android-37.0` / build-tools 36.0.0 and NDK 27.2.12479018.

```sh
rustup target add aarch64-linux-android
export ANDROID_NDK_HOME=/path/to/android-sdk/ndk/27.2.12479018
scripts/build-native.sh          # builds ui crate + LFM3 engine -> librune_mobile.so
./gradlew :app:lintDebug :app:assembleDebug
```

`scripts/build-native.sh` uses the NDK shader compiler (`GLSLC` overrides) and 16 KiB
ELF alignment. `local.properties` can set `sdk.dir=/path/to/android-sdk`.

Rust checks (host UI tests do not need a GPU or model):

```sh
cargo fmt --manifest-path engine/Cargo.toml --check
cargo clippy --manifest-path engine/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path engine/Cargo.toml --locked
cargo fmt --manifest-path ui/Cargo.toml --check
cargo clippy --manifest-path ui/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path ui/Cargo.toml --locked --lib
```

Explicit device Vulkan checks (Mesa lavapipe in CI) remain in `.github/workflows/android.yml`
and `docs/`. The engine tests include bit-exact codebook checks (196,608 values), CPU
reconstruction projections with the documented tolerance and a reduced complete-model
flow; they do not prove complete LFM3 1.7B equivalence. Kani properties and limits are
recorded in [opti.md](opti.md). See [docs/s24-validation.md](docs/s24-validation.md)
before reporting results.

## Credits and licences

- [Rune](https://github.com/anomalyco/rune) — UI framework (widgets, text, rendering) used
  for the mobile interface; MIT.
- Rune Desktop / Trellis 3 — Estampe landscape plate (`estampe.ascii`), palette and
  design tokens reused in the Android UI.
- [ExLlamaV3](https://github.com/turboderp-org/exllamav3) — EXL3 format and reference
  algorithms (MIT).
- [Nathanw1014 and the ggml authors](https://github.com/halo-box/strix-llama.cpp/pull/204)
  — Vulkan register-window trellis decoding algorithm.
- [Liquid AI](https://huggingface.co/LiquidAI/LFM3-1.7B) — LFM3 model architecture and
  weights (weights distributed separately).
- [Hugging Face Tokenizers](https://github.com/huggingface/tokenizers) and
  [ash](https://github.com/ash-rs/ash) — tokenization and Vulkan bindings.
- Schibsted Grotesk and Open Mono fonts — SIL Open Font License; licence texts are in
  `ui/fonts/`.

Code is MIT licensed; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and
[LICENSE](LICENSE).
