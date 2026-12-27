# 外部插件

[返回 README](../README.md) · [快速开始](getting-started.md) · [配置参考](configuration.md)

框架**不内置任何插件实现**。插件是独立的动态库（Windows `.dll` / Linux `.so` / macOS `.dylib`），放在运行目录的 `plugins/` 中，启动时由框架自动扫描加载。

## 目录与配置约定

```text
<运行目录>/
├─ plugins/
│  ├─ <name>.dll              动态库
│  └─ <name>/<lib>.dll        或放在同名子目录中
├─ config/
│  └─ <plugin_name>/config.toml
└─ data/
   └─ <plugin_name>/
```

- 插件配置：`<plugins.config_root>/<plugin_name>/config.toml`（默认 `config/<plugin_name>/config.toml`）
- 插件数据：`<plugins.data_root>/<plugin_name>/`（默认 `data/<plugin_name>/`）
- 加载插件时框架自动创建以上目录：`config.toml` 不存在时用插件的 `default_config()` 生成（未定义时为空文件）
- 配置读取：先读取 `config/<plugin_name>/config.toml`，再用主配置中的 `[plugins.settings.<plugin_name>]` 覆盖同名顶层键
- 即使插件被配置禁用，其配置与数据目录仍会被创建，但不会执行任何钩子
- 同一时间不允许两个插件使用相同 `name`

## 插件生命周期

| 阶段 | 行为 |
| --- | --- |
| 扫描加载 | `load_plugins(directory)` 加载每个动态库，读取 `info` 与 `default_config`；加载失败或名称重复的插件被跳过并记录错误 |
| 排序 | 按 `PluginInfo.priority` 升序（数值小者先执行），同优先级保持注册顺序 |
| 初始化 | 为所有已注册插件准备配置/数据目录；对启用的插件按顺序执行 `on_load` → `on_enable`；任一钩子失败或超时（`plugins.hook_timeout_ms`）则保持禁用 |
| 事件分发 | 每个事件按优先级顺序调用已启用插件的 `on_event`；单插件失败或超时仅记录日志 |
| 关停 | 已启用插件执行 `on_disable`，随后所有插件执行 `on_unload` |

## 插件 ABI（v2）

插件与宿主之间只通过 C ABI 结构体与 UTF-8 JSON 文本交互。

宿主为每个插件维护**持久的 `HostBridge`**：自 `on_load` 首次调用起有效，直到 `on_unload` 返回并卸载插件为止（同一段内存地址在每次钩子调用之间保持不变）。因此插件可以把 `PluginApi` 复制到后台线程中用于主动发送消息、查询信息等。

### 入口符号

动态库导出：

```rust
pub type PluginEntry = unsafe extern "C" fn() -> *const PluginVtable;
pub const ENTRY_SYMBOL: &[u8] = b"xybot_plugin_entry\0";
pub const ABI_VERSION: u32 = 2;
```

宿主通过 `libloading` 查找 `xybot_plugin_entry` 并调用，返回的 `*const PluginVtable` 必须非空且 `abi_version == 1`。

### `PluginVtable`

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `abi_version` | `u32` | 必须为 `1` |
| `context` | `*mut c_void` | 插件自有上下文指针，回传给所有回调 |
| `info` | `fn(ctx) -> *const c_char` | 返回 JSON：`{"name","version","description","priority"}`，指针在插件存活期间有效 |
| `default_config` | `Option<fn(ctx) -> *const c_char>` | 返回 TOML 文本（可空指针表示无默认配置） |
| `on_load` / `on_enable` / `on_disable` / `on_unload` | `Option<fn(ctx, *const HostBridge) -> i32>` | 返回 `0` 成功，非 `0` 失败（错误文本由 `last_error` 取得） |
| `on_event` | `fn(ctx, *const HostBridge, event_json: *const c_char) -> i32` | 事件原始 JSON 作为参数，返回同上 |
| `last_error` | `fn(ctx) -> *const c_char` | 返回最近一次失败的错误文本（借用的 C 字符串） |
| `destroy` | `Option<fn(ctx)>` | 卸载动态库前释放插件上下文 |

### `HostBridge`

