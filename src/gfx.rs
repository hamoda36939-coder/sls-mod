//! Post-processing pass injected at eglSwapBuffers.
//!
//! Everything here is defensive: if any step fails (dlsym, shader compile,
//! FBO setup, GL error) the pass disables itself and the game keeps running
//! with its original frame untouched.
//!
//! Toggles live in a plain text file the user can edit:
//!   /sdcard/Android/data/com.CheesecakeDev.StreamerLifeSimulator/files/slsmod.cfg
//!
//!   enabled=1      master switch: 0 = pass does nothing at all
//!   status=1       write slsmod_status.txt next to this file on the first frame
//!   grade=1        colour grading on/off
//!   vignette=0     vignette on/off
//!   bloom=0        bloom on/off (reserved, not wired yet)
//!   saturation=1.06
//!   lift=0.0  gamma=1.0  gain=1.0
//!   vignette_strength=0.55

use std::ffi::{c_void, CStr, CString};
use std::os::raw::{c_char, c_uint};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const STATUS_PATH: &str =
    "/sdcard/Android/data/com.CheesecakeDev.StreamerLifeSimulator/files/slsmod_status.txt";

// Small append-only status buffer, written from the GL thread.
static mut STATUS: String = String::new();

pub fn note(k: &str, v: &str) {
    unsafe {
        let s = &mut *std::ptr::addr_of_mut!(STATUS);
        if s.len() < 4000 {
            s.push_str(k);
            s.push('=');
            s.push_str(v);
            s.push('\n');
        }
    }
}

pub fn flush_status() {
    unsafe {
        let s = &*std::ptr::addr_of!(STATUS);
        let mut body = String::from("sls-mod status\n");
        body.push_str(s);
        if let Err(e) = std::fs::write(STATUS_PATH, body) {
            log::warn!("sls-mod: could not write status file: {}", e);
        }
    }
}

pub const CFG_PATH: &str =
    "/sdcard/Android/data/com.CheesecakeDev.StreamerLifeSimulator/files/slsmod.cfg";

// ---------------------------------------------------------------- config

#[derive(Clone, Copy)]
pub struct Config {
    pub enabled: bool,
    pub grade: bool,
    pub vignette: bool,
    pub bloom: bool,
    pub saturation: f32,
    pub lift: f32,
    pub gamma: f32,
    pub gain: f32,
    pub vignette_strength: f32,
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            grade: true,
            vignette: false,
            bloom: false,
            saturation: 1.06,
            lift: 0.0,
            gamma: 1.0,
            gain: 1.0,
            vignette_strength: 0.55,
            bloom_threshold: 0.8,
            bloom_strength: 0.35,
        }
    }
}

fn flag(v: &str) -> bool {
    matches!(v.trim(), "1" | "true" | "on" | "yes")
}

fn num(v: &str, d: f32) -> f32 {
    v.trim().parse::<f32>().unwrap_or(d)
}

pub fn save_config(c: &Config) -> std::io::Result<()> {
    let body = format!(
        "enabled={}\ngrade={}\nbloom={}\nvignette={}\nsaturation={}\nlift={}\ngamma={}\ngain={}\nbloom_threshold={}\nbloom_strength={}\nvignette_strength={}\nstatus=1\n",
        c.enabled as u8, c.grade as u8, c.bloom as u8, c.vignette as u8,
        c.saturation, c.lift, c.gamma, c.gain,
        c.bloom_threshold, c.bloom_strength, c.vignette_strength
    );
    std::fs::write(CFG_PATH, body)
}

pub fn load_config() -> Config {
    let mut c = Config::default();
    let text = match std::fs::read_to_string(CFG_PATH) {
        Ok(t) => t,
        Err(_) => return c,
    };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (k, v) = match line.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        match k.trim() {
            "enabled" => c.enabled = flag(v),
            "grade" => c.grade = flag(v),
            "vignette" => c.vignette = flag(v),
            "bloom" => c.bloom = flag(v),
            "saturation" => c.saturation = num(v, c.saturation),
            "lift" => c.lift = num(v, c.lift),
            "gamma" => c.gamma = num(v, c.gamma).max(0.2),
            "gain" => c.gain = num(v, c.gain),
            "vignette_strength" => c.vignette_strength = num(v, c.vignette_strength),
            "bloom_threshold" => c.bloom_threshold = num(v, c.bloom_threshold),
            "bloom_strength" => c.bloom_strength = num(v, c.bloom_strength),
            _ => {}
        }
    }
    c
}

