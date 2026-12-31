//! sls-mod - first proof that the pipeline works.
//!
//! What it does: hooks `UnityEngine.UI.Text.set_text`. The first time the game
//! draws any text after the mod is live, it swaps that string for "MOD OK" and
//! logs the original. Every step goes to logcat under the tag `sls-mod`.
//!
//! If a screenshot shows "MOD OK" anywhere on screen, the whole chain is proven:
//! library loaded inside the game process -> il2cpp resolved -> managed hook
//! installed -> managed field written.
//!
//! Nothing here touches game files. It is loaded from outside.

use cleat::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static FIRED: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU32 = AtomicU32::new(0);

#[cleat::main]
fn start() -> Result<()> {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("sls-mod"),
    );
    log::info!("sls-mod: runtime up, installing hook on UnityEngine.UI.Text.set_text");
    Ok(())
}

#[cleat::hook("UnityEngine.UI", "UnityEngine.UI.Text", "set_text")]
fn set_text(this: &Object, text: Il2CppString) -> Result<()> {
    let n = CALLS.fetch_add(1, Ordering::Relaxed);
    if n < 3 {
        log::info!("sls-mod: set_text call #{} = {:?}", n, text.to_string_lossy());
    }
    if !FIRED.swap(true, Ordering::SeqCst) {
        log::info!("sls-mod: replacing first text {:?} -> \"MOD OK\"", text.to_string_lossy());
        let replacement = Il2CppString::try_new("MOD OK")?;
        return set_text::original(this, replacement);
    }
    set_text::original(this, text)
}
