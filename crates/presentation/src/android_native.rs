//! Thin Rust↔Java bridge for the Android-only platform features.
//!
//! On desktop every function is a no-op, so the same Slint UI and controller
//! code builds and runs in the preview unchanged.

#[cfg(not(target_os = "android"))]
mod imp {
    pub fn is_android() -> bool {
        false
    }
    #[allow(dead_code)]
    pub fn configure(_vm: *mut std::ffi::c_void, _activity: *mut std::ffi::c_void) {}
    pub fn has_notification_permission() -> bool {
        false
    }
    pub fn request_notification_permission() {}
    pub fn open_notification_settings() {}
    pub fn schedule_reminders(_json: &str) {}
    pub fn start_focus_timer(
        _activity: &str,
        _phase: &str,
        _started_at_ms: i64,
        _ends_at_ms: i64,
        _pomodoro: bool,
    ) {
    }
    pub fn stop_focus_timer() {}
    pub fn set_secure_screen(_secure: bool) {}
    pub fn set_keep_screen_on(_on: bool) {}
    pub fn haptic(_strong: bool) {}
    pub fn play_tone(_success: bool) {}
    pub fn open_import_picker(_target_dir: &str) {}
    pub fn save_export_file(_source: &str, _name: &str) {}
    pub fn consume_picker_result() -> String {
        String::new()
    }
    pub fn consume_pending_actions() -> String {
        String::new()
    }
    pub fn share_file(_path: &str, _mime: &str, _title: &str) {}
    pub fn set_widget_data(_json: &str, _small: &str) {}
    pub fn show_event_notification(_id: &str, _title: &str, _body: &str) {}
}

