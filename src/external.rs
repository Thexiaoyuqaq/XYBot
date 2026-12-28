#![allow(unsafe_op_in_unsafe_fn)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::runtime::Handle;

use crate::api::Api;
use crate::error::{Error, Result};
use crate::event::EventEnvelope;
use crate::onebot::action::Action;
use crate::onebot::response::ApiResponse;
use crate::plugin::{Plugin, PluginInfo};

pub const ABI_VERSION: u32 = 3;
pub const ENTRY_SYMBOL: &[u8] = b"xybot_plugin_entry\0";

mod api;
pub use api::{
    AccountApi, ConfigApi, DataApi, FriendApi, GroupApi, MessageApi, PluginApi, RequestApi,
};

#[repr(C)]
pub struct HostBridge {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub call: unsafe extern "C" fn(context: *mut c_void, request: *const c_char) -> *mut c_char,
    pub call_timeout: unsafe extern "C" fn(
        context: *mut c_void,
        request: *const c_char,
        timeout_ms: u64,
    ) -> *mut c_char,
    pub free: unsafe extern "C" fn(value: *mut c_char),
    pub log: unsafe extern "C" fn(context: *mut c_void, level: u32, message: *const c_char),
    pub paths: unsafe extern "C" fn(context: *mut c_void) -> *const c_char,
}

#[repr(C)]
pub struct PluginVtable {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub info: unsafe extern "C" fn(context: *mut c_void) -> *const c_char,
    pub on_load:
        Option<unsafe extern "C" fn(context: *mut c_void, bridge: *const HostBridge) -> i32>,
    pub on_enable:
        Option<unsafe extern "C" fn(context: *mut c_void, bridge: *const HostBridge) -> i32>,
    pub on_event: unsafe extern "C" fn(
        context: *mut c_void,
        bridge: *const HostBridge,
        event_json: *const c_char,
    ) -> i32,
    pub on_disable:
        Option<unsafe extern "C" fn(context: *mut c_void, bridge: *const HostBridge) -> i32>,
    pub on_unload:
        Option<unsafe extern "C" fn(context: *mut c_void, bridge: *const HostBridge) -> i32>,
    pub last_error: unsafe extern "C" fn(context: *mut c_void) -> *const c_char,
    pub destroy: Option<unsafe extern "C" fn(context: *mut c_void)>,
}

pub type PluginEntry = unsafe extern "C" fn() -> *const PluginVtable;

pub trait ExternalPlugin: Send + Sync + 'static {
    fn info(&self) -> PluginInfo;

    fn on_load(&self, _api: &PluginApi) -> anyhow::Result<()> {
        Ok(())
    }

    fn on_enable(&self, _api: &PluginApi) -> anyhow::Result<()> {
        Ok(())
    }

    fn on_event(&self, _api: &PluginApi, _event: &EventEnvelope) -> anyhow::Result<()> {
        Ok(())
    }

    fn on_disable(&self, _api: &PluginApi) -> anyhow::Result<()> {
        Ok(())
    }

    fn on_unload(&self, _api: &PluginApi) -> anyhow::Result<()> {
        Ok(())
    }
}

struct ExportState {
    plugin: Box<dyn ExternalPlugin>,
    info_json: CString,
    last_error: Mutex<CString>,
}

unsafe fn state<'a>(context: *mut c_void) -> &'a ExportState {
    &*(context as *const ExportState)
}

fn set_error(state: &ExportState, message: &str) {
    let cleaned = message.replace('\0', " ");
    if let Ok(value) = CString::new(cleaned)
        && let Ok(mut guard) = state.last_error.lock()
    {
        *guard = value;
    }
}

unsafe extern "C" fn export_info(context: *mut c_void) -> *const c_char {
    state(context).info_json.as_ptr()
}

fn run_bridge_hook<F>(context: *mut c_void, bridge: *const HostBridge, hook: F) -> i32
where
    F: FnOnce(&ExportState, &PluginApi) -> anyhow::Result<()>,
{
    let state = unsafe { state(context) };
    let api = unsafe { PluginApi::from_bridge(bridge) };
    let result = catch_unwind(AssertUnwindSafe(|| hook(state, &api)));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => {
            set_error(state, &error.to_string());
            1
        }
        Err(_) => {
            set_error(state, "插件钩子发生 panic");
            1
        }
    }
}

