# 事件

[返回 README](../README.md) · [架构](architecture.md) · [消息构造](messaging.md) · [外部插件](plugins.md)

## 事件种类 `EventKind`

`EventKind` 用于精确过滤与日志；`Event::kind()` 返回当前事件对应的种类。

| `EventKind` | 来源 | 说明 |
| --- | --- | --- |
| `PrivateMessage` | `post_type=message`, `message_type=private` | 收到的私聊消息 |
| `GroupMessage` | `post_type=message`, `message_type=group` | 收到的群聊消息 |
| `PrivateMessageSent` | `post_type=message_sent`, `message_type=private` | 协议端上报的已发送私聊消息 |
| `GroupMessageSent` | `post_type=message_sent`, `message_type=group` | 协议端上报的已发送群聊消息 |
| `FriendRequest` | `post_type=request`, `request_type=friend` | 好友请求 |
| `GroupRequest` | `post_type=request`, `request_type=group` | 加群请求 / 邀请 |
| `GroupIncrease` | `notice_type=group_increase` | 群成员增加 |
| `GroupDecrease` | `notice_type=group_decrease` | 群成员减少 |
| `GroupAdmin` | `notice_type=group_admin` | 群管理员变动 |
| `GroupUpload` | `notice_type=group_upload` | 群文件上传 |
| `GroupBan` | `notice_type=group_ban` | 群禁言 / 解除禁言 |
| `GroupRecall` | `notice_type=group_recall` | 群消息撤回 |
| `FriendRecall` | `notice_type=friend_recall` | 好友消息撤回 |
| `FriendAdd` | `notice_type=friend_add` | 好友添加成功 |
| `Poke` | `notice_type=notify`, `sub_type=poke/group_poke` | 戳一戳 |
| `LuckyKing` | `notice_type=notify`, `sub_type=lucky_king` | 红包运气王 |
| `GroupHonor` | `notice_type=notify`, `sub_type=honor` | 群荣誉变更 |
| `GroupCard` | `notice_type=group_card` | 群名片变更（扩展） |
| `GroupTitle` | `notice_type=group_title` | 群专属头衔变更（扩展） |
| `Essence` | `notice_type=essence` | 群精华消息变更（扩展） |
| `OfflineFile` | `notice_type=offline_file` | 私聊离线文件（扩展） |
| `BotStatus` | `notice_type=bot_status` | SnowLuma 会话上线 / 下线 |
| `BotOffline` | `notice_type=bot_offline` | SnowLuma KickNT 下线通知 |
| `Lifecycle` | `meta_event_type=lifecycle` | 协议端生命周期（connect / enable / disable） |
| `Heartbeat` | `meta_event_type=heartbeat` | 心跳（默认不进入事件总线，`events.heartbeats = true` 开启） |
| `Other` | 其它 / 未建模 | 保留完整原始帧 |

## 事件模型

### `EventEnvelope`

```rust
pub struct EventEnvelope {
    pub event: Event,
    pub raw: std::sync::Arc<serde_json::Value>,
}
```

- `EventEnvelope::from_value(raw)`：解析已知事件并保留原始 JSON；未建模事件归入 `Event::Other`
- `raw`：协议端下发的完整事件帧（不丢失未知字段）

### `Event` 枚举

载荷均以 `Arc<T>` 共享；`Event::self_id()` 与 `Event::time()` 返回 `Option<i64>`（未知事件可能缺失）。

