# sls-mod

Mod code for Streamer Life Simulator (Unity 2022.3, IL2CPP, arm64).

This repo holds **only mod source**. No game files, no APK, no assets.

## What it is

A Rust `cdylib` built with [cleat](https://crates.io/crates/cleat) 0.3.1
(`unity-2022-3` feature). cleat gives managed reflection, field read/write,
method calls, native hooks (Frida Gum, statically linked - no root, no
frida-server) and multi-frame scheduling.

## First proof

`src/lib.rs` hooks `UnityEngine.UI.Text.set_text` and replaces the first text
the game draws with `MOD OK`, logging every step to logcat under the tag
`sls-mod`.

If `MOD OK` shows up on screen, the whole chain works:
library loaded in-process -> il2cpp resolved -> managed hook -> managed write.

## Build

Locally: Rust + Android NDK + `cargo install cargo-ndk`, then

    cargo ndk -t arm64-v8a build --release

Output: `target/aarch64-linux-android/release/libsls_mod.so`

CI builds the same thing on every push (`.github/workflows/build.yml`) and
uploads the `.so` as an artifact.

## How it gets loaded

The mod is loaded from the game's own `libil2cpp.so`: a pointer is written into
the library's `.init_array`, which Android's linker calls at load time. No
third-party loader, no root, no container.