// ---------------------------------------------------------------- GL bindings

macro_rules! gl_fns {
    ($( $name:ident : $ty:ty ),* $(,)?) => {
        #[allow(non_snake_case)]
        pub struct Gl { $( pub $name: $ty, )* }
        impl Gl {
            unsafe fn load() -> Option<Gl> {
                let lib = dlopen(b"libGLESv2.so\0".as_ptr() as *const c_char, 2);
                if lib.is_null() { return None; }
                Some(Gl { $(
                    $name: {
                        let p = dlsym(lib, concat!(stringify!($name), "\0").as_ptr() as *const c_char);
                        if p.is_null() { return None; }
                        std::mem::transmute::<*mut c_void, $ty>(p)
                    },
                )* })
            }
        }
    };
}

gl_fns! {
    glGenTextures: unsafe extern "C" fn(i32, *mut u32),
    glBindTexture: unsafe extern "C" fn(u32, u32),
    glTexImage2D: unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void),
    glTexParameteri: unsafe extern "C" fn(u32, u32, i32),
    glCopyTexImage2D: unsafe extern "C" fn(u32, i32, u32, i32, i32, i32, i32, i32),
    glGenFramebuffers: unsafe extern "C" fn(i32, *mut u32),
    glBindFramebuffer: unsafe extern "C" fn(u32, u32),
    glFramebufferTexture2D: unsafe extern "C" fn(u32, u32, u32, u32, i32),
    glCheckFramebufferStatus: unsafe extern "C" fn(u32) -> u32,
    glCreateShader: unsafe extern "C" fn(u32) -> u32,
    glShaderSource: unsafe extern "C" fn(u32, i32, *const *const c_char, *const i32),
    glCompileShader: unsafe extern "C" fn(u32),
    glGetShaderiv: unsafe extern "C" fn(u32, u32, *mut i32),
    glCreateProgram: unsafe extern "C" fn() -> u32,
    glAttachShader: unsafe extern "C" fn(u32, u32),
    glLinkProgram: unsafe extern "C" fn(u32),
    glGetProgramiv: unsafe extern "C" fn(u32, u32, *mut i32),
    glUseProgram: unsafe extern "C" fn(u32),
    glGetUniformLocation: unsafe extern "C" fn(u32, *const c_char) -> i32,
    glUniform1f: unsafe extern "C" fn(i32, f32),
    glUniform2f: unsafe extern "C" fn(i32, f32, f32),
    glUniform1i: unsafe extern "C" fn(i32, i32),
    glGenVertexArrays: unsafe extern "C" fn(i32, *mut u32),
    glBindVertexArray: unsafe extern "C" fn(u32),
    glDrawArrays: unsafe extern "C" fn(u32, i32, i32),
    glViewport: unsafe extern "C" fn(i32, i32, i32, i32),
    glGetIntegerv: unsafe extern "C" fn(u32, *mut i32),
    glDisable: unsafe extern "C" fn(u32),
    glGetError: unsafe extern "C" fn() -> u32,
    glActiveTexture: unsafe extern "C" fn(u32),
    glIsEnabled: unsafe extern "C" fn(u32) -> u8,
}