宿主在每次调用钩子时构造并传入：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `abi_version` | `u32` | 宿主 ABI 版本 |
| `context` | `*mut c_void` | 宿主上下文 |
| `call` | `fn(ctx, request_json) -> *mut c_char` | 执行动作：请求 `{"action":"...","params":{...}}`；返回 JSON 信封字符串（调用方用 `free` 释放），传输层错误时返回 `{"status":"failed","retcode":-1,"wording":"..."}` |
| `free` | `fn(ptr)` | 释放 `call` 返回的字符串 |
| `log` | `fn(ctx, level, message)` | 写日志：`1` info、`2` warn、`3` debug、`4` error（其它按 info） |
| `paths` | `fn(ctx) -> *const c_char` | 返回 JSON：`{"config_dir","config_path","data_dir","settings"}`，`settings` 为合并后的配置对象 |

## 编写插件

模板位于 [`examples/plugin_template/`](../examples/plugin_template/Cargo.toml)。

### `Cargo.toml`

```toml
[package]
name = "example_plugin"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
anyhow = "1"
toml = "0.8"
xybot = { path = "../../" }
```

### `src/lib.rs`

```rust
use anyhow::Result;
use xybot::event::{Event, EventEnvelope};
use xybot::external::{ExternalPlugin, PluginApi};
use xybot::message::Message;
use xybot::plugin::PluginInfo;

#[derive(Default)]
struct EchoPlugin;

impl ExternalPlugin for EchoPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "echo".into(),
            version: "0.1.0".into(),
            description: "引用回复 !echo 后的文本".into(),
            priority: 100,
        }
    }

    fn default_config(&self) -> Option<toml::Value> {
        Some(toml::from_str("prefix = \"!echo\"").unwrap())
    }

    fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> Result<()> {
        if let Event::GroupMessage(message) = &event.event {
            if let Some(rest) = message.text().trim().strip_prefix("!echo ") {
                api.quote(event, Message::from_text(rest.trim()))
                    .map_err(|error| anyhow::anyhow!(error))?;
            }
        }
        Ok(())
    }
}

xybot::export_plugin!(EchoPlugin);
```

`xybot::export_plugin!` 有两种形式：

- `export_plugin!(TypeName)`：`TypeName: ExternalPlugin + Default`
- `export_plugin!(expression)`：传入插件实例

宏会生成 `#[unsafe(no_mangle)] pub extern "C" fn xybot_plugin_entry()`，并用 `Drop` 守护上下文与 panic 捕获（钩子内 panic 会转换为错误文本，不会穿透 FFI）。

### 构建与部署

```bash
cargo build --release --manifest-path examples/plugin_template/Cargo.toml
mkdir -p plugins
cp examples/plugin_template/target/release/example_plugin.dll plugins/
```

- Windows 产物：`example_plugin.dll`；Linux：`libexample_plugin.so`；macOS：`libexample_plugin.dylib`
- 插件与宿主必须使用同一版本的 `xybot` crate（ABI v2；ABI v1 插件需重新编译）

## `ExternalPlugin` trait

钩子均为同步函数（宿主在阻塞线程池中调用，同一插件内部的调用由宿主串行化）：

```rust
pub trait ExternalPlugin: Send + Sync + 'static {
    fn info(&self) -> PluginInfo;
    fn default_config(&self) -> Option<toml::Value> { None }
    fn on_load(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
    fn on_enable(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
    fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> anyhow::Result<()> { Ok(()) }
    fn on_disable(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
    fn on_unload(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
}
```

## `PluginApi`

插件侧同步 API（通过宿主 `HostBridge` 转发）：