#[cfg(target_os = "android")]
mod imp {
    #![allow(unsafe_code)]
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicPtr, Ordering};

    pub fn is_android() -> bool {
        true
    }

    use jni::JavaVM;
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::sys::jobject;

    static VM: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static ACTIVITY: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    pub fn configure(vm: *mut c_void, activity: *mut c_void) {
        VM.store(vm, Ordering::Release);
        ACTIVITY.store(activity, Ordering::Release);
    }

    fn with_bridge<T>(
        default: T,
        call: impl FnOnce(&mut jni::JNIEnv<'_>, &JClass<'_>) -> jni::errors::Result<T>,
    ) -> T {
        let vm_ptr = VM.load(Ordering::Acquire);
        let activity_ptr = ACTIVITY.load(Ordering::Acquire);
        if vm_ptr.is_null() || activity_ptr.is_null() {
            return default;
        }
        // SAFETY: the pointer came from `AndroidApp::vm_as_ptr` and is valid
        // for the lifetime of the process's JavaVM.
        let Ok(vm) = (unsafe { JavaVM::from_raw(vm_ptr.cast()) }) else {
            return default;
        };
        let mut guard = match vm.attach_current_thread() {
            Ok(guard) => guard,
            Err(error) => {
                tracing::warn!(%error, "cannot attach thread to JavaVM");
                return default;
            }
        };
        let env: &mut jni::JNIEnv<'_> = &mut guard;
        let result = (|| -> jni::errors::Result<T> {
            // SAFETY: the activity pointer is the global JNI reference owned
            // by android-activity and we only borrow it for this call.
            let activity = unsafe { JObject::from_raw(activity_ptr as jobject) };
            let loader = env
                .call_method(
                    &activity,
                    "getClassLoader",
                    "()Ljava/lang/ClassLoader;",
                    &[],
                )?
                .l()?;
            let name = env.new_string("com.habits.mobile.HabitsBridge")?;
            let class_object = env
                .call_method(
                    &loader,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[JValue::Object(&name)],
                )?
                .l()?;
            // SAFETY: loadClass returned a java.lang.Class instance (jclass).
            let class = unsafe { JClass::from_raw(class_object.as_raw()) };
            call(env, &class)
        })();
        match result {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "android native bridge call failed");
                default
            }
        }
    }

    fn call_void(method: &str, signature: &str, args: &[JValue<'_, '_>]) {
        with_bridge((), |env, class| {
            env.call_static_method(class, method, signature, args)?;
            Ok(())
        });
    }

    fn call_bool(method: &str, signature: &str) -> bool {
        with_bridge(false, |env, class| {
            env.call_static_method(class, method, signature, &[])?.z()
        })
    }

    fn call_string(method: &str, signature: &str) -> String {
        with_bridge(String::new(), |env, class| {
            let value = env.call_static_method(class, method, signature, &[])?.l()?;
            let string = JString::from(value);
            let text: String = env.get_string(&string)?.into();
            Ok(text)
        })
    }

    pub fn has_notification_permission() -> bool {
        call_bool("hasNotificationPermission", "()Z")
    }

    pub fn request_notification_permission() {
        call_void("requestNotificationPermission", "()V", &[]);
    }

    pub fn open_notification_settings() {
        call_void("openNotificationSettings", "()V", &[]);
    }

    pub fn schedule_reminders(json: &str) {
        with_bridge((), |env, class| {
            let arg = env.new_string(json)?;
            env.call_static_method(
                class,
                "scheduleReminders",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&arg)],
            )?;
            Ok(())
        });
    }

    pub fn start_focus_timer(
        activity: &str,
        phase: &str,
        started_at_ms: i64,
        ends_at_ms: i64,
        pomodoro: bool,
    ) {
        with_bridge((), |env, class| {
            let activity_arg = env.new_string(activity)?;
            let phase_arg = env.new_string(phase)?;
            env.call_static_method(
                class,
                "startFocusTimer",
                "(Ljava/lang/String;Ljava/lang/String;JJZ)V",
                &[
                    JValue::Object(&activity_arg),
                    JValue::Object(&phase_arg),
                    JValue::Long(started_at_ms),
                    JValue::Long(ends_at_ms),
                    JValue::Bool(u8::from(pomodoro)),
                ],
            )?;
            Ok(())
        });
    }

    pub fn stop_focus_timer() {
        call_void("stopFocusTimer", "()V", &[]);
    }

    pub fn set_secure_screen(secure: bool) {
        call_void("setSecureScreen", "(Z)V", &[JValue::Bool(u8::from(secure))]);
    }

    pub fn set_keep_screen_on(on: bool) {
        call_void("setKeepScreenOn", "(Z)V", &[JValue::Bool(u8::from(on))]);
    }

    pub fn haptic(strong: bool) {
        call_void("haptic", "(Z)V", &[JValue::Bool(u8::from(strong))]);
    }

    pub fn play_tone(success: bool) {
        call_void("playTone", "(Z)V", &[JValue::Bool(u8::from(success))]);
    }

    pub fn open_import_picker(target_dir: &str) {
        with_bridge((), |env, class| {
            let arg = env.new_string(target_dir)?;
            env.call_static_method(
                class,
                "openImportPicker",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&arg)],
            )?;
            Ok(())
        });
    }

    pub fn save_export_file(source: &str, name: &str) {
        with_bridge((), |env, class| {
            let source_arg = env.new_string(source)?;
            let name_arg = env.new_string(name)?;
            env.call_static_method(
                class,
                "saveExportFile",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&source_arg), JValue::Object(&name_arg)],
            )?;
            Ok(())
        });
    }

    pub fn consume_picker_result() -> String {
        call_string("consumePickerResult", "()Ljava/lang/String;")
    }

    pub fn consume_pending_actions() -> String {
        call_string("consumePendingActions", "()Ljava/lang/String;")
    }

    pub fn share_file(path: &str, mime: &str, title: &str) {
        with_bridge((), |env, class| {
            let path_arg = env.new_string(path)?;
            let mime_arg = env.new_string(mime)?;
            let title_arg = env.new_string(title)?;
            env.call_static_method(
                class,
                "shareFile",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(&path_arg),
                    JValue::Object(&mime_arg),
                    JValue::Object(&title_arg),
                ],
            )?;
            Ok(())
        });
    }

    pub fn set_widget_data(json: &str, small: &str) {
        with_bridge((), |env, class| {
            let json_arg = env.new_string(json)?;
            let small_arg = env.new_string(small)?;
            env.call_static_method(
                class,
                "setWidgetData",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&json_arg), JValue::Object(&small_arg)],
            )?;
            Ok(())
        });
    }

    pub fn show_event_notification(id: &str, title: &str, body: &str) {
        with_bridge((), |env, class| {
            let id_arg = env.new_string(id)?;
            let title_arg = env.new_string(title)?;
            let body_arg = env.new_string(body)?;
            env.call_static_method(
                class,
                "showEventNotification",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(&id_arg),
                    JValue::Object(&title_arg),
                    JValue::Object(&body_arg),
                ],
            )?;
            Ok(())
        });
    }
}

#[cfg_attr(not(target_os = "android"), allow(unused_imports))]
pub use imp::{
    configure, consume_pending_actions, consume_picker_result, haptic, has_notification_permission,
    is_android, open_import_picker, open_notification_settings, play_tone,
    request_notification_permission, save_export_file, schedule_reminders, set_keep_screen_on,
    set_secure_screen, set_widget_data, share_file, show_event_notification, start_focus_timer,
    stop_focus_timer,
};
