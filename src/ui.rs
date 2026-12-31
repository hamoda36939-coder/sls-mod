//! In-game settings overlay.
//!
//! Five cloned UI Text elements: a small "SET" button, three rows that toggle
//! the passes, and one row that opens the games page. Nothing is built from scratch - the Text template is
//! cloned from one the game already renders, so font, material and canvas
//! are the game's own.
//!
//! Touch is read directly (Input.GetMouseButtonDown + mousePosition) instead
//! of uGUI Button.onClick, because that would need a managed delegate back
//! into Rust.
//!
//! Geometry is fixed: everything is anchored top-right, so the screen rect of
//! each element is known without asking the engine for world corners.

use cleat::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::gfx;

const BTN: f32 = 110.0; // element size in canvas units
const GAP: f32 = 8.0;

pub struct Overlay {
    pub installed: bool,
    pub open: bool,
    gear: Option<Object>,
    rows: [Option<Object>; 4],
    frames: u32,
    last_state: i32,
    touch_noted: bool,
    failed_noted: bool,
}

static WARNED: AtomicBool = AtomicBool::new(false);

fn find_input_class() -> Option<Class> {
    Class::find("UnityEngine.Input").ok()
}

fn mouse_down() -> bool {
    let c = match find_input_class() {
        Some(c) => c,
        None => return false,
    };
    c.invoke_static::<bool>("GetMouseButtonDown", (0i32,)).unwrap_or(false)
}

fn mouse_pos() -> (f32, f32) {
    let c = match find_input_class() {
        Some(c) => c,
        None => return (0.0, 0.0),
    };
    match c.invoke_static::<Vector3>("mousePosition", ()) {
        Ok(v) => (v.x, v.y),
        Err(_) => (0.0, 0.0),
    }
}

fn screen_size() -> (f32, f32) {
    let c = match Class::find("UnityEngine.Screen") {
        Ok(c) => c,
        Err(_) => return (1920.0, 1080.0),
    };
    let w = c.invoke_static::<i32>("get_width", ()).unwrap_or(1920) as f32;
    let h = c.invoke_static::<i32>("get_height", ()).unwrap_or(1080) as f32;
    (w, h)
}

/// Clone the game's own Text object into `parent`, anchored top-right at
/// (-x, -y) with the given size, showing `text`.
fn spawn_text(template: Object, parent: Object, x: f32, y: f32, w: f32, h: f32, text: &str) -> Option<Object> {
    let obj_cls = Class::find("UnityEngine.Object").ok()?;
    let clone = obj_cls
        .invoke_static::<Object>("Instantiate", (template,))
        .ok()?;
    let tr = clone.get::<Object>("transform").ok()?;
    tr.invoke_void("SetParent", (parent, false)).ok()?;

    let rt_cls = Class::find("UnityEngine.RectTransform").ok()?;
    let rt = clone.invoke::<Object>("GetComponent", (rt_cls.type_object().ok()?,)).ok()?;
    let a = Vector2::new(1.0, 1.0);
    rt.set("anchorMin", a).ok()?;
    rt.set("anchorMax", a).ok()?;
    rt.set("pivot", Vector2::new(0.5, 0.5)).ok()?;
    rt.set("sizeDelta", Vector2::new(w, h)).ok()?;
    rt.set("anchoredPosition", Vector2::new(-x, -y)).ok()?;

    if let Ok(s) = Il2CppString::try_new(text) {
        let _ = clone.set("text", s);
    }
    Some(clone)
}

fn refresh(cfg: &mut gfx::Config, rows: &[Option<Object>; 4]) {
    let labels = [
        format!("COLOUR {}", if cfg.grade { "ON" } else { "OFF" }),
        format!("BLOOM {}", if cfg.bloom { "ON" } else { "OFF" }),
        format!("VIGNETTE {}", if cfg.vignette { "ON" } else { "OFF" }),
        String::from("GAMES"),
    ];
    for (i, row) in rows.iter().enumerate() {
        if let Some(o) = row {
            if let Ok(s) = Il2CppString::try_new(&labels[i]) {
                let _ = o.set("text", s);
            }
        }
    }
}

