//! Android: the few things the desktop does through system programs (a browser, the clipboard),
//! done with JNI calls through the activity.

use jni::objects::{JClass, JObject, JString, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};

/// Runs `f` on the current thread with the activity. `None` when the app has not started yet or
/// the call fails.
fn with_activity<T>(f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let app = crate::app::android_app()?;
    // SAFETY: android-activity owns the VM and the activity for the whole life of the process.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity_ptr = app.activity_as_ptr().cast();
    vm.attach_current_thread(|env| {
        let activity = unsafe { JObject::from_raw(env, activity_ptr) };
        f(env, &activity)
    })
    .ok()
}

/// Opens `url` in the browser the device has set. Returns whether Android took it.
pub fn open_url(url: &str) -> bool {
    with_activity(|env, activity| {
        let text = env.new_string(url)?;
        let uri_class = env.find_class(jni_str!("android/net/Uri"))?;
        let uri = env
            .call_static_method(
                &uri_class,
                jni_str!("parse"),
                jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                &[JValue::Object(&text)],
            )?
            .l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent_class = env.find_class(jni_str!("android/content/Intent"))?;
        let intent = env.new_object(
            &intent_class,
            jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
            &[JValue::Object(&action), JValue::Object(&uri)],
        )?;
        env.call_method(
            activity,
            jni_str!("startActivity"),
            jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(&intent)],
        )?
        .v()
    })
    .is_some()
}

fn clipboard_manager<'l>(env: &mut Env<'l>, activity: &JObject) -> jni::errors::Result<JObject<'l>> {
    let service = env.new_string("clipboard")?;
    env.call_method(
        activity,
        jni_str!("getSystemService"),
        jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
        &[JValue::Object(&service)],
    )?
    .l()
}

/// Puts `text` on the clipboard.
pub fn clipboard_set(text: &str) -> bool {
    with_activity(|env, activity| {
        let manager = clipboard_manager(env, activity)?;
        let label = env.new_string("Rustify")?;
        let value = env.new_string(text)?;
        let clip_class = env.find_class(jni_str!("android/content/ClipData"))?;
        let clip = env
            .call_static_method(
                &clip_class,
                jni_str!("newPlainText"),
                jni_sig!("(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"),
                &[JValue::Object(&label), JValue::Object(&value)],
            )?
            .l()?;
        env.call_method(
            &manager,
            jni_str!("setPrimaryClip"),
            jni_sig!("(Landroid/content/ClipData;)V"),
            &[JValue::Object(&clip)],
        )?
        .v()
    })
    .is_some()
}

/// The text on the clipboard, if it has any.
pub fn clipboard_get() -> Option<String> {
    with_activity(|env, activity| {
        let manager = clipboard_manager(env, activity)?;
        let clip = env
            .call_method(
                &manager,
                jni_str!("getPrimaryClip"),
                jni_sig!("()Landroid/content/ClipData;"),
                &[],
            )?
            .l()?;
        if clip.as_raw().is_null() {
            return Ok(None);
        }
        if env.call_method(&clip, jni_str!("getItemCount"), jni_sig!("()I"), &[])?.i()? < 1 {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                jni_str!("getItemAt"),
                jni_sig!("(I)Landroid/content/ClipData$Item;"),
                &[JValue::Int(0)],
            )?
            .l()?;
        let text = env
            .call_method(
                &item,
                jni_str!("coerceToText"),
                jni_sig!("(Landroid/content/Context;)Ljava/lang/CharSequence;"),
                &[JValue::Object(activity)],
            )?
            .l()?;
        if text.as_raw().is_null() {
            return Ok(None);
        }
        let string = env
            .call_method(&text, jni_str!("toString"), jni_sig!("()Ljava/lang/String;"), &[])?
            .l()?;
        let string = env.cast_local::<JString>(string)?;
        Ok(Some(string.try_to_string(env)?))
    })
    .flatten()
}

/// Commands from the media session (the lock screen and the notification buttons), waiting for the
/// player: 0 play or pause, 1 play, 2 pause, 3 next, 4 previous.
static MEDIA_COMMANDS: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

/// Called by `PlaybackService` through JNI, from a Java thread.
pub fn push_media_command(action: i32) {
    if let Ok(mut queue) = MEDIA_COMMANDS.lock() {
        queue.push(action);
    }
}

/// The commands that came in since the last call, in order.
pub fn take_media_commands() -> Vec<i32> {
    MEDIA_COMMANDS.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
}

/// Shows the playback notification and media session while something is loaded, and removes them
/// when nothing is. `PlaybackService` is loaded through the activity's class loader, because a
/// thread attached from native code does not see the app's classes.
pub fn media_update(active: bool, playing: bool, title: &str, artist: &str, duration_ms: u64, position_ms: u64) -> bool {
    with_activity(|env, activity| {
        let class = app_class(env, activity, "dev.rustify.app.PlaybackService")?;
        let title = env.new_string(title)?;
        let artist = env.new_string(artist)?;
        env.call_static_method(
            &class,
            jni_str!("update"),
            jni_sig!("(Landroid/content/Context;ZZLjava/lang/String;Ljava/lang/String;JJ)V"),
            &[
                JValue::Object(activity),
                JValue::Bool(active),
                JValue::Bool(playing),
                JValue::Object(&title),
                JValue::Object(&artist),
                JValue::Long(duration_ms as i64),
                JValue::Long(position_ms as i64),
            ],
        )?
        .v()
    })
    .is_some()
}

/// A class of the app, through the activity's class loader.
fn app_class<'l>(env: &mut Env<'l>, activity: &JObject, name: &str) -> jni::errors::Result<JClass<'l>> {
    let loader = env
        .call_method(activity, jni_str!("getClassLoader"), jni_sig!("()Ljava/lang/ClassLoader;"), &[])?
        .l()?;
    let name = env.new_string(name)?;
    let class_object = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?
        .l()?;
    env.cast_local::<JClass>(class_object)
}

/// Whether the app may read the shared music files now.
pub fn audio_access_granted() -> bool {
    with_activity(|env, activity| {
        let class = app_class(env, activity, "dev.rustify.app.Storage")?;
        env.call_static_method(
            &class,
            jni_str!("granted"),
            jni_sig!("(Landroid/content/Context;)Z"),
            &[JValue::Object(activity)],
        )?
        .z()
    })
    .unwrap_or(false)
}

/// Asks for read access to the shared music files.
pub fn request_audio_access() {
    with_activity(|env, activity| {
        let class = app_class(env, activity, "dev.rustify.app.Storage")?;
        env.call_static_method(
            &class,
            jni_str!("request"),
            jni_sig!("(Landroid/content/Context;)V"),
            &[JValue::Object(activity)],
        )?
        .v()
    });
}
