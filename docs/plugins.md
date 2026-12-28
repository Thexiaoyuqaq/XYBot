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
- **框架不会自动生成插件配置文件**：`config.toml` 只有在你手动创建，或插件在 `on_load` 中主动调用 `api.config.save_default(&T::default())`（进程内插件：`ctx.config.save_default(&value).await?`）时才会存在
- `save_default` 通过 `serde` 序列化类型化配置结构体为 TOML，并且仅在文件不存在时写入（`create_new`），已存在则返回 `false` 不覆盖
- **框架不会预先创建插件数据目录**：只有插件通过 `api.data.write` / `ctx.data.write` 写入数据时才会按需创建 `data/<plugin_name>/`（需要直接使用目录的插件应在 `on_load` 中自行 `create_dir_all`）
- 配置读取：读取已存在的 `config/<plugin_name>/config.toml`（不存在视为空表），再用主配置中的 `[plugins.settings.<plugin_name>]` 覆盖同名顶层键
- 被禁用的插件不会创建数据目录，不会执行任何钩子，也不会生成配置文件
- 同一时间不允许两个插件使用相同 `name`

## 插件生命周期

| 阶段 | 行为 |
| --- | --- |
| 扫描加载 | `load_plugins(directory)` 加载每个动态库并读取 `info`；加载失败或名称重复的插件被跳过并记录错误 |
| 排序 | 按 `PluginInfo.priority` 升序（数值小者先执行），同优先级保持注册顺序 |
| 初始化 | 读取已有配置文件（与 `[plugins.settings.<name>]` 合并），不预先创建数据目录；按优先级依次执行各已启用插件的 `on_load` → `on_enable`，随后为每个已启用插件启动独立事件工作队列；`on_load` 中可通过 `api.config.save_default` 在文件缺失时写入默认配置；任一钩子失败或超时（`plugins.hook_timeout_ms`）则保持禁用 |
| 事件分发 | 事件仅按优先级投递到各已启用插件各自的有界队列（`plugins.queue_capacity`），投递不等待插件处理完成；每个插件由独立工作队列按顺序、串行处理自己的事件（同一插件内不会并发执行 `on_event`，可通过 `Plugin::event_concurrency` 控制并发上限），慢插件不会阻塞其他插件；所有队列共享本次事件的剩余时间预算 `plugins.dispatch_timeout_ms`，超过预算的事件会被跳过并记录日志；单次 `on_event` 仍受 `plugins.hook_timeout_ms` 限制 |
| 关停 | 先排空并停止各插件事件队列，再执行已启用插件的 `on_disable`，随后所有插件执行 `on_unload` |

## 插件 ABI（v3）

插件与宿主之间只通过 C ABI 结构体与 UTF-8 JSON 文本交互。

宿主为每个插件维护**持久的 `HostBridge`**：自 `on_load` 首次调用起有效，直到 `on_unload` 返回并卸载插件为止（同一段内存地址在每次钩子调用之间保持不变）。因此插件可以把 `PluginApi` 复制到后台线程中用于主动发送消息、查询信息等。

宿主调用插件钩子（`on_event` 等）前会以 `plugins.lock_timeout_ms` 获取该插件的串行锁：等待超时则记录错误、放弃本次调用并继续处理后续事件，不会让被阻塞的旧任务长期占住锁或无限占用阻塞线程。插件发起的宿主 API 调用默认受 `plugins.call_timeout_ms` 限制（也可用 `call_response_timeout` / `call_raw_timeout` 等接口为单次调用指定更小超时）。

### 入口符号

动态库导出：

```rust
pub type PluginEntry = unsafe extern "C" fn() -> *const PluginVtable;
pub const ENTRY_SYMBOL: &[u8] = b"xybot_plugin_entry\0";
pub const ABI_VERSION: u32 = 3;
```

宿主通过 `libloading` 查找 `xybot_plugin_entry` 并调用，返回的 `*const PluginVtable` 必须非空且 `abi_version == 3`。

