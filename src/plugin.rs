use std::any::Any;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::sync::{Semaphore, mpsc};
use tokio::time::Instant;
use tokio_util::task::TaskTracker;

use crate::bot::Bot;
use crate::config::PluginsConfig;
use crate::error::{Error, Result};
use crate::event::{EventBus, EventContext};

#[derive(Debug, Clone)]
pub struct PluginInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub priority: i32,
}

impl Default for PluginInfo {
    fn default() -> Self {
        Self {
            name: "unnamed".into(),
            version: "0.1.0".into(),
            description: String::new(),
            priority: 100,
        }
    }
}

#[derive(Clone)]
pub struct PluginContext {
    pub bot: Bot,
    pub state: Arc<StateMap>,
    pub config: ConfigApi,
    pub data: DataApi,
    pub plugin_count: usize,
    pub call_timeout: Duration,
}

#[derive(Clone)]
pub struct ConfigApi {
    settings: Option<toml::Value>,
    path: PathBuf,
}

impl ConfigApi {
    #[cfg(test)]
    pub(crate) fn new(settings: Option<toml::Value>, path: PathBuf) -> Self {
        Self { settings, path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn dir(&self) -> Option<&Path> {
        self.path.parent()
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    pub fn raw(&self) -> Option<&toml::Value> {
        self.settings.as_ref()
    }

    pub fn load<T: DeserializeOwned + Default>(&self) -> Result<T> {
        let Some(settings) = &self.settings else {
            return Ok(T::default());
        };
        let value = serde_json::to_value(settings)?;
        if value.is_null() || value.as_object().is_some_and(|object| object.is_empty()) {
            return Ok(T::default());
        }
        serde_json::from_value(value)
            .map_err(|error| Error::other(format!("插件配置解析失败: {error}")))
    }

    pub async fn save<T: Serialize>(&self, value: &T) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let text = toml::to_string_pretty(value)
            .map_err(|error| Error::Config(format!("插件配置序列化失败: {error}")))?;
        tokio::fs::write(&self.path, text).await?;
        Ok(())
    }

    pub async fn save_default<T: Serialize>(&self, value: &T) -> Result<bool> {
        if self.path.exists() {
            return Ok(false);
        }
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let text = toml::to_string_pretty(value)
            .map_err(|error| Error::Config(format!("插件配置序列化失败: {error}")))?;
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.path)
            .await
        {
            Ok(mut file) => {
                file.write_all(text.as_bytes()).await?;
                file.flush().await?;
                Ok(true)
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

#[derive(Clone)]
pub struct DataApi {
    dir: PathBuf,
}

impl DataApi {
    #[cfg(test)]
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, name: &str) -> Result<PathBuf> {
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(Error::other(
                "插件数据文件名必须是不含路径分隔符的单个文件名",
            ));
        }
        Ok(self.dir.join(name))
    }

    pub fn exists(&self, name: &str) -> bool {
        self.path(name).is_ok_and(|path| path.exists())
    }

    pub async fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let path = self.path(name)?;
        match tokio::fs::read(&path).await {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> Result<PathBuf> {
        let path = self.path(name)?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&path, bytes).await?;
        Ok(path)
    }

    pub async fn read_text(&self, name: &str) -> Result<Option<String>> {
        match self.read(name).await? {
            Some(bytes) => Ok(Some(
                String::from_utf8(bytes).map_err(|_| Error::other("插件数据文件不是有效 UTF-8"))?,
            )),
            None => Ok(None),
        }
    }

    pub async fn write_text(&self, name: &str, text: &str) -> Result<PathBuf> {
        self.write(name, text).await
    }

    pub async fn read_json<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        match self.read(name).await? {
            Some(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            None => Ok(None),
        }
    }

    pub async fn write_json<T: Serialize>(&self, name: &str, value: &T) -> Result<PathBuf> {
        let text = serde_json::to_string_pretty(value)?;
        self.write(name, text).await
    }

    pub async fn remove(&self, name: &str) -> Result<bool> {
        let path = self.path(name)?;
        match tokio::fs::remove_file(path).await {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

#[derive(Default)]
pub struct StateMap {
    inner: RwLock<HashMap<String, Arc<dyn Any + Send + Sync>>>,
}

impl StateMap {
    pub fn set<T: Any + Send + Sync>(&self, key: impl Into<String>, value: T) {
        self.inner
            .write()
            .expect("state map poisoned")
            .insert(key.into(), Arc::new(value));
    }

    pub fn get<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        let guard = self.inner.read().expect("state map poisoned");
        guard
            .get(key)
            .and_then(|value| value.clone().downcast::<T>().ok())
    }

    pub fn remove(&self, key: &str) -> bool {
        self.inner
            .write()
            .expect("state map poisoned")
            .remove(key)
            .is_some()
    }
}

#[async_trait]
pub trait Plugin: Send + Sync {
    fn info(&self) -> PluginInfo;

    async fn on_load(&self, _ctx: &PluginContext) -> anyhow::Result<()> {
        Ok(())
    }

    async fn on_enable(&self, _ctx: &PluginContext) -> anyhow::Result<()> {
        Ok(())
    }

    async fn on_event(&self, _ctx: &PluginContext, _event: &EventContext) -> anyhow::Result<()> {
        Ok(())
    }

    async fn on_disable(&self, _ctx: &PluginContext) -> anyhow::Result<()> {
        Ok(())
    }

    async fn on_unload(&self, _ctx: &PluginContext) -> anyhow::Result<()> {
        Ok(())
    }

    fn event_concurrency(&self) -> usize {
        1
    }

    fn set_lock_timeout(&self, _timeout: Duration) {}
}

struct Slot {
    shared: Arc<dyn Plugin>,
    info: PluginInfo,
    settings: Option<toml::Value>,
    enabled: bool,
    config_dir: PathBuf,
    config_path: PathBuf,
    data_dir: PathBuf,
}

struct QueuedEvent {
    raw: Arc<Value>,
    deadline: Instant,
}

struct PluginWorker {
    sender: mpsc::Sender<QueuedEvent>,
    handle: tokio::task::JoinHandle<()>,
    tracker: TaskTracker,
}

pub struct PluginManager {
    bot: Bot,
    state: Arc<StateMap>,
    hook_timeout: Duration,
    dispatch_timeout: Duration,
    lock_timeout: Duration,
    call_timeout: Duration,
    queue_capacity: usize,
    config_root: PathBuf,
    data_root: PathBuf,
    slots: Vec<Slot>,
    workers: Mutex<Vec<Option<PluginWorker>>>,
}

impl PluginManager {
    pub fn new(bot: Bot) -> Self {
        Self {
            bot,
            state: Arc::new(StateMap::default()),
            hook_timeout: Duration::from_secs(10),
            dispatch_timeout: Duration::from_secs(25),
            lock_timeout: Duration::from_secs(2),
            call_timeout: Duration::from_secs(8),
            queue_capacity: 64,
            config_root: PathBuf::from("config"),
            data_root: PathBuf::from("data"),
            slots: Vec::new(),
            workers: Mutex::new(Vec::new()),
        }
    }

    pub fn with_hook_timeout(mut self, timeout: Duration) -> Self {
        self.hook_timeout = timeout;
        self
    }

    pub fn with_dispatch_timeout(mut self, timeout: Duration) -> Self {
        self.dispatch_timeout = timeout;
        self
    }

    pub fn with_lock_timeout(mut self, timeout: Duration) -> Self {
        self.lock_timeout = timeout;
        self
    }

    pub fn with_call_timeout(mut self, timeout: Duration) -> Self {
        self.call_timeout = timeout;
        self
    }

    pub fn with_queue_capacity(mut self, capacity: usize) -> Self {
        self.queue_capacity = capacity.max(1);
        self
    }

    pub fn with_plugin_paths(
        mut self,
        config_root: impl Into<PathBuf>,
        data_root: impl Into<PathBuf>,
    ) -> Self {
        self.config_root = config_root.into();
        self.data_root = data_root.into();
        self
    }

    pub fn state(&self) -> &Arc<StateMap> {
        &self.state
    }

    pub fn register(&mut self, plugin: Box<dyn Plugin>) {
        plugin.set_lock_timeout(self.lock_timeout);
        let shared: Arc<dyn Plugin> = Arc::from(plugin);
        let info = shared.info();
        self.slots.push(Slot {
            shared,
            info,
            settings: None,
            enabled: false,
            config_dir: PathBuf::new(),
            config_path: PathBuf::new(),
            data_dir: PathBuf::new(),
        });
    }

    fn context_for(&self, slot: &Slot) -> PluginContext {
        PluginContext {
            bot: self.bot.clone(),
            state: self.state.clone(),
            config: ConfigApi {
                settings: slot.settings.clone(),
                path: slot.config_path.clone(),
            },
            data: DataApi {
                dir: slot.data_dir.clone(),
            },
            plugin_count: self.slots.iter().filter(|slot| slot.enabled).count(),
            call_timeout: self.call_timeout,
        }
    }

    fn should_enable(cfg: &PluginsConfig, name: &str) -> bool {
        if cfg.disabled.iter().any(|disabled| disabled == name) {
            return false;
        }
        if cfg.enable_all {
            true
        } else {
            cfg.enabled.iter().any(|enabled| enabled == name)
        }
    }

    pub async fn initialize(&mut self, cfg: &PluginsConfig) {
        self.slots.sort_by_key(|slot| (slot.info.priority, 0i32));

        for index in 0..self.slots.len() {
            let name = self.slots[index].info.name.clone();
            let config_dir = self.config_root.join(&name);
            let data_dir = self.data_root.join(&name);
            let config_path = config_dir.join("config.toml");

            let mut merged = match tokio::fs::read_to_string(&config_path).await {
                Ok(text) if text.trim().is_empty() => toml::Table::new(),
                Ok(text) => match toml::from_str::<toml::Table>(&text) {
                    Ok(table) => table,
                    Err(error) => {
                        tracing::error!(%name, path = %config_path.display(), %error, "插件配置文件解析失败");
                        continue;
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
                Err(error) => {
                    tracing::error!(%name, path = %config_path.display(), %error, "读取插件配置文件失败");
                    continue;
                }
            };
            if let Some(toml::Value::Table(overrides)) = cfg.settings.get(&name) {
                for (key, value) in overrides {
                    merged.insert(key.clone(), value.clone());
                }
            }

            self.slots[index].settings = Some(toml::Value::Table(merged));
            self.slots[index].config_dir = config_dir;
            self.slots[index].config_path = config_path;
            self.slots[index].data_dir = data_dir;

            if !Self::should_enable(cfg, &name) {
                tracing::info!(%name, "插件被配置禁用");
                continue;
            }

            let ctx = self.context_for(&self.slots[index]);
            let plugin = Arc::clone(&self.slots[index].shared);

            if let Err(error) = self.run_hook(&name, "on_load", plugin.on_load(&ctx)).await {
                tracing::error!(%name, %error, "插件 on_load 失败，保持禁用");
                continue;
            }
            if let Err(error) = self
                .run_hook(&name, "on_enable", plugin.on_enable(&ctx))
                .await
            {
                tracing::error!(%name, %error, "插件 on_enable 失败，保持禁用");
                continue;
            }
            self.slots[index].enabled = true;
            tracing::info!(
                %name,
                version = %self.slots[index].info.version,
                priority = self.slots[index].info.priority,
                "插件已启用"
            );
        }
        let mut workers = Vec::with_capacity(self.slots.len());
        for index in 0..self.slots.len() {
            if self.slots[index].enabled {
                workers.push(Some(self.spawn_worker(index)));
            } else {
                workers.push(None);
            }
        }
        if let Ok(mut guard) = self.workers.lock() {
            *guard = workers;
        }
    }

    fn spawn_worker(&self, index: usize) -> PluginWorker {
        let slot = &self.slots[index];
        let (sender, mut receiver) = mpsc::channel::<QueuedEvent>(self.queue_capacity);
        let tracker = TaskTracker::new();
        let tracker_loop = tracker.clone();
        let semaphore = Arc::new(Semaphore::new(slot.shared.event_concurrency().max(1)));
        let bot = self.bot.clone();
        let state = Arc::clone(&self.state);
        let plugin = Arc::clone(&slot.shared);
        let name = slot.info.name.clone();
        let settings = slot.settings.clone();
        let config_path = slot.config_path.clone();
        let data_dir = slot.data_dir.clone();
        let hook_timeout = self.hook_timeout;
        let call_timeout = self.call_timeout;
        let plugin_count = self.slots.iter().filter(|slot| slot.enabled).count();
        let handle = tokio::spawn(async move {
            while let Some(queued) = receiver.recv().await {
                let Ok(permit) = Arc::clone(&semaphore).acquire_owned().await else {
                    break;
                };
                let remaining = queued.deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    tracing::warn!(%name, "插件事件已超过分发预算，已跳过");
                    continue;
                }
                let envelope = match crate::event::EventEnvelope::from_value((*queued.raw).clone())
                {
                    Ok(envelope) => Arc::new(envelope),
                    Err(error) => {
                        tracing::warn!(%name, %error, "插件事件解析失败");
                        continue;
                    }
                };
                let event_ctx = EventContext::new(bot.clone(), envelope);
                let ctx = PluginContext {
                    bot: bot.clone(),
                    state: Arc::clone(&state),
                    config: ConfigApi {
                        settings: settings.clone(),
                        path: config_path.clone(),
                    },
                    data: DataApi {
                        dir: data_dir.clone(),
                    },
                    plugin_count,
                    call_timeout,
                };
                let plugin = Arc::clone(&plugin);
                let name = name.clone();
                let timeout = hook_timeout.min(remaining);
                tracker_loop.spawn(async move {
                    let _permit = permit;
                    match tokio::time::timeout(timeout, plugin.on_event(&ctx, &event_ctx)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => tracing::error!(%name, %error, "插件处理事件失败"),
                        Err(_) => tracing::error!(
                            %name,
                            timeout_ms = timeout.as_millis() as u64,
                            "插件处理事件超时"
                        ),
                    }
                });
            }
        });
        PluginWorker {
            sender,
            handle,
            tracker,
        }
    }

    async fn run_hook<F>(&self, name: &str, hook: &str, future: F) -> anyhow::Result<()>
    where
        F: std::future::Future<Output = anyhow::Result<()>>,
    {
        match tokio::time::timeout(self.hook_timeout, future).await {
            Ok(result) => {
                result.map_err(|error| anyhow::anyhow!("插件 {name} 的 {hook} 失败: {error}"))
            }
            Err(_) => Err(anyhow::anyhow!(
                "插件 {name} 的 {hook} 超时（{}ms）",
                self.hook_timeout.as_millis()
            )),
        }
    }

    pub async fn dispatch(&self, event_ctx: &EventContext) {
        let deadline = Instant::now() + self.dispatch_timeout;
        let raw = Arc::new((*event_ctx.raw()).clone());
        let mut has_workers = false;
        if let Ok(mut guard) = self.workers.lock() {
            for (index, worker) in guard.iter_mut().enumerate() {
                let Some(worker) = worker.as_mut() else {
                    continue;
                };
                if !self.slots[index].enabled {
                    continue;
                }
                has_workers = true;
                let queued = QueuedEvent {
                    raw: Arc::clone(&raw),
                    deadline,
                };
                if let Err(error) = worker.sender.try_send(queued) {
                    match error {
                        mpsc::error::TrySendError::Full(_) => tracing::warn!(
                            name = %self.slots[index].info.name,
                            queue_capacity = self.queue_capacity,
                            "插件事件队列已满，已丢弃该事件"
                        ),
                        mpsc::error::TrySendError::Closed(_) => tracing::warn!(
                            name = %self.slots[index].info.name,
                            "插件事件队列已关闭"
                        ),
                    }
                }
            }
        }
        if has_workers {
            return;
        }
        for slot in &self.slots {
            if !slot.enabled {
                continue;
            }
            let ctx = self.context_for(slot);
            let name = slot.info.name.clone();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                tracing::warn!(%name, "插件事件已超过分发预算，已跳过");
                continue;
            }
            let timeout = self.hook_timeout.min(remaining);
            match tokio::time::timeout(timeout, slot.shared.on_event(&ctx, event_ctx)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::error!(%name, %error, "插件处理事件失败"),
                Err(_) => tracing::error!(
                    %name,
                    timeout_ms = timeout.as_millis() as u64,
                    "插件处理事件超时"
                ),
            }
        }
    }

    pub fn subscribe(self: &Arc<Self>, bus: &EventBus) {
        let manager = Arc::clone(self);
        bus.on_any(move |event_ctx, _envelope| {
            let manager = Arc::clone(&manager);
            async move {
                manager.dispatch(&event_ctx).await;
                Ok(())
            }
        });
    }

    async fn drain_workers(&self) {
        let workers: Vec<(usize, PluginWorker)> = {
            let Ok(mut guard) = self.workers.lock() else {
                return;
            };
            guard
                .iter_mut()
                .enumerate()
                .filter_map(|(index, slot)| slot.take().map(|worker| (index, worker)))
                .collect()
        };
        let deadline = Instant::now() + self.dispatch_timeout.max(Duration::from_millis(1));
        let mut handles = Vec::new();
        for (index, worker) in workers {
            drop(worker.sender);
            worker.tracker.close();
            handles.push((index, worker.handle, worker.tracker));
        }
        for (index, handle, tracker) in handles {
            let name = self.slots[index].info.name.clone();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if tokio::time::timeout(remaining.max(Duration::from_millis(1)), handle)
                .await
                .is_err()
            {
                tracing::warn!(%name, "插件事件消费者未在关停宽限期内排空");
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if tokio::time::timeout(remaining.max(Duration::from_millis(1)), tracker.wait())
                .await
                .is_err()
            {
                tracing::warn!(%name, "插件事件任务未在关停宽限期内完成");
            }
        }
    }

    pub async fn shutdown(&self) {
        self.drain_workers().await;
        for slot in &self.slots {
            if !slot.enabled {
                continue;
            }
            let ctx = self.context_for(slot);
            let name = slot.info.name.clone();
            match tokio::time::timeout(self.hook_timeout, slot.shared.on_disable(&ctx)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!(%name, %error, "插件 on_disable 失败"),
                Err(_) => tracing::warn!(%name, "插件 on_disable 超时"),
            }
        }
        for slot in &self.slots {
            let ctx = self.context_for(slot);
            let name = slot.info.name.clone();
            match tokio::time::timeout(self.hook_timeout, slot.shared.on_unload(&ctx)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!(%name, %error, "插件 on_unload 失败"),
                Err(_) => tracing::warn!(%name, "插件 on_unload 超时"),
            }
        }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn enabled_names(&self) -> Vec<String> {
        self.slots
            .iter()
            .filter(|slot| slot.enabled)
            .map(|slot| slot.info.name.clone())
            .collect()
    }

    pub fn is_enabled(&self, name: &str) -> bool {
        self.slots
            .iter()
            .any(|slot| slot.enabled && slot.info.name == name)
    }

    pub fn plugins(&self) -> Vec<(PluginInfo, bool)> {
        self.slots
            .iter()
            .map(|slot| (slot.info.clone(), slot.enabled))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Api;
    use crate::config::Config;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(default)]
    struct DirConfig {
        message: String,
        count: i64,
    }

    impl Default for DirConfig {
        fn default() -> Self {
            Self {
                message: "hello".into(),
                count: 3,
            }
        }
    }

    struct DirPlugin {
        load_called: AtomicBool,
        seen_count: Arc<std::sync::Mutex<Option<i64>>>,
    }

    impl DirPlugin {
        fn new() -> Self {
            Self {
                load_called: AtomicBool::new(false),
                seen_count: Arc::new(std::sync::Mutex::new(None)),
            }
        }
    }

    #[async_trait]
    impl Plugin for DirPlugin {
        fn info(&self) -> PluginInfo {
            PluginInfo {
                name: "dir-test".into(),
                version: "0.1.0".into(),
                description: String::new(),
                priority: 10,
            }
        }

        async fn on_load(&self, ctx: &PluginContext) -> anyhow::Result<()> {
            ctx.config.save_default(&DirConfig::default()).await?;
            assert!(ctx.config.path().exists());
            assert!(!ctx.data.dir().exists());
            let config = ctx.config.load::<DirConfig>()?;
            *self.seen_count.lock().unwrap() = Some(config.count);
            ctx.data.write("note.txt", "hello").await?;
            assert!(ctx.data.dir().is_dir());
            assert_eq!(ctx.data.read("note.txt").await?, Some(b"hello".to_vec()));
            ctx.data
                .write_json("state.json", &serde_json::json!({"ok": true}))
                .await?;
            let parsed: Option<serde_json::Value> = ctx.data.read_json("state.json").await?;
            assert_eq!(parsed.unwrap()["ok"], true);
            assert!(ctx.data.path("../escape").is_err());
            assert!(ctx.data.read("missing.txt").await?.is_none());
            self.load_called.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    async fn test_bot() -> crate::bot::Bot {
        let mut config = Config::parse(crate::config::DEFAULT_CONFIG).unwrap();
        config.connection.url = "ws://127.0.0.1:1/".into();
        config.connection.reconnect.enabled = false;
        let (api, _events) = Api::bind(config).await.unwrap();
        crate::bot::Bot::new(api)
    }

    #[tokio::test]
    async fn initialize_creates_plugin_config_and_data_directories() {
        let root = std::env::temp_dir().join(format!("xybot-plugin-dirs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config_root = root.join("config");
        let data_root = root.join("data");

        let bot = test_bot().await;
        let mut manager = PluginManager::new(bot).with_plugin_paths(&config_root, &data_root);
        let plugin = DirPlugin::new();
        let seen_count = Arc::clone(&plugin.seen_count);
        manager.register(Box::new(plugin));
        let mut cfg = PluginsConfig::default();
        cfg.settings.insert(
            "dir-test".into(),
            toml::from_str::<toml::Value>("count = 9\n").unwrap(),
        );
        manager.initialize(&cfg).await;

        assert!(
            manager.is_enabled("dir-test"),
            "插件应已启用: {:?}",
            manager.plugins()
        );
        assert_eq!(*seen_count.lock().unwrap(), Some(9));
        assert!(config_root.join("dir-test").join("config.toml").exists());
        assert!(data_root.join("dir-test").join("note.txt").exists());
        assert!(data_root.join("dir-test").join("state.json").exists());
        let text =
            std::fs::read_to_string(config_root.join("dir-test").join("config.toml")).unwrap();
        assert!(text.contains("message = \"hello\""));
        assert!(text.contains("count = 3"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn initialize_skips_disabled_plugin_hooks_and_data_directory() {
        let root =
            std::env::temp_dir().join(format!("xybot-plugin-disabled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config_root = root.join("config");
        let data_root = root.join("data");
        let bot = test_bot().await;
        let mut manager = PluginManager::new(bot).with_plugin_paths(&config_root, &data_root);
        let plugin = DirPlugin::new();
        let seen_count = Arc::clone(&plugin.seen_count);
        manager.register(Box::new(plugin));
        let mut cfg = PluginsConfig::default();
        cfg.disabled.push("dir-test".into());
        manager.initialize(&cfg).await;
        assert!(!manager.is_enabled("dir-test"));
        assert!(seen_count.lock().unwrap().is_none());
        assert!(!config_root.join("dir-test").join("config.toml").exists());
        assert!(!data_root.join("dir-test").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    struct BlockingPlugin {
        name: &'static str,
        delay: Duration,
        seen: Arc<std::sync::atomic::AtomicUsize>,
    }

    struct RecordingPlugin {
        seen: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait]
    impl Plugin for RecordingPlugin {
        fn info(&self) -> PluginInfo {
            PluginInfo {
                name: "recording".into(),
                version: "0.1.0".into(),
                description: String::new(),
                priority: 200,
            }
        }

        async fn on_event(
            &self,
            _ctx: &PluginContext,
            _event: &EventContext,
        ) -> anyhow::Result<()> {
            self.seen.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[async_trait]
    impl Plugin for BlockingPlugin {
        fn info(&self) -> PluginInfo {
            PluginInfo {
                name: self.name.into(),
                version: "0.1.0".into(),
                description: String::new(),
                priority: 10,
            }
        }

        async fn on_event(
            &self,
            _ctx: &PluginContext,
            _event: &EventContext,
        ) -> anyhow::Result<()> {
            tokio::time::sleep(self.delay).await;
            self.seen.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    async fn test_event() -> EventContext {
        let envelope = crate::event::EventEnvelope::from_value(serde_json::json!({
            "time": 1,
            "self_id": 1,
            "post_type": "message",
            "message_type": "group",
            "sub_type": "normal",
            "message_id": 1,
            "group_id": 2,
            "user_id": 3,
            "message": [{"type": "text", "data": {"text": "hi"}}],
            "raw_message": "hi",
            "sender": {"user_id": 3, "nickname": "n"}
        }))
        .unwrap();
        let bot = test_bot().await;
        EventContext::new(bot, std::sync::Arc::new(envelope))
    }

    #[tokio::test]
    async fn slow_plugin_queue_does_not_block_other_plugins() {
        let root = std::env::temp_dir().join(format!("xybot-plugin-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config_root = root.join("config");
        let data_root = root.join("data");
        let bot = test_bot().await;
        let mut manager = PluginManager::new(bot)
            .with_plugin_paths(&config_root, &data_root)
            .with_hook_timeout(Duration::from_secs(2))
            .with_dispatch_timeout(Duration::from_secs(2))
            .with_queue_capacity(4);
        let slow_seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let fast_seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        manager.register(Box::new(BlockingPlugin {
            name: "slow",
            delay: Duration::from_millis(600),
            seen: Arc::clone(&slow_seen),
        }));
        manager.register(Box::new(RecordingPlugin {
            seen: Arc::clone(&fast_seen),
        }));
        let cfg = PluginsConfig::default();
        manager.initialize(&cfg).await;
        let event = test_event().await;
        let started = std::time::Instant::now();
        manager.dispatch(&event).await;
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(200),
            "dispatch 不应等待插件: {elapsed:?}"
        );
        manager.dispatch(&event).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(
            fast_seen.load(Ordering::SeqCst) >= 1,
            "快速插件应已收到事件，不被慢插件阻塞"
        );
        assert_eq!(
            slow_seen.load(Ordering::SeqCst),
            0,
            "慢插件此时仍应在处理第一个事件"
        );
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(slow_seen.load(Ordering::SeqCst) >= 1);
        manager.shutdown().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn main_config_settings_override_plugin_config_file() {
        let root =
            std::env::temp_dir().join(format!("xybot-plugin-override-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config_root = root.join("config");
        let data_root = root.join("data");
        let bot = test_bot().await;
        let mut manager = PluginManager::new(bot).with_plugin_paths(&config_root, &data_root);
        let plugin = DirPlugin::new();
        let seen_count = Arc::clone(&plugin.seen_count);
        manager.register(Box::new(plugin));
        let mut cfg = PluginsConfig::default();
        cfg.settings.insert(
            "dir-test".into(),
            toml::from_str::<toml::Value>("count = 9\n").unwrap(),
        );
        manager.initialize(&cfg).await;
        assert!(manager.is_enabled("dir-test"));
        assert_eq!(*seen_count.lock().unwrap(), Some(9));
        let text =
            std::fs::read_to_string(config_root.join("dir-test").join("config.toml")).unwrap();
        assert!(text.contains("count = 3"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