unsafe extern "C" fn export_on_load(context: *mut c_void, bridge: *const HostBridge) -> i32 {
    run_bridge_hook(context, bridge, |state, api| state.plugin.on_load(api))
}

unsafe extern "C" fn export_on_enable(context: *mut c_void, bridge: *const HostBridge) -> i32 {
    run_bridge_hook(context, bridge, |state, api| state.plugin.on_enable(api))
}

unsafe extern "C" fn export_on_event(
    context: *mut c_void,
    bridge: *const HostBridge,
    event_json: *const c_char,
) -> i32 {
    let state = state(context);
    let api = PluginApi::from_bridge(bridge);
    let result = catch_unwind(AssertUnwindSafe(|| -> anyhow::Result<()> {
        if event_json.is_null() {
            return Err(anyhow::anyhow!("事件数据为空"));
        }
        let text = CStr::from_ptr(event_json)
            .to_str()
            .map_err(|_| anyhow::anyhow!("事件数据不是 UTF-8"))?;
        let raw: Value = serde_json::from_str(text)?;
        let envelope = EventEnvelope::from_value(raw)?;
        state.plugin.on_event(&api, &envelope)
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => {
            set_error(state, &error.to_string());
            1
        }
        Err(_) => {
            set_error(state, "插件事件处理发生 panic");
            1
        }
    }
}

unsafe extern "C" fn export_on_disable(context: *mut c_void, bridge: *const HostBridge) -> i32 {
    run_bridge_hook(context, bridge, |state, api| state.plugin.on_disable(api))
}

unsafe extern "C" fn export_on_unload(context: *mut c_void, bridge: *const HostBridge) -> i32 {
    run_bridge_hook(context, bridge, |state, api| state.plugin.on_unload(api))
}

unsafe extern "C" fn export_last_error(context: *mut c_void) -> *const c_char {
    let state = state(context);
    match state.last_error.lock() {
        Ok(guard) => guard.as_ptr(),
        Err(_) => c"插件错误状态不可用".as_ptr(),
    }
}

unsafe extern "C" fn export_destroy(context: *mut c_void) {
    if !context.is_null() {
        drop(Box::from_raw(context as *mut ExportState));
    }
}

pub fn entry_for<P: ExternalPlugin + Default>() -> *const PluginVtable {
    entry_for_plugin(P::default())
}

pub fn entry_for_plugin<P: ExternalPlugin>(plugin: P) -> *const PluginVtable {
    let plugin: Box<dyn ExternalPlugin> = Box::new(plugin);
    let info = plugin.info();
    let info_json = serde_json::to_string(&json!({
        "name": info.name,
        "version": info.version,
        "description": info.description,
        "priority": info.priority,
    }))
    .unwrap_or_else(|_| "{}".to_owned());
    let state = Box::into_raw(Box::new(ExportState {
        plugin,
        info_json: CString::new(info_json).unwrap_or_default(),
        last_error: Mutex::new(CString::default()),
    })) as *mut c_void;
    let vtable = Box::leak(Box::new(PluginVtable {
        abi_version: ABI_VERSION,
        context: state,
        info: export_info,
        on_load: Some(export_on_load),
        on_enable: Some(export_on_enable),
        on_event: export_on_event,
        on_disable: Some(export_on_disable),
        on_unload: Some(export_on_unload),
        last_error: export_last_error,
        destroy: Some(export_destroy),
    }));
    vtable as *const PluginVtable
}

#[macro_export]
macro_rules! export_plugin {
    ($ty:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn xybot_plugin_entry() -> *const $crate::external::PluginVtable {
            $crate::external::entry_for::<$ty>()
        }
    };
    ($expr:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn xybot_plugin_entry() -> *const $crate::external::PluginVtable {
            $crate::external::entry_for_plugin($expr)
        }
    };
}

struct HostContext {
    api: Api,
    handle: Handle,
    name: String,
    paths_json: CString,
    call_timeout: Option<std::time::Duration>,
}

fn build_host_context(
    api: Api,
    handle: Handle,
    name: String,
    ctx: &crate::plugin::PluginContext,
) -> HostContext {
    let settings = ctx
        .config
        .raw()
        .cloned()
        .unwrap_or_else(|| toml::Value::Table(toml::Table::new()));
    let settings_json = serde_json::to_value(settings).unwrap_or(Value::Null);
    let config_path = ctx.config.path();
    let config_dir = config_path.parent().unwrap_or(Path::new(""));
    let paths = json!({
        "config_dir": config_dir.to_string_lossy(),
        "config_path": config_path.to_string_lossy(),
        "data_dir": ctx.data.dir().to_string_lossy(),
        "settings": settings_json,
        "plugin_count": ctx.plugin_count,
    });
    let paths_json = CString::new(paths.to_string()).unwrap_or_default();
    HostContext {
        api,
        handle,
        name,
        paths_json,
        call_timeout: (ctx.call_timeout > std::time::Duration::ZERO).then_some(ctx.call_timeout),
    }
}

unsafe fn call_host(
    context: *mut c_void,
    request: *const c_char,
    timeout: Option<std::time::Duration>,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<Value> {
        let host = unsafe { &*(context as *const HostContext) };
        if request.is_null() {
            return Err(Error::other("请求为空"));
        }
        let text = unsafe { CStr::from_ptr(request) }
            .to_str()
            .map_err(|_| Error::other("请求不是 UTF-8"))?;
        let payload: Value = serde_json::from_str(text)?;
        let action_name = payload
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::other("请求缺少 action"))?;
        let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));
        let action = Action::new(action_name, params);
        let response = match timeout {
            Some(timeout) => {
                match host.handle.block_on(async move {
                    tokio::time::timeout(timeout, host.api.call_response(action)).await
                }) {
                    Ok(result) => result,
                    Err(_) => Err(Error::ApiTimeout(format!(
                        "{}ms 调用预算耗尽",
                        timeout.as_millis()
                    ))),
                }
            }
            None => host.handle.block_on(host.api.call_response(action)),
        };
        Ok(match response {
            Ok(response) => response_to_json(response),
            Err(error) => json!({
                "status": "failed",
                "retcode": -1,
                "data": null,
                "wording": error.to_string(),
            }),
        })
    }));
    let value = match result {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => json!({
            "status": "failed",
            "retcode": -1,
            "data": null,
            "wording": error.to_string(),
        }),
        Err(_) => json!({
            "status": "failed",
            "retcode": -1,
            "data": null,
            "wording": "宿主调用发生 panic",
        }),
    };
    to_c_string(&value.to_string())
}