| 方法 | 说明 |
| --- | --- |
| `execute(action: A: ApiAction) -> Result<A::Output>` | 执行类型化动作并解码响应（如 `SendGroupMsg`、`GetGroupInfo` 等 72 个动作） |
| `call_raw(action, params) -> Result<Value>` | 调用任意动作并返回 `data` |
| `call_response(action, params) -> Result<ApiResponse>` | 调用并返回完整回执信封（`xybot::onebot::response::ApiResponse::parse` 解析） |
| `reply(event, message) -> Result<i64>` | 按事件会话自动回复（群聊/私聊） |
| `quote(event, message) -> Result<i64>` | 引用当前消息回复（校验消息 ID 并拒绝重复引用） |
| `approve(event) -> Result<()>` | 同意好友请求 / 加群请求 |
| `reject(event, reason: Option<String>) -> Result<()>` | 拒绝好友请求 / 加群请求 |
| `config_dir() -> Option<PathBuf>` / `config_path() -> Option<PathBuf>` / `data_dir() -> Option<PathBuf>` | 插件配置目录、配置文件路径、数据目录 |
| `settings() -> Option<Value>` / `setting(key) -> Option<Value>` | 合并后的插件配置（JSON）及单个键 |
| `data_file(name) -> Result<PathBuf>` | 数据目录下的文件路径；`name` 必须是单个文件名（不含 `/`、`\`、`.`、`..`） |
| `read_data(name) -> Result<Option<Vec<u8>>>` / `write_data(name, bytes) -> Result<PathBuf>` | 同步读写数据文件（不存在返回 `None`；写入时自动建目录） |
| `read_json::<T>(name) -> Result<Option<T>>` / `write_json(name, &value) -> Result<PathBuf>` | JSON 读写辅助 |
| `log_info` / `log_warn` / `log_debug` / `log_error` | 写入宿主日志（带插件名） |
| `plugin_count() -> usize` | 当前已启用的插件数量 |

`event` 参数为 `xybot::event::EventEnvelope`（含类型化 `event: Event` 与原始 `raw: Arc<Value>`），插件内可直接使用 `xybot` 的全部类型：`Message` 构造器、动作结构体、`ApiResponse` 等。

`PluginApi` 是 `Copy + Send + Sync` 的轻量句柄：`let api = *api;` 可传入后台线程用于主动调用动作或发送消息。后台线程必须在 `on_disable` / `on_unload` 中停止并 `join` 后再返回，此后宿主才会释放持久 Bridge。同一插件内部的钩子调用由宿主串行化，但后台线程发起的 API 调用与钩子并发进行。

## 进程内插件（嵌入用法）

如果以库的形式嵌入 xybot（不依赖外部动态库），也可以直接实现异步 `Plugin` trait 并通过 `App::builder().plugin(instance)` 注册。它与外部插件共享同一 `PluginManager` 生命周期与目录约定，配置与数据通过 `PluginContext` 访问：

```rust
use async_trait::async_trait;
use xybot::event::EventContext;
use xybot::message::Message;
use xybot::plugin::{Plugin, PluginContext, PluginInfo};

struct Greeter;

#[async_trait]
impl Plugin for Greeter {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "greeter".into(), version: "0.1.0".into(), description: String::new(), priority: 100 }
    }

    fn default_config(&self) -> Option<toml::Value> {
        Some(toml::from_str("template = \"欢迎 {user}\"").unwrap())
    }

    async fn on_load(&self, ctx: &PluginContext) -> anyhow::Result<()> {
        let _ = ctx.read_json::<serde_json::Value>("state.json").await?;
        ctx.write_data("ready.txt", "ok").await?;
        Ok(())
    }

    async fn on_event(&self, ctx: &PluginContext, event: &EventContext) -> anyhow::Result<()> {
        if let xybot::Event::GroupMessage(message) = event.event() {
            if message.text().trim() == "hi" {
                let template = ctx.setting_as::<String>("template").unwrap_or_else(|| "你好 {user}".into());
                let text = template.replace("{user}", &message.user_id.to_string());
                event.reply(Message::from_text(text)).await?;
            }
        }
        Ok(())
    }
}
```

`Plugin` trait 方法：`info()`、`default_config()`、`on_load()`、`on_enable()`、`on_event(ctx, event_ctx)`、`on_disable()`、`on_unload()`（均为 `async`，`&self`）。

`PluginContext` 字段与方法：

| 成员 | 说明 |
| --- | --- |
| `bot` | `Bot` 门面 |
| `state` | 插件间共享的 `StateMap`（`set` / `get::<T>` / `remove`） |
| `settings` | 合并后的 `Option<toml::Value>` |
| `config_dir` / `config_path` / `data_dir` | 路径，以及同名访问器方法 |
| `setting(key)` / `setting_as::<T>(key)` | 读取配置键 |
| `data_file(name)` / `read_data(name)` / `write_data(name, bytes)` | 数据文件辅助（同样拒绝路径穿越） |
| `read_json::<T>(name)` / `write_json(name, value)` | JSON 读写辅助 |

`PluginManager`：`new(bot)`、`with_hook_timeout(d)`、`with_plugin_paths(config_root, data_root)`、`register(plugin)`、`initialize(&PluginsConfig).await`、`dispatch(&EventContext).await`、`subscribe(&EventBus)`、`shutdown().await`、`enabled_names()`、`is_enabled(name)`、`plugins()`。
