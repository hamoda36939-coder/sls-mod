//! sls-mod - graphics post-processing for Streamer Life Simulator.
//!
//! Loaded from libil2cpp.so's .init_array; runs inside the game process.
//! Nothing here touches game files.
//!
//! Build 1 (this one): colour grading via a full-screen pass injected at
//! eglSwapBuffers. Toggle and tune it in
//!   /sdcard/Android/data/com.CheesecakeDev.StreamerLifeSimulator/files/slsmod.cfg

mod gfx;
mod ui;
mod android;

use cleat::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};

static FIRED: AtomicBool = AtomicBool::new(false);

#[cleat::main]
fn start() -> Result<()> {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("sls-mod"),
    );
    log::info!("sls-mod: runtime up");
    let installed = gfx::install();
    log::info!("sls-mod: post pass installed = {}", installed);
    Ok(())
}

/// Load-path proof: the first UI text the game draws becomes "MOD OK".
/// Harmless if the pass is off; it only fires once.
#[cleat::hook("UnityEngine.UI", "UnityEngine.UI.Text", "set_text")]
fn set_text(this: &Object, text: Il2CppString) -> Result<()> {
    if !FIRED.swap(true, Ordering::SeqCst) {
        log::info!("sls-mod: load proof fired, first text was {:?}", text.to_string_lossy());
        let r = Il2CppString::try_new("MOD OK")?;
        return set_text::original(this, r);
    }
    set_text::original(this, text)
}