### `PluginVtable`

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `abi_version` | `u32` | 必须为 `3` |
| `context` | `*mut c_void` | 插件自有上下文指针，回传给所有回调 |
| `info` | `fn(ctx) -> *const c_char` | 返回 JSON：`{"name","version","description","priority"}`，指针在插件存活期间有效 |
| `on_load` / `on_enable` / `on_disable` / `on_unload` | `Option<fn(ctx, *const HostBridge) -> i32>` | 返回 `0` 成功，非 `0` 失败（错误文本由 `last_error` 取得） |
| `on_event` | `fn(ctx, *const HostBridge, event_json: *const c_char) -> i32` | 事件原始 JSON 作为参数，返回同上 |
| `last_error` | `fn(ctx) -> *const c_char` | 返回最近一次失败的错误文本（借用的 C 字符串） |
| `destroy` | `Option<fn(ctx)>` | 卸载动态库前释放插件上下文 |

### `HostBridge`

宿主为每个插件创建并持久传入（自首次钩子调用起有效，直到 `on_unload` 返回后释放）：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `abi_version` | `u32` | 宿主 ABI 版本 |
| `context` | `*mut c_void` | 宿主上下文 |
| `call` | `fn(ctx, request_json) -> *mut c_char` | 执行动作：请求 `{"action":"...","params":{...}}`；返回 JSON 信封字符串（调用方用 `free` 释放），传输层错误时返回 `{"status":"failed","retcode":-1,"wording":"..."}`；默认受 `plugins.call_timeout_ms` 限制 |
| `call_timeout` | `fn(ctx, request_json, timeout_ms) -> *mut c_char` | 与 `call` 相同，但用 `timeout_ms` 作为本次动作调用的超时（`0` 表示使用宿主默认超时） |
| `free` | `fn(ptr)` | 释放 `call` 返回的字符串 |
| `log` | `fn(ctx, level, message)` | 写日志：`1` info、`2` warn、`3` debug、`4` error（其它按 info） |
| `paths` | `fn(ctx) -> *const c_char` | 返回 JSON：`{"config_dir","config_path","data_dir","settings","plugin_count"}`，`settings` 为合并后的配置对象 |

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
serde = { version = "1", features = ["derive"] }
xybot = { path = "../../" }
```

### `src/lib.rs`

```rust
use std::sync::OnceLock;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use xybot::event::{Event, EventEnvelope};
use xybot::external::{ExternalPlugin, PluginApi};
use xybot::message::Message;
use xybot::plugin::PluginInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct EchoConfig {
    prefix: String,
}

impl Default for EchoConfig {
    fn default() -> Self {
        Self {
            prefix: "!echo".into(),
        }
    }
}

#[derive(Default)]
struct EchoPlugin {
    config: OnceLock<EchoConfig>,
}