unsafe extern "C" fn host_call(context: *mut c_void, request: *const c_char) -> *mut c_char {
    let timeout = unsafe { (&*(context as *const HostContext)).call_timeout };
    unsafe { call_host(context, request, timeout) }
}

unsafe extern "C" fn host_call_timeout(
    context: *mut c_void,
    request: *const c_char,
    timeout_ms: u64,
) -> *mut c_char {
    let timeout = (timeout_ms > 0).then(|| std::time::Duration::from_millis(timeout_ms));
    unsafe { call_host(context, request, timeout) }
}

fn response_to_json(response: ApiResponse) -> Value {
    let mut object = serde_json::Map::new();
    object.insert("status".into(), json!(response.status.to_string()));
    object.insert("retcode".into(), json!(response.retcode));
    object.insert("data".into(), response.data);
    if let Some(wording) = response.wording {
        object.insert("wording".into(), json!(wording));
    }
    if let Some(message) = response.message {
        object.insert("message".into(), json!(message));
    }
    Value::Object(object)
}

fn to_c_string(text: &str) -> *mut c_char {
    match CString::new(text) {
        Ok(value) => value.into_raw(),
        Err(_) => CString::new("{\"status\":\"failed\",\"retcode\":-1,\"data\":null,\"wording\":\"响应包含 NUL 字符\"}")
            .map(|value| value.into_raw())
            .unwrap_or(std::ptr::null_mut()),
    }
}

unsafe extern "C" fn host_free(value: *mut c_char) {
    if !value.is_null() {
        drop(CString::from_raw(value));
    }
}