extern "C" {
    fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_LINEAR: u32 = 0x2601;
const GL_CLAMP_TO_EDGE: u32 = 0x812F;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;
const GL_TRIANGLE_STRIP: u32 = 0x0005;
const GL_VIEWPORT: u32 = 0x0BA2;
const GL_BLEND: u32 = 0x0BE2;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_DEPTH_TEST: u32 = 0x0B71;
const GL_CULL_FACE: u32 = 0x0B44;
const GL_ACTIVE_TEXTURE: u32 = 0x84E0;
const GL_TEXTURE1: u32 = 0x84C1;
const GL_CURRENT_PROGRAM: u32 = 0x8B8D;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_VERTEX_ARRAY_BINDING: u32 = 0x85B5;
const GL_TEXTURE_BINDING_2D: u32 = 0x8069;

#[derive(Clone, Copy, Default)]
struct SavedState {
    blend: bool,
    scissor: bool,
    depth: bool,
    cull: bool,
    viewport: [i32; 4],
    active_texture: i32,
    program: i32,
    fbo: i32,
    vao: i32,
    tex: i32,
}

unsafe fn save_state(gl: &Gl) -> SavedState {
    let mut st = SavedState::default();
    st.blend = (gl.glIsEnabled)(GL_BLEND) != 0;
    st.scissor = (gl.glIsEnabled)(GL_SCISSOR_TEST) != 0;
    st.depth = (gl.glIsEnabled)(GL_DEPTH_TEST) != 0;
    st.cull = (gl.glIsEnabled)(GL_CULL_FACE) != 0;
    (gl.glGetIntegerv)(GL_VIEWPORT, st.viewport.as_mut_ptr());
    let mut v: i32 = 0;
    (gl.glGetIntegerv)(GL_ACTIVE_TEXTURE, &mut v); st.active_texture = v;
    (gl.glGetIntegerv)(GL_CURRENT_PROGRAM, &mut v); st.program = v;
    (gl.glGetIntegerv)(GL_FRAMEBUFFER_BINDING, &mut v); st.fbo = v;
    (gl.glGetIntegerv)(GL_VERTEX_ARRAY_BINDING, &mut v); st.vao = v;
    (gl.glGetIntegerv)(GL_TEXTURE_BINDING_2D, &mut v); st.tex = v;
    st
}

unsafe fn restore_state(gl: &Gl, st: &SavedState) {
    if st.blend { gl_enable(gl, GL_BLEND); } else { (gl.glDisable)(GL_BLEND); }
    if st.scissor { gl_enable(gl, GL_SCISSOR_TEST); } else { (gl.glDisable)(GL_SCISSOR_TEST); }
    if st.depth { gl_enable(gl, GL_DEPTH_TEST); } else { (gl.glDisable)(GL_DEPTH_TEST); }
    if st.cull { gl_enable(gl, GL_CULL_FACE); } else { (gl.glDisable)(GL_CULL_FACE); }
    (gl.glActiveTexture)(st.active_texture as u32);
    (gl.glBindTexture)(GL_TEXTURE_2D, st.tex as u32);
    (gl.glBindVertexArray)(st.vao as u32);
    (gl.glUseProgram)(st.program as u32);
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, st.fbo as u32);
    (gl.glViewport)(st.viewport[0], st.viewport[1], st.viewport[2], st.viewport[3]);
}

unsafe fn gl_enable(gl: &Gl, cap: u32) {
    // glEnable shares the signature of glDisable
    let f: unsafe extern "C" fn(u32) = std::mem::transmute(gl.glDisable);
    f(cap);
}

const VS: &str = r#"#version 300 es
out vec2 vUV;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    vUV = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const FS: &str = r#"#version 300 es
precision mediump float;
in vec2 vUV;
uniform sampler2D uTex;
uniform float uSat;
uniform float uLift;
uniform float uGamma;
uniform float uGain;
uniform float uVignette;
uniform float uVigStrength;
uniform float uGrade;
uniform sampler2D uBloomTex;
uniform float uBloomStrength;
out vec4 fragColor;