impl ExternalPlugin for EchoPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "echo".into(),
            version: "0.1.0".into(),
            description: "引用回复 !echo 后的文本".into(),
            priority: 100,
        }
    }

    fn on_load(&self, api: &PluginApi) -> Result<()> {
        api.config.save_default(&EchoConfig::default())?;
        let config = api.config.load::<EchoConfig>()?;
        let _ = self.config.set(config);
        Ok(())
    }

    fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> Result<()> {
        let text = match &event.event {
            Event::GroupMessage(message) => message.text(),
            Event::PrivateMessage(message) => message.text(),
            _ => return Ok(()),
        };
        let text = text.trim();
        let prefix = self
            .config
            .get()
            .map(|config| config.prefix.as_str())
            .unwrap_or("!echo");
        if let Some(rest) = text.strip_prefix(prefix) {
            let rest = rest.trim();
            if !rest.is_empty() {
                api.message
                    .quote(event, Message::from_text(rest))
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
- 插件与宿主必须使用同一版本的 `xybot` crate（ABI v3；ABI v2 及更早插件需重新编译）

## `ExternalPlugin` trait

钩子均为同步函数（宿主在阻塞线程池中调用，同一插件内部的调用由宿主串行化）：

```rust
pub trait ExternalPlugin: Send + Sync + 'static {
    fn info(&self) -> PluginInfo;
    fn on_load(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
    fn on_enable(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
    fn on_event(&self, api: &PluginApi, event: &EventEnvelope) -> anyhow::Result<()> { Ok(()) }
    fn on_disable(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
    fn on_unload(&self, api: &PluginApi) -> anyhow::Result<()> { Ok(()) }
}
```

## `PluginApi`

`PluginApi` 按领域拆分为模块字段，不再把大量方法平铺在顶层：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `config` | `ConfigApi` | 读取/保存/初始化插件配置 |
| `data` | `DataApi` | 读写插件数据目录内的文件 |
| `group` | `GroupApi` | 群列表、群信息、成员、管理操作 |
| `message` | `MessageApi` | 群聊/私聊发送、引用回复、撤回、获取消息 |
| `friend` | `FriendApi` | 好友列表、资料、备注、删除、点赞 |
| `account` | `AccountApi` | 登录号信息、在线状态、版本信息 |
| `request` | `RequestApi` | 同意/拒绝好友请求与加群请求 |

顶层辅助方法：

| 方法 | 说明 |
| --- | --- |
| `execute<A: ApiAction>(action) -> Result<A::Output>` | 执行类型化动作并解码响应（72 个内置动作，如 `SendGroupMsg`、`GetGroupInfo`） |
| `call_response(action: &str, params: Value) -> Result<ApiResponse>` | 调用任意动作并返回完整回执信封 |
| `call_response_timeout(action: &str, params: Value, timeout_ms: u64) -> Result<ApiResponse>` | 同上，并指定本次调用超时 |
| `call_raw(action: &str, params: Value) -> Result<Value>` | 调用任意动作并返回 `data` |
| `call_raw_timeout(action: &str, params: Value, timeout_ms: u64) -> Result<Value>` | 同上，并指定本次调用超时 |
| `log_info` / `log_warn` / `log_debug` / `log_error` | 写入宿主日志（带插件名） |
| `plugin_count() -> usize` | 当前已启用的插件数量 |

### `api.config`（`ConfigApi`）

| 方法 | 说明 |
| --- | --- |
| `path() -> Option<PathBuf>` / `dir() -> Option<PathBuf>` | 配置文件路径与所在目录 |
| `exists() -> bool` | 配置文件是否存在 |
| `raw() -> Option<Value>` | 合并后的原始配置（JSON） |
| `load::<T>() -> Result<T>` | 将合并配置反序列化为 `T`（要求 `T: DeserializeOwned + Default`；空配置返回 `T::default()`） |
| `save(&T) -> Result<()>` | 将 `T` 序列化为 pretty TOML 并覆盖写入 `config/<name>/config.toml` |
| `save_default(&T) -> Result<bool>` | 文件不存在时写入序列化后的默认配置并返回 `true`；已存在返回 `false` 不覆盖 |

### `api.data`（`DataApi`）

| 方法 | 说明 |
| --- | --- |
| `dir() -> Option<PathBuf>` | 数据目录 |
| `path(name) -> Result<PathBuf>` | 数据目录下的文件路径；`name` 必须是不含 `/`、`\`、`.`、`..` 的单个文件名 |
| `exists(name) -> bool` | 数据文件是否存在 |
| `read(name) -> Result<Option<Vec<u8>>>` / `write(name, bytes) -> Result<PathBuf>` | 二进制读写（不存在返回 `None`，写入自动建目录） |
| `read_text(name) -> Result<Option<String>>` / `write_text(name, text) -> Result<PathBuf>` | UTF-8 文本读写 |
| `read_json::<T>(name) -> Result<Option<T>>` / `write_json(name, &T) -> Result<PathBuf>` | JSON 读写 |
| `remove(name) -> Result<bool>` | 删除数据文件（不存在返回 `false`） |

### `api.group`（`GroupApi`）

| 方法 | 说明 |
| --- | --- |
| `list(no_cache) -> Result<Vec<GroupInfo>>` | 群列表 |
| `info(group_id, no_cache) -> Result<GroupInfo>` | 群信息 |
| `members(group_id, no_cache) -> Result<Vec<GroupMemberInfo>>` | 群成员列表 |
| `member(group_id, user_id, no_cache) -> Result<GroupMemberInfo>` | 单个群成员信息 |
| `member_optional(group_id, user_id, no_cache) -> Result<Option<GroupMemberInfo>>` | 群成员信息；成员不存在（retcode 1404 或空 data）返回 `Ok(None)` |
| `member_optional_timeout(group_id, user_id, no_cache, timeout_ms)` | 同上，并指定本次查询超时（适合 HTTP 服务等有时限的调用） |
| `list_timeout(no_cache, timeout_ms)` / `members_timeout(group_id, no_cache, timeout_ms)` / `kick_timeout(group_id, user_id, reject_add_request, timeout_ms)` | 指定超时的群列表、群成员列表与踢人操作 |
| `is_admin(group_id, user_id) -> bool` | 是否为群主或管理员（查询失败返回 `false`） |
| `kick(group_id, user_id, reject_add_request) -> Result<()>` | 踢出成员 |
| `ban(group_id, user_id, duration) -> Result<()>` / `unban(group_id, user_id) -> Result<()>` | 禁言 / 解除禁言 |
| `whole_ban(group_id, enable) -> Result<()>` | 全员禁言 |
| `set_admin(group_id, user_id, enable) -> Result<()>` | 设置/取消管理员 |
| `set_card(group_id, user_id, card) -> Result<()>` | 设置群名片 |
| `leave(group_id, is_dismiss) -> Result<()>` | 退群 / 解散 |
| `sign(group_id) -> Result<()>` | 群签到 |

### `api.message`（`MessageApi`）

| 方法 | 说明 |
| --- | --- |
| `send_group(group_id, message) -> Result<i64>` / `send_private(user_id, message) -> Result<i64>` | 发送 `Message`（构造器 DSL，无手写 CQ 码），返回消息 ID |
| `send_group_text(group_id, text) -> Result<i64>` / `send_private_text(user_id, text) -> Result<i64>` | 发送纯文本 |
| `send_group_quoted(group_id, message, reply_to: Option<i64>) -> Result<i64>` / `send_private_quoted(...)` | 发送并引用指定消息（`None` 或非法 ID 时普通发送） |
| `reply(event, message) -> Result<i64>` | 按事件会话自动回复（群聊/私聊） |
| `quote(event, message) -> Result<i64>` | 引用当前消息回复（校验消息 ID 并拒绝重复引用） |
| `recall(message_id) -> Result<()>` | 撤回消息 |
| `get(message_id) -> Result<MessageInfo>` | 获取消息 |
| `forward(id) -> Result<ForwardMessageInfo>` | 获取合并转发消息 |

### `api.friend`（`FriendApi`）

| 方法 | 说明 |
| --- | --- |
| `list() -> Result<Vec<FriendInfo>>` | 好友列表 |
| `info(user_id, no_cache) -> Result<StrangerInfo>` | 陌生人/好友资料 |
| `remark(user_id, remark) -> Result<()>` | 设置好友备注 |
| `delete(user_id, block: Option<bool>) -> Result<()>` | 删除好友，可选是否拉黑 |
| `like(user_id, times) -> Result<()>` | 点赞 |

### `api.account`（`AccountApi`）

| 方法 | 说明 |
| --- | --- |
| `login_info() -> Result<LoginInfo>` | 登录号信息 |
| `status() -> Result<StatusInfo>` | 在线状态 |
| `version() -> Result<VersionInfo>` | 协议端版本 |

### `api.request`（`RequestApi`）

| 方法 | 说明 |
| --- | --- |
| `approve_friend(flag, remark) -> Result<()>` / `reject_friend(flag) -> Result<()>` | 同意 / 拒绝好友请求 |
| `approve_group(flag, sub_type) -> Result<()>` / `reject_group(flag, sub_type, reason) -> Result<()>` | 同意 / 拒绝加群请求 |

`event` 参数为 `xybot::event::EventEnvelope`（含类型化 `event: Event` 与原始 `raw: Arc<Value>`），插件内可直接使用 `xybot` 的全部类型：`Message` 构造器、动作结构体、`ApiResponse` 等。

`PluginApi` 是 `Copy + Send + Sync` 的轻量句柄：`let api = *api;` 可传入后台线程用于主动调用动作或发送消息。后台线程必须在 `on_disable` / `on_unload` 中停止并 `join` 后再返回，此后宿主才会释放持久 Bridge。同一插件内部的钩子调用由宿主串行化，但后台线程发起的 API 调用与钩子并发进行。

## 进程内插件（嵌入用法）

如果以库的形式嵌入 xybot（不依赖外部动态库），也可以直接实现异步 `Plugin` trait 并通过 `App::builder().plugin(instance)` 注册。它与外部插件共享同一 `PluginManager` 生命周期与目录约定，配置与数据通过 `PluginContext` 的 `config` / `data` 模块访问：

```rust
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use xybot::event::EventContext;
use xybot::message::Message;
use xybot::plugin::{Plugin, PluginContext, PluginInfo};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct GreeterConfig {
    template: String,
}

impl Default for GreeterConfig {
    fn default() -> Self {
        Self {
            template: "欢迎 {user}".into(),
        }
    }
}

struct Greeter;

#[async_trait]
impl Plugin for Greeter {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "greeter".into(), version: "0.1.0".into(), description: String::new(), priority: 100 }
    }

    async fn on_load(&self, ctx: &PluginContext) -> anyhow::Result<()> {
        ctx.config.save_default(&GreeterConfig::default()).await?;
        let _ = ctx.data.read_json::<serde_json::Value>("state.json").await?;
        ctx.data.write_text("ready.txt", "ok").await?;
        Ok(())
    }

    async fn on_event(&self, ctx: &PluginContext, event: &EventContext) -> anyhow::Result<()> {
        if let xybot::Event::GroupMessage(message) = event.event() {
            if message.text().trim() == "hi" {
                let config = ctx.config.load::<GreeterConfig>()?;
                let text = config.template.replace("{user}", &message.user_id.to_string());
                event.reply(Message::from_text(text)).await?;
            }
        }
        Ok(())
    }
}
```

`Plugin` trait 方法：`info()`、`on_load()`、`on_enable()`、`on_event(ctx, event_ctx)`、`on_disable()`、`on_unload()`（除 `info()` 外均为 `async`，`&self`）。

`PluginContext` 字段与方法：

| 成员 | 说明 |
| --- | --- |
| `bot` | `Bot` 门面 |
| `state` | 插件间共享的 `StateMap`（`set` / `get::<T>` / `remove`） |
| `config` | 进程内 `ConfigApi`（见下表） |
| `data` | 进程内 `DataApi`（见下表） |
| `plugin_count` | 当前已启用的插件数量 |

进程内 `ctx.config`（`xybot::plugin::ConfigApi`）：

| 方法 | 说明 |
| --- | --- |
| `path() -> &Path` / `dir() -> Option<&Path>` / `exists() -> bool` / `raw() -> Option<&toml::Value>` | 配置文件路径、目录、存在性、合并后的原始配置 |
| `load::<T>() -> Result<T>` | 反序列化合并配置为 `T`（空配置返回 `T::default()`） |
| `save(&T).await -> Result<()>` | 序列化为 pretty TOML 并覆盖写入 |
| `save_default(&T).await -> Result<bool>` | 文件不存在时写入默认配置；已存在返回 `false` 不覆盖 |

进程内 `ctx.data`（`xybot::plugin::DataApi`）：

| 方法 | 说明 |
| --- | --- |
| `dir() -> &Path` / `path(name) -> Result<PathBuf>` / `exists(name) -> bool` | 数据目录与文件路径（拒绝路径穿越） |
| `read(name).await` / `write(name, bytes).await` | 异步二进制读写 |
| `read_text(name).await` / `write_text(name, text).await` | 异步文本读写 |
| `read_json::<T>(name).await` / `write_json(name, &T).await` | 异步 JSON 读写 |
| `remove(name).await -> Result<bool>` | 删除数据文件 |

`PluginManager`：`new(bot)`、`with_hook_timeout(d)`、`with_dispatch_timeout(d)`、`with_lock_timeout(d)`、`with_call_timeout(d)`、`with_queue_capacity(n)`、`with_plugin_paths(config_root, data_root)`、`register(plugin)`、`initialize(&PluginsConfig).await`、`dispatch(&EventContext).await`、`subscribe(&EventBus)`、`shutdown().await`、`enabled_names()`、`is_enabled(name)`、`plugins()`。

`Plugin` trait 可覆写 `event_concurrency() -> usize` 指定同一插件事件处理的并发上限（默认 `1`，保持插件内部串行）；`PluginContext` 提供 `call_timeout: Duration` 表示默认宿主 API 调用超时。