unsafe extern "C" fn host_log(context: *mut c_void, level: u32, message: *const c_char) {
    if message.is_null() {
        return;
    }
    let host = &*(context as *const HostContext);
    let text = CStr::from_ptr(message).to_string_lossy();
    match level {
        4 => tracing::error!(plugin = %host.name, "{text}"),
        2 => tracing::warn!(plugin = %host.name, "{text}"),
        3 => tracing::debug!(plugin = %host.name, "{text}"),
        _ => tracing::info!(plugin = %host.name, "{text}"),
    }
}

unsafe extern "C" fn host_paths(context: *mut c_void) -> *const c_char {
    let host = &*(context as *const HostContext);
    host.paths_json.as_ptr()
}

fn make_bridge(context: *const HostContext) -> HostBridge {
    HostBridge {
        abi_version: ABI_VERSION,
        context: context as *mut c_void,
        call: host_call,
        call_timeout: host_call_timeout,
        free: host_free,
        log: host_log,
        paths: host_paths,
    }
}

struct PersistentHost {
    _context: Box<HostContext>,
    bridge: Box<HostBridge>,
}

unsafe impl Send for PersistentHost {}
unsafe impl Sync for PersistentHost {}

pub struct LoadedPlugin {
    info: PluginInfo,
    vtable: *const PluginVtable,
    serialize: std::sync::Arc<tokio::sync::Semaphore>,
    lock_timeout: std::sync::atomic::AtomicU64,
    host: std::sync::Mutex<Option<std::sync::Arc<PersistentHost>>>,
    _lib: Option<libloading::Library>,
}

unsafe impl Send for LoadedPlugin {}
unsafe impl Sync for LoadedPlugin {}

impl Drop for LoadedPlugin {
    fn drop(&mut self) {
        unsafe {
            let vtable = &*self.vtable;
            if let Some(destroy) = vtable.destroy {
                destroy(vtable.context);
            }
        }
    }
}