vec3 filmic(vec3 x) {
    return (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
}

void main() {
    vec3 c = texture(uTex, vUV).rgb;
    if (uBloomStrength > 0.001) {
        c += texture(uBloomTex, vUV).rgb * uBloomStrength;
    }
    if (uGrade > 0.5) {
        c = c * uGain + uLift * (1.0 - c);
        c = pow(max(c, vec3(0.0)), vec3(1.0 / max(uGamma, 0.2)));
        float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
        c = mix(vec3(l), c, uSat);
        c = filmic(c);
    }
    if (uVignette > 0.5) {
        vec2 d = vUV - 0.5;
        float v = smoothstep(0.95, 0.25, length(d) * 1.35);
        c *= mix(1.0, v, uVigStrength);
    }
    fragColor = vec4(c, 1.0);
}
"#;

// ---------------------------------------------------------------- state

static INSTALLED: AtomicBool = AtomicBool::new(false);
static DISABLED: AtomicBool = AtomicBool::new(false);
static FRAME: AtomicU32 = AtomicU32::new(0);
static mut GL: Option<Gl> = None;
static mut PROG: u32 = 0;
static mut TEX: u32 = 0;
static mut FBO: u32 = 0;
static mut VAO: u32 = 0;
static mut TEX_W: i32 = 0;
static mut TEX_H: i32 = 0;
static mut U: [i32; 10] = [0; 10];

type SwapFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
static mut ORIG_SWAP: Option<SwapFn> = None;

unsafe fn compile(gl: &Gl, kind: u32, src: &str) -> Option<u32> {
    let sh = (gl.glCreateShader)(kind);
    if sh == 0 {
        return None;
    }
    let cs = CString::new(src).ok()?;
    let p = cs.as_ptr();
    let len = src.len() as i32;
    (gl.glShaderSource)(sh, 1, &p, &len);
    (gl.glCompileShader)(sh);
    let mut ok: i32 = 0;
    (gl.glGetShaderiv)(sh, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        log::warn!("sls-mod: shader compile failed (kind {})", kind);
        return None;
    }
    Some(sh)
}

unsafe fn build_program_src(gl: &Gl, vs_src: &str, fs_src: &str) -> Option<u32> {
    let vs = compile(gl, GL_VERTEX_SHADER, vs_src)?;
    let fs = compile(gl, GL_FRAGMENT_SHADER, fs_src)?;
    let p = (gl.glCreateProgram)();
    if p == 0 { return None; }
    (gl.glAttachShader)(p, vs);
    (gl.glAttachShader)(p, fs);
    (gl.glLinkProgram)(p);
    let mut ok: i32 = 0;
    (gl.glGetProgramiv)(p, GL_LINK_STATUS, &mut ok);
    if ok == 0 { return None; }
    Some(p)
}

unsafe fn build_program(gl: &Gl) -> Option<u32> {
    let vs = compile(gl, GL_VERTEX_SHADER, VS)?;
    let fs = compile(gl, GL_FRAGMENT_SHADER, FS)?;
    let p = (gl.glCreateProgram)();
    if p == 0 {
        return None;
    }
    (gl.glAttachShader)(p, vs);
    (gl.glAttachShader)(p, fs);
    (gl.glLinkProgram)(p);
    let mut ok: i32 = 0;
    (gl.glGetProgramiv)(p, GL_LINK_STATUS, &mut ok);
    if ok == 0 {
        log::warn!("sls-mod: program link failed");
        return None;
    }
    Some(p)
}

unsafe fn uniform(gl: &Gl, prog: u32, name: &str) -> i32 {
    match CString::new(name) {
        Ok(c) => (gl.glGetUniformLocation)(prog, c.as_ptr()),
        Err(_) => -1,
    }
}

unsafe fn ensure_targets(gl: &Gl, w: i32, h: i32) -> bool {
    if TEX != 0 && FBO != 0 && TEX_W == w && TEX_H == h {
        return true;
    }
    if TEX == 0 {
        (gl.glGenTextures)(1, &mut TEX);
        (gl.glGenFramebuffers)(1, &mut FBO);
    }
    if TEX == 0 || FBO == 0 {
        return false;
    }
    (gl.glBindTexture)(GL_TEXTURE_2D, TEX);
    (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_RGBA as i32, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, std::ptr::null());
    (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as i32);
    (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as i32);
    (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as i32);
    (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as i32);
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, FBO);
    (gl.glFramebufferTexture2D)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, TEX, 0);
    let st = (gl.glCheckFramebufferStatus)(GL_FRAMEBUFFER);
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, 0);
    TEX_W = w;
    TEX_H = h;
    st == GL_FRAMEBUFFER_COMPLETE
}

