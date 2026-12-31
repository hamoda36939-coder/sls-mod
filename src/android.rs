//! The Java bridge: WebView overlay.
//!
//! All UI-thread work happens in `slsmod.SlsOverlay` (shipped as an extra dex).
//! From here we only find the running Activity and call into it.

use jni::objects::{JClass, JObject, JValue};
use jni::{JNIEnv, JavaVM};
use std::ffi::c_void;
use std::os::raw::{c_char, c_int};

extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type GetVms = unsafe extern "C" fn(*mut *mut c_void, c_int, *mut c_int) -> c_int;

/// The process VM, looked up once. jni::JavaVM is a transparent wrapper with no
/// destructor, so rebuilding a handle from this pointer is safe and cheap.
static mut VMP: *mut c_void = std::ptr::null_mut();

unsafe fn find_vm() -> *mut c_void {
    if !VMP.is_null() {
        return VMP;
    }
    let sym = dlsym(
        std::ptr::null_mut(),
        b"JNI_GetCreatedJavaVMs\0".as_ptr() as *const c_char,
    );
    if sym.is_null() {
        return std::ptr::null_mut();
    }
    let f: GetVms = std::mem::transmute(sym);
    let mut vms: [*mut c_void; 1] = [std::ptr::null_mut()];
    let mut n: c_int = 0;
    let rc = f(vms.as_mut_ptr(), 1, &mut n);
    if rc != 0 || n < 1 || vms[0].is_null() {
        return std::ptr::null_mut();
    }
    VMP = vms[0];
    VMP
}

/// One leaked JavaVM handle, so the attached env can live for the whole run.
static mut VMREF: *const JavaVM = std::ptr::null();

unsafe fn vm_ref() -> Option<&'static JavaVM> {
    if !VMREF.is_null() {
        return Some(&*VMREF);
    }
    let p = find_vm();
    if p.is_null() {
        return None;
    }
    let vm = JavaVM::from_raw(p as *mut jni::sys::JavaVM).ok()?;
    let leaked: &'static JavaVM = Box::leak(Box::new(vm));
    VMREF = leaked as *const JavaVM;
    Some(leaked)
}

/// Attach the calling thread for good (the render thread is long-lived).
fn attach() -> Option<JNIEnv<'static>> {
    unsafe {
        match vm_ref()?.attach_current_thread_permanently() {
            Ok(e) => Some(e),
            Err(e) => {
                log::warn!("sls-mod: jni attach failed: {}", e);
                None
            }
        }
    }
}

/// The Activity the game is running in.
fn current_activity(env: &mut JNIEnv) -> Option<JObject<'static>> {
    let cls = env.find_class("com/unity3d/player/UnityPlayer").ok()?;
    let f = env
        .get_static_field(&cls, "currentActivity", "Landroid/app/Activity;")
        .ok()?;
    let obj = f.l().ok()?;
    if obj.is_null() {
        return None;
    }
    Some(unsafe { JObject::from_raw(obj.into_raw()) })
}

/// Resolve slsmod.SlsOverlay through the app's own class loader. A bare
/// FindClass from a native thread would use the system loader and miss it.
fn overlay_class<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> Option<JClass<'a>> {
    if let Ok(loader) = env.call_method(
        activity,
        "getClassLoader",
        "()Ljava/lang/ClassLoader;",
        &[],
    ) {
        if let Ok(obj) = loader.l() {
            if let Ok(name) = env.new_string("slsmod.SlsOverlay") {
                if let Ok(c) = env.call_method(
                    &obj,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[JValue::Object(&name)],
                ) {
                    if let Ok(co) = c.l() {
                        if !co.is_null() {
                            return Some(unsafe { JClass::from_raw(co.into_raw()) });
                        }
                    }
                }
            }
        }
    }
    env.find_class("slsmod/SlsOverlay").ok()
}

/// Install the overlay with the given HTML. Returns false on any failure.
pub fn init(html: &str) -> bool {
    let mut env = match attach() {
        Some(x) => x,
        None => {
            log::warn!("sls-mod: no JavaVM, webview off");
            return false;
        }
    };
    let activity = match current_activity(&mut env) {
        Some(a) => a,
        None => {
            log::warn!("sls-mod: currentActivity not found");
            return false;
        }
    };
    let cls = match overlay_class(&mut env, &activity) {
        Some(c) => c,
        None => {
            log::warn!("sls-mod: SlsOverlay class not found");
            return false;
        }
    };
    let js = match env.new_string(html) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let r = env.call_static_method(
        cls,
        "init",
        "(Landroid/app/Activity;Ljava/lang/String;)V",
        &[JValue::Object(&activity), JValue::Object(&js)],
    );
    match r {
        Ok(_) => {
            log::info!("sls-mod: webview init called");
            true
        }
        Err(e) => {
            log::warn!("sls-mod: webview init failed: {}", e);
            false
        }
    }
}

/// Show/hide the overlay.
pub fn toggle() -> bool {
    let mut env = match attach() {
        Some(x) => x,
        None => return false,
    };
    let activity = match current_activity(&mut env) {
        Some(a) => a,
        None => return false,
    };
    let cls = match overlay_class(&mut env, &activity) {
        Some(c) => c,
        None => return false,
    };
    env.call_static_method(cls, "toggle", "()V", &[]).is_ok()
}

/// True when the Java side says the view exists.
pub fn ready() -> bool {
    let mut env = match attach() {
        Some(x) => x,
        None => return false,
    };
    let activity = match current_activity(&mut env) {
        Some(a) => a,
        None => return false,
    };
    let cls = match overlay_class(&mut env, &activity) {
        Some(c) => c,
        None => return false,
    };
    env.call_static_method(cls, "ready", "()Z", &[])
        .ok()
        .and_then(|v| v.z().ok())
        .unwrap_or(false)
}

/// Demo page: one button and a counter, to prove the mechanism on device.
pub const DEMO_HTML: &str = r#"<!doctype html>
<html><head><meta name="viewport" content="width=device-width,initial-scale=1">
<style>
body{font-family:sans-serif;background:#12161d;color:#e8eef7;display:flex;
flex-direction:column;align-items:center;justify-content:center;height:100vh;margin:0}
h1{font-size:22px;margin:0 0 18px}
#n{font-size:64px;font-weight:700;color:#4fd1c5;margin:10px 0 22px}
button{font-size:22px;padding:16px 34px;border-radius:12px;border:0;
background:#4fd1c5;color:#08131a;font-weight:700}
</style></head>
<body>
<h1>sls-mod webview</h1>
<div id="n">0</div>
<button onclick="document.getElementById('n').textContent=++c">TAP</button>
<script>var c=0;</script>
</body></html>"#;
