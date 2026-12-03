#![allow(unsafe_code)]

use crate::shared::android::with_application_class;
use jni::{EnvUnowned, JValue, jni_sig, jni_str};
use std::sync::{Arc, Mutex};

const CLASS: &str = "io.github.shiroksh.streamtube.AppUpdater";
type Listener = dyn Fn(i32, i32) + Send + Sync + 'static;
static LISTENER: Mutex<Option<Arc<Listener>>> = Mutex::new(None);

/// Receives `(status, percent)` from the installer; see [`super::status`].
pub fn listen(callback: impl Fn(i32, i32) + Send + Sync + 'static) {
    if let Ok(mut listener) = LISTENER.lock() {
        *listener = Some(Arc::new(callback));
    }
}

/// Downloads the APK and opens the system install prompt.
pub fn install(url: &str) -> Result<(), String> {
    with_application_class(CLASS, |env, activity, class| {
        let url = env.new_string(url)?;
        env.call_static_method(
            class,
            jni_str!("install"),
            jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)V"),
            &[JValue::Object(activity), JValue::Object(&url)],
        )?;
        Ok(())
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_shiroksh_streamtube_AppUpdater_deliver<'local>(
    mut env: EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    status: i32,
    percent: i32,
) {
    use jni::errors::ThrowRuntimeExAndDefault;

    env.with_env(|_| -> jni::errors::Result<()> {
        let listener = LISTENER.lock().ok().and_then(|listener| listener.clone());
        if let Some(listener) = listener {
            listener(status, percent);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}