impl LoadedPlugin {
    #[allow(clippy::missing_safety_doc)]
    pub unsafe fn from_vtable(
        vtable: *const PluginVtable,
        lib: Option<libloading::Library>,
    ) -> Result<Self> {
        if vtable.is_null() {
            return Err(Error::other("插件入口返回空 vtable"));
        }
        let table = &*vtable;
        if table.abi_version != ABI_VERSION {
            return Err(Error::other(format!(
                "插件 ABI 版本不匹配: 期望 {ABI_VERSION}, 实际 {}",
                table.abi_version
            )));
        }
        let info_ptr = (table.info)(table.context);
        if info_ptr.is_null() {
            return Err(Error::other("插件 info 返回空指针"));
        }
        let info_text = CStr::from_ptr(info_ptr)
            .to_str()
            .map_err(|_| Error::other("插件 info 不是 UTF-8"))?;
        let info_value: Value = serde_json::from_str(info_text)?;
        let name = info_value
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| Error::other("插件 info 缺少 name"))?
            .to_owned();
        let info = PluginInfo {
            name,
            version: info_value
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("0.1.0")
                .to_owned(),
            description: info_value
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            priority: info_value
                .get("priority")
                .and_then(Value::as_i64)
                .unwrap_or(100) as i32,
        };
        Ok(Self {
            info,
            vtable,
            serialize: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            lock_timeout: std::sync::atomic::AtomicU64::new(2_000),
            host: std::sync::Mutex::new(None),
            _lib: lib,
        })
    }

    fn persistent_host(
        &self,
        ctx: &crate::plugin::PluginContext,
    ) -> std::sync::Arc<PersistentHost> {
        let existing = {
            let guard = self
                .host
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.clone()
        };
        if let Some(host) = existing {
            return host;
        }
        let context = Box::new(build_host_context(
            ctx.bot.raw().clone(),
            Handle::current(),
            self.info.name.clone(),
            ctx,
        ));
        let bridge = Box::new(make_bridge(&*context as *const HostContext));
        let host = std::sync::Arc::new(PersistentHost {
            _context: context,
            bridge,
        });
        let mut guard = self
            .host
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(existing) = guard.as_ref() {
            return std::sync::Arc::clone(existing);
        }
        *guard = Some(std::sync::Arc::clone(&host));
        host
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(
            self.lock_timeout.load(std::sync::atomic::Ordering::Relaxed),
        )
    }

    async fn invoke_bridge_hook(
        &self,
        ctx: &crate::plugin::PluginContext,
        hook: Option<unsafe extern "C" fn(*mut c_void, *const HostBridge) -> i32>,
    ) -> anyhow::Result<()> {
        let Some(hook) = hook else { return Ok(()) };
        let vtable_addr = self.vtable as usize;
        let serialize = self.serialize_handle();
        let host = self.persistent_host(ctx);
        let timeout = self.timeout();
        let lock = tokio::time::timeout(timeout, serialize.acquire_owned()).await;
        let permit = match lock {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return Err(anyhow::anyhow!("插件锁已关闭")),
            Err(_) => {
                return Err(anyhow::anyhow!(
                    "等待插件锁超时（{}ms）",
                    timeout.as_millis()
                ));
            }
        };
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            let _permit = permit;
            unsafe {
                let vtable = &*(vtable_addr as *const PluginVtable);
                let bridge = &*host.bridge as *const HostBridge;
                let code = hook(vtable.context, bridge);
                if code == 0 {
                    return Ok(());
                }
                Err(anyhow::anyhow!("{}", plugin_error(vtable)))
            }
        })
        .await
        .map_err(|error| anyhow::anyhow!("插件钩子任务失败: {error}"))?
    }

    async fn invoke_event(
        &self,
        ctx: &crate::plugin::PluginContext,
        event: &crate::event::EventContext,
    ) -> anyhow::Result<()> {
        let raw = serde_json::to_string(event.raw())?;
        let event_json = CString::new(raw).map_err(|_| anyhow::anyhow!("事件数据包含 NUL 字符"))?;
        let vtable_addr = self.vtable as usize;
        let serialize = self.serialize_handle();
        let host = self.persistent_host(ctx);
        let timeout = self.timeout();
        let lock = tokio::time::timeout(timeout, serialize.acquire_owned()).await;
        let permit = match lock {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return Err(anyhow::anyhow!("插件锁已关闭")),
            Err(_) => {
                return Err(anyhow::anyhow!(
                    "等待插件锁超时（{}ms），跳过事件",
                    timeout.as_millis()
                ));
            }
        };
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            let _permit = permit;
            unsafe {
                let vtable = &*(vtable_addr as *const PluginVtable);
                let bridge = &*host.bridge as *const HostBridge;
                let code = (vtable.on_event)(vtable.context, bridge, event_json.as_ptr());
                if code == 0 {
                    return Ok(());
                }
                Err(anyhow::anyhow!("{}", plugin_error(vtable)))
            }
        })
        .await
        .map_err(|error| anyhow::anyhow!("插件事件任务失败: {error}"))?
    }

    fn serialize_handle(&self) -> std::sync::Arc<tokio::sync::Semaphore> {
        std::sync::Arc::clone(&self.serialize)
    }
}