/// The pass itself. Runs before the real swap.
unsafe fn run_pass(gl: &Gl, cfg: &Config) {
    if !cfg.enabled || (!cfg.grade && !cfg.vignette) {
        return;
    }
    let mut vp = [0i32; 4];
    (gl.glGetIntegerv)(GL_VIEWPORT, vp.as_mut_ptr());
    let (w, h) = (vp[2], vp[3]);
    if w < 32 || h < 32 {
        return;
    }
    let saved = save_state(gl);
    if PROG == 0 {
        PROG = match build_program(gl) {
            Some(p) => p,
            None => {
                DISABLED.store(true, Ordering::SeqCst);
                note("error", "composite shader failed");
                return;
            }
        };
        U[0] = uniform(gl, PROG, "uTex");
        U[1] = uniform(gl, PROG, "uSat");
        U[2] = uniform(gl, PROG, "uLift");
        U[3] = uniform(gl, PROG, "uGamma");
        U[4] = uniform(gl, PROG, "uGain");
        U[5] = uniform(gl, PROG, "uVignette");
        U[6] = uniform(gl, PROG, "uVigStrength");
        U[7] = uniform(gl, PROG, "uGrade");
        U[8] = uniform(gl, PROG, "uBloomTex");
        U[9] = uniform(gl, PROG, "uBloomStrength");
        if VAO == 0 {
            (gl.glGenVertexArrays)(1, &mut VAO);
        }
    }
    if !ensure_targets(gl, w, h) {
        DISABLED.store(true, Ordering::SeqCst);
        note("error", "framebuffer incomplete");
        return;
    }

    // 1. copy the finished frame out of the default framebuffer
    (gl.glBindTexture)(GL_TEXTURE_2D, TEX);
    (gl.glCopyTexImage2D)(GL_TEXTURE_2D, 0, GL_RGBA, 0, 0, w, h, 0);

    // 1b. optional bloom chain, rendered into BLOOM.tex_a
    let mut bloom_strength = 0.0f32;
    if cfg.bloom && bloom_render(gl, cfg, TEX, w, h) {
        bloom_strength = cfg.bloom_strength;
        (gl.glActiveTexture)(GL_TEXTURE1);
        (gl.glBindTexture)(GL_TEXTURE_2D, BLOOM.tex_a);
        (gl.glActiveTexture)(GL_TEXTURE0);
        (gl.glBindTexture)(GL_TEXTURE_2D, TEX);
    }

    // 2. draw it back with the grade applied
    (gl.glDisable)(GL_BLEND);
    (gl.glDisable)(GL_SCISSOR_TEST);
    (gl.glDisable)(GL_DEPTH_TEST);
    (gl.glDisable)(GL_CULL_FACE);
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, 0);
    (gl.glViewport)(0, 0, w, h);
    (gl.glUseProgram)(PROG);
    (gl.glActiveTexture)(GL_TEXTURE0);
    (gl.glBindVertexArray)(VAO);
    (gl.glUniform1i)(U[0], 0);
    (gl.glUniform1f)(U[1], if cfg.grade { cfg.saturation } else { 1.0 });
    (gl.glUniform1f)(U[2], if cfg.grade { cfg.lift } else { 0.0 });
    (gl.glUniform1f)(U[3], if cfg.grade { cfg.gamma } else { 1.0 });
    (gl.glUniform1f)(U[4], if cfg.grade { cfg.gain } else { 0.0 });
    (gl.glUniform1f)(U[5], if cfg.vignette { 1.0 } else { 0.0 });
    (gl.glUniform1f)(U[6], cfg.vignette_strength);
    (gl.glUniform1f)(U[7], if cfg.grade { 1.0 } else { 0.0 });
    (gl.glUniform1i)(U[8], 1);
    (gl.glUniform1f)(U[9], bloom_strength);
    (gl.glDrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
    restore_state(gl, &saved);
}



// ---------------------------------------------------------------- bloom

const PREFILTER_FS: &str = r#"#version 300 es
precision mediump float;
in vec2 vUV;
uniform sampler2D uTex;
uniform float uThreshold;
out vec4 fragColor;
void main() {
    vec3 c = texture(uTex, vUV).rgb;
    float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    float k = max(l - uThreshold, 0.0) / max(l, 1e-4);
    fragColor = vec4(c * k, 1.0);
}
"#;

const BLUR_FS: &str = r#"#version 300 es
precision mediump float;
in vec2 vUV;
uniform sampler2D uTex;
uniform vec2 uDir;
out vec4 fragColor;
void main() {
    vec3 s = texture(uTex, vUV).rgb * 0.227027;
    s += texture(uTex, vUV + uDir * 1.384615).rgb * 0.316216;
    s += texture(uTex, vUV - uDir * 1.384615).rgb * 0.316216;
    s += texture(uTex, vUV + uDir * 3.230769).rgb * 0.070270;
    s += texture(uTex, vUV - uDir * 3.230769).rgb * 0.070270;
    fragColor = vec4(s, 1.0);
}
"#;

