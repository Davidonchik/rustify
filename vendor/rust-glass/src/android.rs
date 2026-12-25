//! What Android only offers through Java. The calls run on the Java UI thread,
//! which `android_main` is not. A Java exception ends the call and is cleared.

use std::sync::{Arc, Mutex};

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM, jni_sig, jni_str};
use winit::platform::android::activity::AndroidApp;

/// Left, top, right and bottom, in pixels.
pub(crate) type Edges = [i32; 4];

/// Runs `f` with the activity on the Java UI thread, without waiting for it.
/// Local references are freed when it returns.
fn on_ui_thread(app: &AndroidApp, f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static) {
    let held = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        // SAFETY: android-activity gives the pointer of the running VM.
        let vm = unsafe { JavaVM::from_raw(held.vm_as_ptr().cast()) };
        let done = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw = held.activity_as_ptr() as jni::sys::jobject;
            // SAFETY: a global reference that lives as long as `held` and is not ours to delete.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
            f(env, activity.as_ref())
        });
        if let Err(e) = done {
            log::warn!("a call into Android failed: {e}");
        }
    }));
}

/// Puts the app behind the others, as the home button does. The activity stays.
pub(crate) fn move_to_background(app: &AndroidApp) {
    on_ui_thread(app, |env, activity| {
        env.call_method(activity, jni_str!("moveTaskToBack"), jni_sig!("(Z)Z"), &[JValue::Bool(true)])?;
        Ok(())
    });
}

/// The space the system bars and the display cutout cover, read when asked to
/// and kept for the frames in between.
pub(crate) struct WindowInsets {
    edges: Arc<Mutex<Edges>>,
    /// Content rectangle and window size at the last reading.
    pub layout: [i32; 6],
}

impl WindowInsets {
    pub fn new() -> Self {
        Self { edges: Arc::default(), layout: [0; 6] }
    }

    pub fn edges(&self) -> Edges {
        self.edges.lock().map_or_else(|_| Default::default(), |e| *e)
    }

    /// Reads them again, and calls `changed` if they differ from before.
    pub fn refresh(&self, app: &AndroidApp, changed: impl FnOnce() + Send + 'static) {
        let edges = self.edges.clone();
        let sdk = app.config().sdk_version();
        on_ui_thread(app, move |env, activity| {
            if let Some(new) = read(env, activity, sdk)?
                && let Ok(mut old) = edges.lock()
                && *old != new
            {
                *old = new;
                changed();
            }
            Ok(())
        });
    }
}

/// `None` while the window is not attached yet.
fn read(env: &mut Env, activity: &JObject, sdk: i32) -> jni::errors::Result<Option<Edges>> {
    let window = env
        .call_method(activity, jni_str!("getWindow"), jni_sig!("()Landroid/view/Window;"), &[])?
        .l()?;
    let decor =
        env.call_method(&window, jni_str!("getDecorView"), jni_sig!("()Landroid/view/View;"), &[])?.l()?;
    let insets = env
        .call_method(&decor, jni_str!("getRootWindowInsets"), jni_sig!("()Landroid/view/WindowInsets;"), &[])?
        .l()?;
    if insets.is_null() {
        return Ok(None);
    }
    let mut edges = Edges::default();
    if sdk >= 30 {
        let types = jni_str!("android/view/WindowInsets$Type");
        let bars = env.call_static_method(types, jni_str!("systemBars"), jni_sig!("()I"), &[])?.i()?;
        let cutout = env.call_static_method(types, jni_str!("displayCutout"), jni_sig!("()I"), &[])?.i()?;
        let both = env
            .call_method(
                &insets,
                jni_str!("getInsets"),
                jni_sig!("(I)Landroid/graphics/Insets;"),
                &[JValue::Int(bars | cutout)],
            )?
            .l()?;
        let names = [jni_str!("left"), jni_str!("top"), jni_str!("right"), jni_str!("bottom")];
        for (edge, name) in edges.iter_mut().zip(names) {
            *edge = env.get_field(&both, name, jni_sig!("I"))?.i()?;
        }
        return Ok(Some(edges));
    }
    let names = [
        jni_str!("getSystemWindowInsetLeft"),
        jni_str!("getSystemWindowInsetTop"),
        jni_str!("getSystemWindowInsetRight"),
        jni_str!("getSystemWindowInsetBottom"),
    ];
    for (edge, name) in edges.iter_mut().zip(names) {
        *edge = env.call_method(&insets, name, jni_sig!("()I"), &[])?.i()?;
    }
    if sdk >= 28 {
        let cutout = env
            .call_method(&insets, jni_str!("getDisplayCutout"), jni_sig!("()Landroid/view/DisplayCutout;"), &[])?
            .l()?;
        if !cutout.is_null() {
            let names = [
                jni_str!("getSafeInsetLeft"),
                jni_str!("getSafeInsetTop"),
                jni_str!("getSafeInsetRight"),
                jni_str!("getSafeInsetBottom"),
            ];
            for (edge, name) in edges.iter_mut().zip(names) {
                *edge = (*edge).max(env.call_method(&cutout, name, jni_sig!("()I"), &[])?.i()?);
            }
        }
    }
    Ok(Some(edges))
}