unsafe fn plugin_error(vtable: &PluginVtable) -> String {
    let ptr = (vtable.last_error)(vtable.context);
    if ptr.is_null() {
        "插件返回错误".to_owned()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

#[async_trait]
impl Plugin for LoadedPlugin {
    fn info(&self) -> PluginInfo {
        self.info.clone()
    }

    async fn on_load(&self, ctx: &crate::plugin::PluginContext) -> anyhow::Result<()> {
        let hook = unsafe { (*self.vtable).on_load };
        self.invoke_bridge_hook(ctx, hook).await
    }

    async fn on_enable(&self, ctx: &crate::plugin::PluginContext) -> anyhow::Result<()> {
        let hook = unsafe { (*self.vtable).on_enable };
        self.invoke_bridge_hook(ctx, hook).await
    }

    async fn on_event(
        &self,
        ctx: &crate::plugin::PluginContext,
        event: &crate::event::EventContext,
    ) -> anyhow::Result<()> {
        self.invoke_event(ctx, event).await
    }

    async fn on_disable(&self, ctx: &crate::plugin::PluginContext) -> anyhow::Result<()> {
        let hook = unsafe { (*self.vtable).on_disable };
        self.invoke_bridge_hook(ctx, hook).await
    }

    async fn on_unload(&self, ctx: &crate::plugin::PluginContext) -> anyhow::Result<()> {
        let hook = unsafe { (*self.vtable).on_unload };
        self.invoke_bridge_hook(ctx, hook).await
    }

    fn set_lock_timeout(&self, timeout: std::time::Duration) {
        self.lock_timeout.store(
            timeout.as_millis().min(u128::from(u64::MAX)) as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

fn is_library(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(std::env::consts::DLL_EXTENSION))
}

pub fn load_plugins(directory: &Path) -> Result<Vec<Box<dyn Plugin>>> {
    std::fs::create_dir_all(directory)?;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    let mut candidates = Vec::new();
    for entry in entries {
        if entry.is_dir() {
            let mut inner: Vec<PathBuf> = std::fs::read_dir(&entry)?
                .filter_map(|child| child.ok().map(|child| child.path()))
                .filter(|path| path.is_file() && is_library(path))
                .collect();
            inner.sort();
            candidates.extend(inner.into_iter().take(1));
        } else if is_library(&entry) {
            candidates.push(entry);
        }
    }
    let mut loaded: Vec<Box<dyn Plugin>> = Vec::new();
    let mut names = std::collections::HashSet::new();
    for path in candidates {
        match unsafe { load_library(&path) } {
            Ok(plugin) => {
                let name = plugin.info().name;
                if !names.insert(name.clone()) {
                    tracing::error!(%name, path = %path.display(), "插件名称重复，已跳过");
                    continue;
                }
                tracing::info!(%name, path = %path.display(), "已加载外部插件");
                loaded.push(plugin);
            }
            Err(error) => {
                tracing::error!(path = %path.display(), %error, "加载外部插件失败");
            }
        }
    }
    Ok(loaded)
}

unsafe fn load_library(path: &Path) -> Result<Box<dyn Plugin>> {
    let lib = libloading::Library::new(path)
        .map_err(|error| Error::other(format!("无法打开动态库 {}: {error}", path.display())))?;
    let vtable = {
        let entry: libloading::Symbol<PluginEntry> = lib
            .get(ENTRY_SYMBOL)
            .map_err(|error| Error::other(format!("缺少插件入口符号: {error}")))?;
        entry()
    };
    let plugin = LoadedPlugin::from_vtable(vtable, Some(lib))?;
    Ok(Box::new(plugin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Api;
    use crate::config::Config;
    use crate::event::{Event, EventContext, EventEnvelope};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static EVENTS_SEEN: AtomicUsize = AtomicUsize::new(0);
    static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

    #[derive(Default)]
    struct TestPlugin;

    #[derive(serde::Serialize, serde::Deserialize, Default)]
    struct TestConfig {
        greeting: String,
    }

    impl ExternalPlugin for TestPlugin {
        fn info(&self) -> PluginInfo {
            PluginInfo {
                name: "abi-test".into(),
                version: "1.2.3".into(),
                description: "abi test".into(),
                priority: 42,
            }
        }

        fn on_load(&self, api: &PluginApi) -> anyhow::Result<()> {
            api.config.save_default(&TestConfig {
                greeting: "hi".into(),
            })?;
            Ok(())
        }

        fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> anyhow::Result<()> {
            if let Event::GroupMessage(message) = &event.event
                && message.text() == "boom"
            {
                return Err(anyhow::anyhow!("boom error"));
            }
            match api.call_raw("get_status", json!({})) {
                Ok(_) => {}
                Err(error) => {
                    *LAST_ERROR.lock().unwrap() = error.to_string();
                }
            }
            assert!(api.config.path().is_some());
            assert!(api.data.dir().is_some());
            assert!(api.data.path("note.txt").is_ok());
            assert!(api.data.path("../escape").is_err());
            api.log_info("test log");
            EVENTS_SEEN.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    fn test_config() -> Config {
        let mut config = Config::parse(crate::config::DEFAULT_CONFIG).unwrap();
        config.connection.url = "ws://127.0.0.1:1/".into();
        config.connection.reconnect.enabled = false;
        config.api.timeout_ms = 50;
        config
    }

    async fn test_contexts() -> (crate::plugin::PluginContext, EventContext) {
        static CONFIG_SEQ: AtomicUsize = AtomicUsize::new(0);
        let config = test_config();
        let (api, _events) = Api::bind(config).await.unwrap();
        let bot = crate::bot::Bot::new(api);
        let config_path = std::env::temp_dir().join(format!(
            "xybot-external-test-{}-{}.toml",
            std::process::id(),
            CONFIG_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&config_path);
        let envelope = EventEnvelope::from_value(json!({
            "time": 1,
            "self_id": 1,
            "post_type": "message",
            "message_type": "group",
            "sub_type": "normal",
            "message_id": 1,
            "group_id": 2,
            "user_id": 3,
            "message": [{"type": "text", "data": {"text": "hello"}}],
            "raw_message": "hello",
            "sender": {"user_id": 3, "nickname": "n"}
        }))
        .unwrap();
        let event_ctx = EventContext::new(bot.clone(), std::sync::Arc::new(envelope));
        let plugin_ctx = crate::plugin::PluginContext {
            bot,
            state: std::sync::Arc::new(crate::plugin::StateMap::default()),
            config: crate::plugin::ConfigApi::new(None, config_path),
            data: crate::plugin::DataApi::new(PathBuf::from("data/abi-test")),
            plugin_count: 1,
            call_timeout: std::time::Duration::from_secs(2),
        };
        (plugin_ctx, event_ctx)
    }

    async fn test_event_context(text: &str) -> EventContext {
        let (_, _) = test_contexts().await;
        let config = test_config();
        let (api, _events) = Api::bind(config).await.unwrap();
        let bot = crate::bot::Bot::new(api);
        let envelope = EventEnvelope::from_value(json!({
            "time": 1,
            "self_id": 1,
            "post_type": "message",
            "message_type": "group",
            "sub_type": "normal",
            "message_id": 1,
            "group_id": 2,
            "user_id": 3,
            "message": [{"type": "text", "data": {"text": text}}],
            "raw_message": text,
            "sender": {"user_id": 3, "nickname": "n"}
        }))
        .unwrap();
        EventContext::new(bot, std::sync::Arc::new(envelope))
    }

    #[tokio::test]
    async fn vtable_roundtrip_dispatches_events_and_captures_errors() {
        let vtable = entry_for::<TestPlugin>();
        let plugin = unsafe { LoadedPlugin::from_vtable(vtable, None) }.unwrap();
        assert_eq!(plugin.info().name, "abi-test");
        assert_eq!(plugin.info().priority, 42);

        let (plugin_ctx, _) = test_contexts().await;
        plugin.on_load(&plugin_ctx).await.unwrap();
        let path = plugin_ctx.config.path().to_path_buf();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("greeting"));
        std::fs::write(&path, "greeting = \"changed\"\n").unwrap();
        plugin.on_load(&plugin_ctx).await.unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("changed"));
        let _ = std::fs::remove_file(&path);

        let event_ctx = test_event_context("hello").await;
        plugin.on_event(&plugin_ctx, &event_ctx).await.unwrap();
        assert_eq!(EVENTS_SEEN.load(Ordering::SeqCst), 1);
        assert!(!LAST_ERROR.lock().unwrap().is_empty());
        std::mem::forget(plugin);
    }

    #[tokio::test]
    async fn plugin_error_is_reported_back() {
        let vtable = entry_for::<TestPlugin>();
        let plugin = unsafe { LoadedPlugin::from_vtable(vtable, None) }.unwrap();
        let (plugin_ctx, _) = test_contexts().await;
        let event_ctx = test_event_context("boom").await;
        let error = plugin.on_event(&plugin_ctx, &event_ctx).await.unwrap_err();
        assert!(error.to_string().contains("boom error"));
        std::mem::forget(plugin);
    }

    #[test]
    fn load_plugins_creates_directory_and_ignores_non_libraries() {
        let dir = std::env::temp_dir().join(format!("xybot-plugins-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.txt"), "x").unwrap();
        let loaded = load_plugins(&dir).unwrap();
        assert!(loaded.is_empty());
        std::fs::write(dir.join("broken.dll"), "not a library").unwrap();
        let loaded = load_plugins(&dir).unwrap();
        assert!(loaded.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