impl Overlay {
    pub fn install() -> Option<Overlay> {
        let text_cls = Class::find("UnityEngine.UI.Text").ok()?;
        let template = text_cls.find_object(false).ok()??;
        let parent = template
            .get::<Object>("transform")
            .ok()?
            .get::<Object>("parent")
            .ok()?;

        let gear = spawn_text(template, parent, BTN / 2.0 + 12.0, BTN / 2.0 + 12.0, BTN, BTN, "SET")?;
        let mut rows: [Option<Object>; 4] = [None, None, None, None];
        for i in 0..4 {
            let y = BTN + 24.0 + (i as f32) * (BTN * 0.62 + GAP) + BTN * 0.31;
            let r = spawn_text(template, parent, 12.0 + 190.0, y, 380.0, BTN * 0.62, "---")?;
            let _ = r.get::<Object>("gameObject").ok()?.invoke_void("SetActive", (false,));
            rows[i] = Some(r);
        }
        let ok = crate::android::init();
        log::info!("sls-mod: overlay installed (webview init={})", ok);
        Some(Overlay { installed: true, open: false, gear: Some(gear), rows, frames: 0, last_state: -1, touch_noted: false, failed_noted: false })
    }

    /// Called once per frame from the swap hook.
    pub fn tick(&mut self, cfg: &mut gfx::Config) {
        if !self.installed {
            return;
        }
        // The page is created hidden and loaded when it is first opened, so
        // report the state whenever it changes instead of guessing once.
        self.frames = self.frames.saturating_add(1);
        if self.frames % 30 == 0 {
            let st = crate::android::state();
            if st != self.last_state {
                self.last_state = st;
                let label = match st {
                    1 => "ok asset",
                    2 => "ok inline",
                    3 => "ready",
                    _ => "failed",
                };
                gfx::note("webview", label);
            }
            if !self.touch_noted && crate::android::touch() {
                self.touch_noted = true;
                gfx::note("webview_touch", "ok");
            }
            if !self.failed_noted && self.frames >= 900 && st == 0 {
                self.failed_noted = true;
                gfx::note("webview", "failed");
            }
        }
        if !mouse_down() {
            return;
        }
        let (mx, my) = mouse_pos();
        let (sw, sh) = screen_size();

        // gear hit rect: top-right corner, screen coords
        let gx0 = sw - (BTN / 2.0 + 12.0) - BTN / 2.0;
        let gx1 = sw - (BTN / 2.0 + 12.0) + BTN / 2.0;
        let gy1 = sh - 12.0;
        let gy0 = sh - 12.0 - BTN;
        if mx >= gx0 && mx <= gx1 && my >= gy0 && my <= gy1 {
            self.open = !self.open;
            for r in self.rows.iter() {
                if let Some(o) = r {
                    if let Ok(g) = o.get::<Object>("gameObject") {
                        let _ = g.invoke_void("SetActive", (self.open,));
                    }
                }
            }
            return;
        }
        if !self.open {
            return;
        }
        for i in 0..4 {
            let y = BTN + 24.0 + (i as f32) * (BTN * 0.62 + GAP) + BTN * 0.31;
            let x0 = 12.0;
            let x1 = 12.0 + 380.0;
            let y1 = sh - (y - BTN * 0.31);
            let y0 = sh - (y + BTN * 0.31);
            if mx >= x0 && mx <= x1 && my >= y0 && my <= y1 {
                if i == 3 {
                    let ok = crate::android::toggle();
                    gfx::note("games", if ok { "opened" } else { "failed" });
                    return;
                }
                match i {
                    0 => cfg.grade = !cfg.grade,
                    1 => cfg.bloom = !cfg.bloom,
                    _ => cfg.vignette = !cfg.vignette,
                }
                refresh(cfg, &self.rows);
                if let Err(e) = gfx::save_config(cfg) {
                    log::warn!("sls-mod: could not save config: {}", e);
                }
                return;
            }
        }
    }
}

/// Never panics: on any failure the overlay is simply absent.
pub fn try_install() -> Option<Overlay> {
    let _guard = ThreadGuard::attach();
    match Overlay::install() {
        Some(o) => Some(o),
        None => {
            if !WARNED.swap(true, Ordering::SeqCst) {
                log::warn!("sls-mod: overlay could not be created (no Text template?)");
                gfx::note("overlay", "failed");
            }
            None
        }
    }
}