| 变体 | 载荷类型 | 关键字段 |
| --- | --- | --- |
| `PrivateMessage` | `PrivateMessageEvent` | `time`, `self_id`, `message_id: i64`, `message_seq: Option<i64>`, `user_id`, `sub_type`, `message: Message`, `raw_message`, `sender: Sender`, `font: Option<i64>`, `auto_reply: bool` |
| `GroupMessage` | `GroupMessageEvent` | 同上 + `group_id`, `anonymous: Option<Anonymous>`；方法 `text()`, `segments()`, `is_anonymous()` |
| `PrivateMessageSent` | `PrivateMessageSentEvent` | 同上 + `auto_reply`, `target_id: Option<i64>` |
| `GroupMessageSent` | `GroupMessageSentEvent` | 同上 + `group_id`, `anonymous` |
| `FriendRequest` | `FriendRequestEvent` | `time`, `self_id`, `user_id`, `sub_type: Option<String>`, `comment`, `flag` |
| `GroupRequest` | `GroupRequestEvent` | `time`, `self_id`, `group_id`, `user_id`, `invited_id: Option<i64>`, `sub_type: GroupRequestType`, `comment`, `flag` |
| `GroupMemberChange` | `GroupMemberChangeEvent` | `time`, `self_id`, `group_id`, `user_id`, `operator_id: Option<i64>`, `invitor_id: Option<i64>`, `invitor_status: Option<GroupIdentityStatus>`, `change: MemberChange`, `sub_type`, `reason: Option<String>` |
| `GroupAdminChange` | `GroupAdminChangeEvent` | `time`, `self_id`, `group_id`, `user_id`, `sub_type`, `reason`；`promoted() -> Option<bool>` |
| `GroupUpload` | `GroupUploadEvent` | `time`, `self_id`, `group_id`, `user_id`, `file: FileInfo`, `sub_type` |
| `GroupBan` | `GroupBanEvent` | `time`, `self_id`, `group_id`, `user_id: Option<i64>`（全群禁言为 `None`）, `operator_id`, `duration`, `sub_type`, `reason`；`is_ban()`, `is_whole()` |
| `MessageRecall` | `MessageRecallEvent` | `time`, `self_id`, `group_id: Option<i64>`, `user_id`, `operator_id: Option<i64>`, `message_id: i64`, `scope: RecallScope`, `sub_type`, `reason` |
| `FriendAdd` | `FriendAddEvent` | `time`, `self_id`, `user_id`, `sub_type` |
| `Poke` | `PokeEvent` | `time`, `self_id`, `group_id: Option<i64>`, `user_id`, `target_id`, `sub_type`, `action`, `suffix`；`pokes_me()` |
| `LuckyKing` | `LuckyKingEvent` | `time`, `self_id`, `group_id`, `user_id`（红包发送者）, `target_id`（运气王）, `sub_type` |
| `GroupHonor` | `GroupHonorEvent` | `time`, `self_id`, `group_id`, `user_id`, `sub_type`, `honor_type: HonorType` |
| `GroupCard` | `GroupCardEvent` | `time`, `self_id`, `group_id`, `user_id`, `sub_type`, `card_new`, `card_old` |
| `GroupTitle` | `GroupTitleEvent` | `time`, `self_id`, `group_id`, `user_id`, `sub_type`, `title` |
| `Essence` | `EssenceEvent` | `time`, `self_id`, `group_id`, `message_id`, `sender_id`, `operator_id`, `sub_type` |
| `OfflineFile` | `OfflineFileEvent` | `time`, `self_id`, `user_id`, `sub_type`, `file: OfflineFileInfo { name, size, url }` |
| `BotStatus` | `BotStatusEvent` | `time`, `self_id`, `user_id`, `sub_type: BotStatusSubType::{Online, Offline}` |
| `BotOffline` | `BotOfflineEvent` | `time`, `self_id`, `user_id: Option<i64>`, `sub_type`, `reason`, `title`, `message` |
| `Lifecycle` | `LifecycleEvent` | `time`, `self_id`, `sub_type`（connect / enable / disable） |
| `Heartbeat` | `HeartbeatEvent` | `time`, `self_id`, `interval: Option<i64>`, `status: Option<Value>` |
| `Other` | `OtherEvent` | `time: Option<i64>`, `self_id: Option<i64>`, `post_type`, `raw: Arc<Value>` |

枚举与辅助类型：

- `GroupRequestType::{Apply, Invite, Unknown(String)}`，`as_str()` 返回 `"add"` / `"invite"` / 原始值
- `MemberChange::{Joined, Left}`
- `GroupIdentityStatus::{Known, Unknown}`（SnowLuma 入群邀请人身份状态）
- `RecallScope::{Group, Friend}`
- `BotStatusSubType::{Online, Offline}`
- `EventPayload` trait：每个载荷类型实现 `select(&Event) -> Option<Arc<Self>>`，供 `bus.on::<P>` 使用

## 控制台事件日志

`logging.event_log = true`（默认开启）时，事件进入调度前会以 `info` 级别、target `xybot::event` 输出一行格式化日志：

```text
[群聊][消息] 测试群(123456789) | 测试用户(10001) → 1 (#90001)
[群聊][事件] 测试群(123456789) 成员 10001 的消息 90001 被 10001 撤回
[好友][消息] 好友(30003) → 在吗 (#90002)
[好友][事件] 成员 好友(30003) 撤回消息 (#90002)
[好友][事件] 新增好友 好友(30003)
[群聊][请求] 测试群(123456789) 申请人 测试用户(10002) 类型: add 验证信息: 求通过
[好友][请求] 申请人 测试用户(10002) 验证信息: 你好
[系统][生命周期] 测试机器人(20002) connect
[系统][状态] 测试机器人(20002) 上线
[系统][其它] post_type=...
```

标签规则：