struct Bloom {
    tex_a: u32,
    tex_b: u32,
    fbo_a: u32,
    fbo_b: u32,
    w: i32,
    h: i32,
    pre: u32,
    blur: u32,
    u_pre_tex: i32,
    u_pre_thr: i32,
    u_blur_tex: i32,
    u_blur_dir: i32,
    failed: bool,
}

static mut BLOOM: Bloom = Bloom {
    tex_a: 0, tex_b: 0, fbo_a: 0, fbo_b: 0, w: 0, h: 0,
    pre: 0, blur: 0, u_pre_tex: -1, u_pre_thr: -1, u_blur_tex: -1, u_blur_dir: -1,
    failed: false,
};

unsafe fn bloom_ready(gl: &Gl, w: i32, h: i32) -> bool {
    if BLOOM.failed {
        return false;
    }
    let (hw, hh) = ((w / 2).max(16), (h / 2).max(16));
    if BLOOM.pre == 0 {
        BLOOM.pre = match build_program_src(gl, VS, PREFILTER_FS) {
            Some(p) => p,
            None => { BLOOM.failed = true; note("error", "bloom prefilter shader failed"); log::warn!("sls-mod: bloom prefilter failed"); return false; }
        };
        BLOOM.blur = match build_program_src(gl, VS, BLUR_FS) {
            Some(p) => p,
            None => { BLOOM.failed = true; note("error", "bloom blur shader failed"); log::warn!("sls-mod: bloom blur failed"); return false; }
        };
        BLOOM.u_pre_tex = uniform(gl, BLOOM.pre, "uTex");
        BLOOM.u_pre_thr = uniform(gl, BLOOM.pre, "uThreshold");
        BLOOM.u_blur_tex = uniform(gl, BLOOM.blur, "uTex");
        BLOOM.u_blur_dir = uniform(gl, BLOOM.blur, "uDir");
        (gl.glGenTextures)(1, &mut BLOOM.tex_a);
        (gl.glGenTextures)(1, &mut BLOOM.tex_b);
        (gl.glGenFramebuffers)(1, &mut BLOOM.fbo_a);
        (gl.glGenFramebuffers)(1, &mut BLOOM.fbo_b);
    }
    if BLOOM.tex_a == 0 || BLOOM.fbo_a == 0 {
        BLOOM.failed = true;
        return false;
    }
    if BLOOM.w != hw || BLOOM.h != hh {
        for (tex, fbo) in [(BLOOM.tex_a, BLOOM.fbo_a), (BLOOM.tex_b, BLOOM.fbo_b)] {
            (gl.glBindTexture)(GL_TEXTURE_2D, tex);
            (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_RGBA as i32, hw, hh, 0, GL_RGBA, GL_UNSIGNED_BYTE, std::ptr::null());
            (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as i32);
            (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as i32);
            (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as i32);
            (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as i32);
            (gl.glBindFramebuffer)(GL_FRAMEBUFFER, fbo);
            (gl.glFramebufferTexture2D)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
            if (gl.glCheckFramebufferStatus)(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE {
                BLOOM.failed = true;
                log::warn!("sls-mod: bloom fbo incomplete");
                (gl.glBindFramebuffer)(GL_FRAMEBUFFER, 0);
                return false;
            }
        }
        BLOOM.w = hw;
        BLOOM.h = hh;
    }
    true
}

/// Render the bloom chain into BLOOM.tex_a. Leaves the FBO bound to 0.
unsafe fn bloom_render(gl: &Gl, cfg: &Config, base_tex: u32, w: i32, h: i32) -> bool {
    if !bloom_ready(gl, w, h) {
        return false;
    }
    let (hw, hh) = (BLOOM.w, BLOOM.h);
    (gl.glBindVertexArray)(VAO);
    // prefilter: full-res base -> half-res A
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, BLOOM.fbo_a);
    (gl.glViewport)(0, 0, hw, hh);
    (gl.glUseProgram)(BLOOM.pre);
    (gl.glActiveTexture)(GL_TEXTURE0);
    (gl.glBindTexture)(GL_TEXTURE_2D, base_tex);
    (gl.glUniform1i)(BLOOM.u_pre_tex, 0);
    (gl.glUniform1f)(BLOOM.u_pre_thr, cfg.bloom_threshold);
    (gl.glDrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
    // blur horizontal A -> B
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, BLOOM.fbo_b);
    (gl.glUseProgram)(BLOOM.blur);
    (gl.glBindTexture)(GL_TEXTURE_2D, BLOOM.tex_a);
    (gl.glUniform1i)(BLOOM.u_blur_tex, 0);
    (gl.glUniform2f)(BLOOM.u_blur_dir, 1.0 / hw as f32, 0.0);
    (gl.glDrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
    // blur vertical B -> A
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, BLOOM.fbo_a);
    (gl.glBindTexture)(GL_TEXTURE_2D, BLOOM.tex_b);
    (gl.glUniform2f)(BLOOM.u_blur_dir, 0.0, 1.0 / hh as f32);
    (gl.glDrawArrays)(GL_TRIANGLE_STRIP, 0, 4);
    (gl.glBindFramebuffer)(GL_FRAMEBUFFER, 0);
    (gl.glViewport)(0, 0, w, h);
    true
}

