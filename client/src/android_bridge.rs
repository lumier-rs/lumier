use android_activity::AndroidApp;
use eframe::egui;
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM, NativeMethod};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const DEX_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/classes.dex"));

static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();
static HELPER_CLASS: OnceLock<GlobalRef> = OnceLock::new();
static INIT_LOCK: Mutex<()> = Mutex::new(());
static EGUI_CTX: OnceLock<egui::Context> = OnceLock::new();
static PICKED_FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

extern "system" fn native_on_file_picked(
    mut env: JNIEnv,
    _class: JClass,
    _file_name: JString,
    local_path: JString,
) {
    if let Ok(path_str) = env.get_string(&local_path) {
        let path: String = path_str.into();
        if !path.is_empty() {
            PICKED_FILES.lock().unwrap().push(PathBuf::from(path));
            if let Some(ctx) = EGUI_CTX.get() {
                ctx.request_repaint();
            }
        }
    }
}

pub fn init(app: AndroidApp) {
    let _ = ANDROID_APP.set(app);
}

fn with_helper<F, R>(f: F) -> Option<R>
where
    F: FnOnce(&mut JNIEnv<'_>, &JObject<'_>, JClass<'_>) -> jni::errors::Result<R>,
{
    let app = ANDROID_APP.get()?;
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = ManuallyDrop::new(unsafe {
        JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject)
    });

    let cls = {
        let _guard = INIT_LOCK.lock().unwrap();
        if let Some(global) = HELPER_CLASS.get() {
            let local = env.new_local_ref(global.as_obj()).ok()?;
            JClass::from(local)
        } else {
            let class_loader = env.call_method(&*activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[]).ok()?.l().ok()?;
            let buf = unsafe {
                env.new_direct_byte_buffer(DEX_BYTES.as_ptr() as *mut u8, DEX_BYTES.len())
            }.ok()?;
            let dex_loader = env.new_object("dalvik/system/InMemoryDexClassLoader", "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V", &[JValue::Object(&buf), JValue::Object(&class_loader)]).ok()?;
            let cls_name = env.new_string("com.lumier.LumierAndroidHelper").ok()?;
            let cls_obj = env.call_method(&dex_loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&cls_name)]).ok()?.l().ok()?;
            let cls = JClass::from(cls_obj);
            let method = NativeMethod {name: "onFilePicked".into(), sig: "(Ljava/lang/String;Ljava/lang/String;)V".into(), fn_ptr: native_on_file_picked as *mut c_void};
            env.register_native_methods(&cls, &[method]).ok()?;
            let global = env.new_global_ref(&cls).ok()?;
            let _ = HELPER_CLASS.set(global);
            cls
        }
    };

    f(&mut env, &activity, cls).ok()
}

pub fn lumier_dir() -> String {
    with_helper(|env, _activity, cls| {
        let res = env.call_static_method(&cls, "getLumierDirPath", "()Ljava/lang/String;", &[])?.l()?;
        let jstr = JString::from(res);
        let s: String = env.get_string(&jstr)?.into();
        Ok(s)
    }).unwrap_or_else(|| "/storage/emulated/0/Download/Lumier".to_string())
}

pub fn ensure_storage_permissions() {
    let _ = with_helper(|env, activity, cls| {
        env.call_static_method(&cls, "ensurePermissions", "(Landroid/app/Activity;)V", &[JValue::Object(activity)])?;
        Ok(())
    });
}

pub fn ensure_folders() {
    let _ = with_helper(|env, activity, cls| {
        let ctx_obj = env.call_method(activity, "getApplicationContext", "()Landroid/content/Context;", &[])?.l()?;
        env.call_static_method(&cls, "ensureFolders", "(Landroid/content/Context;)V", &[JValue::Object(&ctx_obj)])?;
        Ok(())
    });
}

pub fn save_to_downloads(file_name: &str, data: &[u8]) -> Option<String> {
    with_helper(|env, activity, cls| {
        let ctx_obj = env.call_method(activity, "getApplicationContext", "()Landroid/content/Context;", &[])?.l()?;
        let j_name = env.new_string(file_name)?;
        let j_bytes = env.byte_array_from_slice(data)?;
        let res = env.call_static_method(&cls, "saveToLumierDownloads", "(Landroid/content/Context;Ljava/lang/String;[B)Ljava/lang/String;",  &[JValue::Object(&ctx_obj), JValue::Object(&j_name), JValue::Object(&j_bytes)])?.l()?;
        let jstr = JString::from(res);
        let path: String = env.get_string(&jstr)?.into();
        Ok(path)
    }).filter(|p| !p.is_empty())
}

pub fn open_file_picker(ctx: egui::Context) {
    let _ = EGUI_CTX.set(ctx);
    let _ = with_helper(|env, activity, cls| {
        env.call_static_method(&cls, "openFilePicker", "(Landroid/app/Activity;)V", &[JValue::Object(activity)])?;
        Ok(())
    });
}

pub fn take_picked_files() -> Vec<PathBuf> {
    let mut guard = PICKED_FILES.lock().unwrap();
    std::mem::take(&mut *guard)
}
