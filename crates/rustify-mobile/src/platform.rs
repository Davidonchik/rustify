//! What Android only offers through Java: the right to read audio files, the settings page of
//! the app and where shared storage is. It lives with the app, not with `rust-glass`, because
//! which permission is asked for is the app's business.

use std::path::PathBuf;

use jni::objects::{JClass, JObject, JObjectArray, JString, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM, jni_sig, jni_str};
use rust_glass::AndroidApp;

use crate::device::Access;

/// Runs `f` with the activity, on the thread that calls. A Java exception gives `None`.
fn with_activity<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    // SAFETY: android-activity gives the pointer of the running VM.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<T> {
        let raw = app.activity_as_ptr() as jni::sys::jobject;
        // SAFETY: a global reference that lives as long as `app` and is not ours to delete.
        let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
        f(env, activity.as_ref())
    })
    .inspect_err(|e| eprintln!("rustify: a call into Android failed: {e}"))
    .ok()
}

/// The shared storage of the user, `/storage/emulated/0` for the first one.
pub(crate) fn shared_storage(app: &AndroidApp) -> Option<PathBuf> {
    with_activity(app, |env, _| {
        let file = env
            .call_static_method(
                jni_str!("android/os/Environment"),
                jni_str!("getExternalStorageDirectory"),
                jni_sig!("()Ljava/io/File;"),
                &[],
            )?
            .l()?;
        let path = env
            .call_method(
                &file,
                jni_str!("getAbsolutePath"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        let path = env.cast_local::<JString>(path)?;
        Ok(PathBuf::from(path.try_to_string(env)?))
    })
}

/// The class of the service, looked up where the class loader of the app is in reach: on the
/// `android_main` thread.
pub(crate) fn service_class(app: &AndroidApp) -> Option<Global<JClass<'static>>> {
    with_activity(app, |env, _| {
        let class = env.load_class(jni_str!(
            "io.github.bourdon94m.rustify.mobile.PlayerService"
        ))?;
        env.new_global_ref(class)
    })
}

/// Whether the activity of `app` is being destroyed or already was.
pub(crate) fn is_destroyed(app: &AndroidApp) -> bool {
    with_activity(app, |env, activity| {
        env.call_method(activity, jni_str!("isDestroyed"), jni_sig!("()Z"), &[])?
            .z()
    })
    .unwrap_or(false)
}

pub(crate) struct Phone(pub AndroidApp);

impl Phone {
    fn permission(&self) -> &'static str {
        // Android 13 split the right to read storage by kind of file.
        if self.0.config().sdk_version() >= 33 {
            "android.permission.READ_MEDIA_AUDIO"
        } else {
            "android.permission.READ_EXTERNAL_STORAGE"
        }
    }

    /// Runs `f` on the Java UI thread, without waiting for it.
    fn on_ui_thread(
        &self,
        f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send + 'static,
    ) {
        let app = self.0.clone();
        self.0.run_on_java_main_thread(Box::new(move || {
            with_activity(&app, f);
        }));
    }
}

impl Access for Phone {
    fn granted(&self) -> bool {
        let permission = self.permission();
        with_activity(&self.0, |env, activity| {
            let name = env.new_string(permission)?;
            let answer = env.call_method(
                activity,
                jni_str!("checkSelfPermission"),
                jni_sig!("(Ljava/lang/String;)I"),
                &[JValue::Object(&name)],
            )?;
            // PackageManager.PERMISSION_GRANTED
            Ok(answer.i()? == 0)
        })
        .unwrap_or(false)
    }

    fn request(&self) {
        let permission = self.permission();
        self.on_ui_thread(move |env, activity| {
            let name = env.new_string(permission)?;
            let names = JObjectArray::<JString>::new(env, 1, &name)?;
            env.call_method(
                activity,
                jni_str!("requestPermissions"),
                jni_sig!("([Ljava/lang/String;I)V"),
                &[JValue::Object(&names), JValue::Int(1)],
            )?;
            Ok(())
        });
    }

    fn open_settings(&self) {
        self.on_ui_thread(|env, activity| {
            let package = env
                .call_method(
                    activity,
                    jni_str!("getPackageName"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let package = env.cast_local::<JString>(package)?.try_to_string(env)?;
            let address = env.new_string(format!("package:{package}"))?;
            let uri = env
                .call_static_method(
                    jni_str!("android/net/Uri"),
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[JValue::Object(&address)],
                )?
                .l()?;
            let action = env.new_string("android.settings.APPLICATION_DETAILS_SETTINGS")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?;
            env.call_method(
                activity,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        });
    }

    fn open_url(&self, url: &str) {
        let url = url.to_owned();
        self.on_ui_thread(move |env, activity| {
            let address = env.new_string(&url)?;
            let uri = env
                .call_static_method(
                    jni_str!("android/net/Uri"),
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[JValue::Object(&address)],
                )?
                .l()?;
            let action = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?;
            env.call_method(
                activity,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        });
    }
}
