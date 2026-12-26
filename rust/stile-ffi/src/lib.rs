//! C ABI consumed by the Flutter front-end through `dart:ffi`.
//!
//! The surface is intentionally tiny: start / stop / status plus two callbacks
//! (Android's `VpnService.protect` and a log sink). Everything is JSON over the
//! ABI so the Dart side never has to mirror the engine's data model.

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use stile_core::netio::ProtectFn;
use stile_core::stats::Stats;
use stile_core::{run, EngineOptions};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// `VpnService.protect(fd)` bridge. Return non-zero when protection succeeded.
type ProtectCallback = extern "C" fn(i32) -> i32;
/// `(level, message)` log sink. Level: 1=error 2=warn 3=info 4=debug 5=trace.
type LogCallback = extern "C" fn(i32, *const c_char);

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static PROTECT: OnceLock<ProtectCallback> = OnceLock::new();
static LOG: OnceLock<LogCallback> = OnceLock::new();
static LOG_BRIDGE: OnceLock<()> = OnceLock::new();

struct Running {
    cancel: CancellationToken,
    stats: Arc<Stats>,
    tun_name: Option<String>,
    handle: JoinHandle<()>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Engine version string. The returned pointer is static and must not be freed.
#[no_mangle]
pub extern "C" fn stile_version() -> *const c_char {
    static VERSION: OnceLock<CString> = OnceLock::new();
    VERSION
        .get_or_init(|| CString::new(stile_core::version()).unwrap())
        .as_ptr()
}

/// Install the Android `protect` bridge. Safe to call once, before `stile_start`.
#[no_mangle]
pub extern "C" fn stile_set_protect_callback(cb: Option<ProtectCallback>) {
    if let Some(cb) = cb {
        let _ = PROTECT.set(cb);
    }
}

/// Install the log sink. Safe to call once, before `stile_start`.
#[no_mangle]
pub extern "C" fn stile_set_log_callback(cb: Option<LogCallback>) {
    if let Some(cb) = cb {
        let _ = LOG.set(cb);
        install_log_bridge();
    }
}

/// Start the engine.
///
/// `config_json` is UTF-8 JSON matching `stile_core::Config`. Pass `tun_fd >= 0`
/// to use a descriptor owned by the host (Android/macOS); pass `-1` to let the
/// engine create the TUN device itself.
///
/// Returns a newly allocated JSON string (`{"ok":true,"tun_name":...}` or
/// `{"ok":false,"error":...}`). Free it with [`stile_free_string`].
#[no_mangle]
pub extern "C" fn stile_start(config_json: *const c_char, tun_fd: i32) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(|| start_inner(config_json, tun_fd))) {
        Ok(ptr) => ptr,
        Err(_) => json_err("panic while starting the engine"),
    }
}

/// Stop the engine and release the TUN device / routes.
#[no_mangle]
pub extern "C" fn stile_stop() {
    let mut slot = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(mut running) = slot.take() {
        running.cancel.cancel();
        let Some(rt) = RUNTIME.get() else {
            running.handle.abort();
            return;
        };
        // Wait for the engine future to run its teardown (RouteGuard drop and
        // TUN close) before reporting that stopping is complete.
        let completed = rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), &mut running.handle)
                .await
                .is_ok()
        });
        if !completed {
            running.handle.abort();
            let _ = rt.block_on(async {
                tokio::time::timeout(Duration::from_secs(1), &mut running.handle).await
            });
        }
    }
}

/// Engine status as JSON: `{"running":bool,"tun_name":..,"stats":{..}}`.
#[no_mangle]
pub extern "C" fn stile_status() -> *mut c_char {
    let mut slot = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
    if slot
        .as_ref()
        .map(|running| running.handle.is_finished())
        .unwrap_or(false)
    {
        // The engine task exited on its own (for example after a fatal
        // ipstack error). Drop the stale slot so the UI sees it is stopped.
        let _ = slot.take();
    }
    let value = match &*slot {
        Some(running) => serde_json::json!({
            "running": true,
            "tun_name": running.tun_name,
            "stats": running.stats.snapshot(),
        }),
        None => serde_json::json!({ "running": false }),
    };
    to_c_string(value.to_string())
}

/// Free a string previously returned by this library.
///
/// # Safety
/// `ptr` must come from `stile_start`/`stile_status` and must not be freed twice.
#[no_mangle]
pub unsafe extern "C" fn stile_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

/// Drain buffered log lines as an allocated JSON array of
/// `{"level":u8,"message":str}`. Free the result with [`stile_free_string`].
#[no_mangle]
pub extern "C" fn stile_drain_logs() -> *mut c_char {
    let logs: Vec<serde_json::Value> = stile_core::logging::drain()
        .into_iter()
        .map(|(level, message)| serde_json::json!({ "level": level, "message": message }))
        .collect();
    to_c_string(serde_json::Value::Array(logs).to_string())
}

fn start_inner(config_json: *const c_char, tun_fd: i32) -> *mut c_char {
    if config_json.is_null() {
        return json_err("configuration pointer is null");
    }
    let json = match unsafe { CStr::from_ptr(config_json) }.to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return json_err("configuration is not valid UTF-8"),
    };
    let cfg = match stile_core::Config::from_json(&json) {
        Ok(c) => c,
        Err(e) => return json_err(&format!("{e:#}")),
    };

    install_log_bridge();
    let rt = RUNTIME.get_or_init(|| Runtime::new().expect("cannot create tokio runtime"));

    let mut slot = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_some() {
        return json_err("engine is already running");
    }

    let cancel = CancellationToken::new();
    let stats = Stats::new();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();

    let mut opts = EngineOptions::new(stats.clone());
    opts.ready = Some(ready_tx);
    opts.protect = protect_fn();
    opts.tun_fd = if tun_fd >= 0 { Some(tun_fd) } else { None };

    let cancel_task = cancel.clone();
    let handle = rt.spawn(async move {
        if let Err(e) = run(cfg, cancel_task, opts).await {
            tracing::error!("engine stopped: {e:#}");
        }
    });

    let ready =
        rt.block_on(async { tokio::time::timeout(Duration::from_secs(20), ready_rx).await });

    match ready {
        Ok(Ok(name)) => {
            *slot = Some(Running {
                cancel,
                stats,
                tun_name: Some(name.clone()),
                handle,
            });
            json_ok(&name)
        }
        Ok(Err(_)) => {
            cancel.cancel();
            handle.abort();
            json_err("engine exited before the tunnel came up (check privileges and proxy address)")
        }
        Err(_) => {
            cancel.cancel();
            handle.abort();
            json_err("timed out waiting for the TUN device")
        }
    }
}

fn protect_fn() -> Option<ProtectFn> {
    PROTECT.get().map(|cb| {
        let cb = *cb;
        Arc::new(move |fd: i32| cb(fd) != 0) as ProtectFn
    })
}

fn install_log_bridge() {
    LOG_BRIDGE.get_or_init(|| {
        stile_core::logging::set_callback(Arc::new(|level: u8, msg: &str| {
            if let Some(cb) = LOG.get() {
                if let Ok(cstr) = CString::new(msg) {
                    cb(level as i32, cstr.as_ptr());
                }
            }
        }));
    });
}

fn to_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"interior nul\"}").unwrap())
        .into_raw()
}

fn json_ok(tun_name: &str) -> *mut c_char {
    to_c_string(serde_json::json!({ "ok": true, "tun_name": tun_name }).to_string())
}

fn json_err(msg: &str) -> *mut c_char {
    to_c_string(serde_json::json!({ "ok": false, "error": msg }).to_string())
}

#[cfg(target_os = "android")]
mod android;