| 标签 | 覆盖事件 |
| --- | --- |
| `[群聊][消息]` | 群聊消息 `GroupMessage` / `GroupMessageSent` |
| `[群聊][事件]` | 群成员增减、管理员、群文件、禁言、撤回、戳一戳、运气王、荣誉、名片、头衔、精华消息 |
| `[群聊][请求]` | 加群 / 邀请请求 `GroupRequest` |
| `[好友][消息]` | 私聊消息 `PrivateMessage` / `PrivateMessageSent` |
| `[好友][事件]` | 好友撤回、戳一戳、离线文件、好友添加 |
| `[好友][请求]` | 好友请求 `FriendRequest` |
| `[系统][生命周期]` | 协议端生命周期 `Lifecycle` |
| `[系统][状态]` | 账号上下线 `BotStatus` / `BotOffline` |
| `[系统][心跳]` | 心跳 `Heartbeat`（仅 `events.heartbeats = true` 时输出，且为 `debug` 级别） |
| `[系统][其它]` | 未建模事件 `Other`，附带原始帧摘要 |

名字解析规则：

- 群消息与私聊消息直接使用事件自带的 `sender` 名片/昵称，格式为 `{昵称(QQ)} → {消息内容} (#{消息ID})`。
- 群名优先取事件帧自带的 `group_name` 字段，否则在首次遇到该群时调用 `get_group_info` 查询并缓存（2 秒超时）；查询失败时回退为 `群(群号)`。
- 加好友、好友请求、入群/退群、禁言、撤回、戳一戳等事件没有自带昵称，会按 QQ 号调用 `get_stranger_info` 查询昵称并缓存（2 秒超时），失败时回退为纯 QQ 号。
- 上线、下线、生命周期、心跳以及机器人自己发送的消息会调用 `get_login_info` 查询机器人昵称并缓存（2 秒超时），失败时回退为 `账号 账号QQ`。
- 群管理变更等事件保留操作者、原因等字段；`group_increase` 事件的 `operator_id` 按 OneBot 语义标记为 `管理员`（同意入群/邀请入群），主动退群时不再重复输出与成员相同的操作者。

消息内容会按段渲染为可读文本：文本原样输出，`at` 渲染为 `@QQ`/`@全体成员`，图片、语音、视频、表情、回复、合并转发等渲染为 `[图片]`、`[语音]`、`[表情:id]`、`[回复:id]`、`[合并转发]` 等标记，JSON/XML 卡片尝试提取标题显示为 `[卡片:标题]`；换行转义为 `\n`，单行最长 1000 字符，超出会截断并追加 `…`。事件日志在事件进入调度前打印，不受中间件 `stop_propagation` 影响；不想看到日志时把 `logging.event_log` 设为 `false`，也可用 `XYBOT_LOG` 调整 `tracing` 过滤级别（日志 target 为 `xybot::event`）。

## 注册事件处理器

`EventBus` 由 `App` 创建（`app.bus()` 可取得），也可以在装配前通过 `App::builder()` 注册。

### 类型化订阅 `bus.on::<P>`

```rust
use xybot::event::{GroupMessageEvent, GroupMemberChangeEvent, MemberChange};
use xybot::message::Message;

bus.on::<GroupMessageEvent, _, _>(|ctx, event| async move {
    if event.text().trim() == "ping" {
        ctx.reply(Message::from_text("pong")).await?;
    }
    Ok(())
});

bus.on::<GroupMemberChangeEvent, _, _>(|ctx, event| async move {
    if event.change == MemberChange::Joined && event.group_id == 123456 {
        ctx.bot
            .send_group_message(event.group_id, Message::new().mention(event.user_id).text(" 欢迎！"))
            .await?;
    }
    Ok(())
});
```

处理器签名：`Fn(EventContext, Arc<P>) -> Future<Output = crate::Result<()>> + Send + Sync + 'static`。

### 按种类订阅 `bus.on_kind`

```rust
use xybot::event::{Event, EventKind};

bus.on_kind(EventKind::Lifecycle, |_ctx, envelope| async move {
    if let Event::Lifecycle(lifecycle) = &envelope.event {
        tracing::info!(self_id = lifecycle.self_id, sub_type = %lifecycle.sub_type, "生命周期事件");
    }
    Ok(())
});
```

### 通配订阅 `bus.on_any`

```rust
bus.on_any(|ctx, envelope| async move {
    tracing::debug!(kind = ?envelope.event.kind(), raw = %ctx.raw(), "收到事件");
    Ok(())
});
```

### 通过 `AppBuilder` 声明式注册

```rust
use xybot::app::App;
use xybot::event::GroupMessageEvent;
use xybot::message::Message;

App::builder()
    .on::<GroupMessageEvent, _, _>(|ctx, event| async move {
        if event.text().trim() == "ping" {
            ctx.reply(Message::from_text("pong")).await?;
        }
        Ok(())
    })
    .run()
    .await?;
```

