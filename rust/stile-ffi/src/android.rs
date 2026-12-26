//! Android JNI bridge.
//!
//! On Android the TUN device comes from `VpnService` and the upstream sockets
//! must be excluded from the VPN with `VpnService.protect(fd)`. Instead of a
//! Dart callback (which would be asynchronous and therefore too late), the
//! Kotlin service declares a `nativeStart`/`nativeStop` method and this module
//! implements it. Rust keeps the `JavaVM` and a global reference to the service
//! so the protect hook can call back into Kotlin synchronously from any thread.

#![cfg(target_os = "android")]

use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::sys::{jint, jstring};
use jni::{JNIEnv, JavaVM};
use std::ffi::{CStr, CString};
use std::sync::{OnceLock, RwLock};

static VM: OnceLock<JavaVM> = OnceLock::new();
/// The active service instance. Must be replaceable: Android may destroy and
/// recreate the VpnService between sessions, and `protect` must target the
/// current instance.
static SERVICE: RwLock<Option<GlobalRef>> = RwLock::new(None);

fn install(vm: JavaVM, service: GlobalRef) {
    let _ = VM.set(vm);
    {
        let mut slot = SERVICE.write().unwrap_or_else(|p| p.into_inner());
        // Dropping the old GlobalRef releases its JNI global reference.
        *slot = Some(service);
    }
    crate::stile_set_protect_callback(Some(protect_fd));
}

/// `VpnService.protect(fd)` invoked from the Rust networking threads.
extern "C" fn protect_fd(fd: i32) -> i32 {
    let Some(vm) = VM.get() else {
        return 0;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return 0;
    };
    let service = match SERVICE.read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let Some(service) = service.as_ref() else {
        return 0;
    };
    match env.call_method(service, "protect", "(I)Z", &[JValue::Int(fd)]) {
        Ok(value) => match value.z() {
            Ok(true) => 1,
            _ => 0,
        },
        Err(_) => 0,
    }
}

/// `external fun nativeStart(configJson: String, tunFd: Int): String`
#[no_mangle]
pub extern "system" fn Java_me_whynbnb_stile_StileVpnService_nativeStart(
    mut env: JNIEnv,
    this: JObject,
    config: JString,
    tun_fd: jint,
) -> jstring {
    if let (Ok(vm), Ok(service)) = (env.get_java_vm(), env.new_global_ref(&this)) {
        install(vm, service);
    }

    let json: String = env
        .get_string(&config)
        .map(|s| s.into())
        .unwrap_or_default();
    let Ok(c_json) = CString::new(json) else {
        return std::ptr::null_mut();
    };

    let result_ptr = crate::stile_start(c_json.as_ptr(), tun_fd);
    let result = unsafe { CStr::from_ptr(result_ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { crate::stile_free_string(result_ptr) };

    env.new_string(result)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// `external fun nativeStop()`
#[no_mangle]
pub extern "system" fn Java_me_whynbnb_stile_StileVpnService_nativeStop(_env: JNIEnv, _this: JObject) {
    crate::stile_stop();
}

/// `external fun nativeStatus(): String`
#[no_mangle]
pub extern "system" fn Java_me_whynbnb_stile_StileVpnService_nativeStatus(
    env: JNIEnv,
    _this: JObject,
) -> jstring {
    let ptr = crate::stile_status();
    let result = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { crate::stile_free_string(ptr) };
    env.new_string(result)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// `external fun nativeDrainLogs(): String`
///
/// Returns the buffered engine logs as a JSON array. This is how the Flutter UI
/// surfaces engine errors on Android (logcat is not always accessible).
#[no_mangle]
pub extern "system" fn Java_me_whynbnb_stile_StileVpnService_nativeDrainLogs(
    env: JNIEnv,
    _this: JObject,
) -> jstring {
    let ptr = crate::stile_drain_logs();
    if ptr.is_null() {
        return std::ptr::null_mut();
    }
    let result = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { crate::stile_free_string(ptr) };
    env.new_string(result)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