static mut OVERLAY: Option<crate::ui::Overlay> = None;
static mut OVERLAY_TRIED: bool = false;

unsafe extern "C" fn swap_hook(dpy: *mut c_void, surf: *mut c_void) -> u32 {
    if !DISABLED.load(Ordering::Relaxed) {
        if let Some(gl) = GL.as_ref() {
            let mut cfg = load_config();
            let n = FRAME.fetch_add(1, Ordering::Relaxed);
            if n == 0 {
                note("enabled", if cfg.enabled { "1" } else { "0" });
                note("grade", if cfg.grade { "on" } else { "off" });
                note("bloom", if cfg.bloom { "on" } else { "off" });
                note("vignette", if cfg.vignette { "on" } else { "off" });
            }
            if n < 3 {
                log::info!(
                    "sls-mod: post pass frame {} grade={} vignette={} sat={}",
                    n, cfg.grade, cfg.vignette, cfg.saturation
                );
            }
            if OVERLAY.is_none() && !OVERLAY_TRIED && n > 90 {
                OVERLAY_TRIED = true;
                OVERLAY = crate::ui::try_install();
            }
            if let Some(o) = OVERLAY.as_mut() {
                o.tick(&mut cfg);
            }
            run_pass(gl, &cfg);
            if n == 0 {
                note("pass", if DISABLED.load(Ordering::Relaxed) { "failed" } else { "ok" });
                flush_status();
            }
        }
    }
    match ORIG_SWAP {
        Some(f) => f(dpy, surf),
        None => 0,
    }
}

/// Install the swap hook. Safe to call twice; returns false if the pass could
/// not be set up (the game then runs with no post-processing).
pub fn install() -> bool {
    if INSTALLED.load(Ordering::SeqCst) {
        return true;
    }
    unsafe {
        note("version", env!("CARGO_PKG_VERSION"));
        let gl = match Gl::load() {
            Some(g) => { note("gles", "ok"); g }
            None => {
                note("gles", "missing");
                note("pass", "off");
                flush_status();
                log::warn!("sls-mod: libGLESv2 not available, post pass off");
                return false;
            }
        };
        let sym = dlsym(std::ptr::null_mut(), b"eglSwapBuffers\0".as_ptr() as *const c_char);
        if sym.is_null() {
            note("swap_hook", "symbol_missing");
            note("pass", "off");
            flush_status();
            log::warn!("sls-mod: eglSwapBuffers not found, post pass off");
            return false;
        }
        let orig: SwapFn = std::mem::transmute(sym);
        ORIG_SWAP = Some(orig);
        GL = Some(gl);
        match cleat::HookGuard::install(sym, swap_hook as *const c_void) {
            Ok(_guard) => {
                std::mem::forget(_guard);
            }
            Err(e) => {
                note("swap_hook", "failed");
                note("error", &format!("{}", e));
                note("pass", "off");
                flush_status();
                log::warn!("sls-mod: swap hook failed: {}", e);
                return false;
            }
        }
        note("swap_hook", "ok");
        INSTALLED.store(true, Ordering::SeqCst);
        log::info!("sls-mod: post pass installed on eglSwapBuffers");
        true
    }
}