`AppBuilder` 还提供 `.setup(|bus, bot| { ... })` 以便取得总线与 `Bot` 做任意注册。

## 中间件

中间件在等待者与所有处理器之前按注册顺序执行；返回 `MiddlewareControl::Stop` 或调用 `ctx.stop_propagation()` 会终止本次事件后续的所有分发（等待者也不会收到）。

```rust
use xybot::event::MiddlewareControl;

bus.use_middleware(|ctx, envelope| async move {
    if let Some(group_id) = match &envelope.event {
        xybot::Event::GroupMessage(message) => Some(message.group_id),
        _ => None,
    } {
        if blacklisted(group_id) {
            return Ok(MiddlewareControl::Stop);
        }
    }
    Ok(MiddlewareControl::Continue)
});
```

中间件执行出错时记录错误并终止本次分发。

## 命令匹配

```rust
use xybot::event::CommandOptions;

bus.command("echo", |ctx, matched| async move {
    ctx.quote(xybot::message::Message::from_text(matched.rest)).await?;
    Ok(())
});

bus.command_with(
    "状态",
    CommandOptions { prefixes: vec!["!".into()], case_sensitive: true, trim: true },
    |_ctx, _matched| async move { Ok(()) },
);
```

`CommandOptions`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `prefixes` | `["/"]` | 允许的前缀列表；空字符串表示无前缀；辅助构造 `no_prefix()`、`with_prefix(prefix)` |
| `trim` | `true` | 匹配前是否去除原始消息首尾空白 |
| `case_sensitive` | `false` | 命令名是否区分大小写 |

匹配规则（`match_command(raw, command, options)`）：

1. 默认对 `raw_message` 去首尾空白
2. 依次尝试每个前缀；去掉前缀并跳过后续空白得到剩余文本 `text`
3. `text` 以空白分词，首个词为命令名，与 `command` 比较（默认忽略大小写）
4. 命中的 `CommandMatch { command, text, args, rest, prefix }` 交给处理器；`rest` 为命令名之后的文本（去首尾空白），`args` 为其空白分词

命令只匹配消息事件（`PrivateMessage`、`GroupMessage`、`PrivateMessageSent`、`GroupMessageSent`），使用事件的 `raw_message`。

## 事件等待

`bus.wait_for(predicate)` **调用时立即注册**并返回 `EventWaiter`（实现 `Future`），应在触发动作之前创建：

```rust
use std::time::Duration;

let waiter = bus.wait_for(|envelope| {
    matches!(envelope.event.kind(), xybot::EventKind::GroupMessage)
});
let _ = bot.send_group_text(123456, "ping").await;

let envelope = waiter.wait_timeout(Duration::from_secs(10)).await?;
```

- 等待者只观察经过中间件后的事件；被中间件停止的事件不会触发等待者
- 同一个事件可以同时唤醒多个等待者
- 丢弃 `EventWaiter` 会取消等待；不重放历史事件，也不跨重连保持
- `wait_timeout` 超时返回 `Error::EventTimeout`

## `EventContext`

处理器与中间件收到的上下文（`Clone`）：

| 方法 | 说明 |
| --- | --- |
| `bot() -> &Bot` | Bot 门面 |
| `envelope() -> &Arc<EventEnvelope>` | 完整事件信封 |
| `event() -> &Event` | 类型化事件 |
| `raw() -> &Value` | 原始 JSON 帧 |
| `reply(message) -> Result<i64>` | 按群聊/私聊自动路由回复；非消息事件返回 `Error::NotMessage("reply")` |
| `quote(message) -> Result<i64>` | 引用当前消息回复；校验消息 ID（有符号 32 位非零）并拒绝消息体已含 `reply` 段 |
| `approve() -> Result<()>` | 同意好友请求或加群请求/邀请；非请求事件返回 `Error::NotRequest("approve")` |
| `reject() -> Result<()>` / `reject_with_reason(reason)` | 拒绝当前请求 |
| `quick_operation(operation) -> Result<()>` | 调用 `.handle_quick_operation`，`context` 为当前原始事件对象 |
| `stop_propagation()` / `is_stopped()` | 停止本次事件的后续分发 |

## 事件泵与并发

- `EventPump` 从 `transport` 的事件队列读取原始帧，解析为 `EventEnvelope` 后按 `events.max_concurrent` 并发执行 `EventBus::dispatch`
- 默认丢弃 `Heartbeat` 事件；设置 `events.heartbeats = true` 可让心跳进入总线
- 单个处理器超过 `events.handler_timeout_ms` 会被取消并记录错误
- 关停时 `EventPump::shutdown(shutdown_grace_ms)` 停止接收新事件并等待在途处理完成
- 事件队列满时新事件被丢弃，丢弃数量通过 `api.transport().dropped_events()` 查看
