# 架构设计

[返回 README](../README.md)

## 总览

```text
                ┌─────────────────────────────────────────────┐
                │          协议端 (SnowLuma / 兼容实现)         │
                └───────────────────┬─────────────────────────┘
                                    │ 单一 WebSocket（正向或反向）
                     ┌──────────────▼───────────────┐
                     │ transport                     │
                     │  · 正向连接 / 反向监听握手校验   │
                     │  · 重连退避 · 心跳 · 空闲检测    │
                     │  · 下行分流: echo→回执, 无echo→事件 │
                     └───────┬───────────────┬───────┘
                             │               │
                 ┌───────────▼──────┐  ┌─────▼──────────────┐
                 │ api               │  │ event pump         │
                 │ echo关联 / 超时 /  │  │ JSON → EventEnvelope│
                 │ 并发闸门 / 流式    │  └─────┬──────────────┘
                 └───────────┬──────┘        │
                             │          ┌────▼────────────────────┐
                 ┌───────────▼──────┐   │ EventBus                 │
                 │ bot (门面)         │   │ 中间件→等待者→类型化→种类  │
                 │ Message 构造器 DSL │   │ →通配→插件管理器→命令      │
                 └───────────────────┘   └─────────────────────────┘
```

## 模块一览

| 模块 | 职责 |
| --- | --- |
| `transport` | WebSocket 生命周期：正向连接、反向监听与握手校验（路径 / `X-Self-ID` / `X-Client-Role` / 令牌 / 单会话互斥）、指数退避重连、Ping/Pong 心跳、接收空闲超时、下行帧分流 |
| `api` | `Api`：`echo` 分配与等待槽、超时、并发闸门、类型化动作执行、流式响应读取器 `ResponseStream`、`StreamOptions` |
| `onebot::message` | 消息段 `Segment`、合并转发 `ForwardMessage`/`ForwardNode`、CQ 编解码（单次实体解码、安全转义、结构化数据拒绝） |
| `onebot::action` | 72 个类型化动作与 `ApiAction` trait、`Action` 原始动作构造器 |
| `onebot::response` | 响应信封解析：区分 `InvalidResponse` / `ApiFailed` / `ApiAccepted`，保留 provider 元数据 |
| `onebot::model` | 动作响应与事件共用模型：`Sender`、`GroupInfo`、`GroupMemberInfo`、`FriendInfo`、`MessageInfo`、`ForwardMessageInfo` 等 |
| `event::types` | 事件载荷结构体、`Event` 枚举、`EventKind`、`EventPayload`、`EventEnvelope` |
| `event` | `EventBus`（订阅 / 中间件 / 命令 / 等待）、`EventContext`、`CommandMatch`、`EventPump` |
| `message` | 用户侧 `Message` DSL 与 `MessageFormat`（`Segments` 默认 / `Cq`） |
| `bot` | `Bot` 门面：发送、查询、群管理、请求处理、文件、历史记录等类型化封装 |
| `plugin` | `Plugin` trait（进程内扩展）、`PluginManager`、`PluginContext`、`StateMap`；管理插件配置/数据目录与钩子超时 |
| `external` | 外部插件 ABI（`HostBridge` / `PluginVtable`）、目录扫描加载（`libloading`）、插件侧 SDK（`ExternalPlugin` / `PluginApi` / `export_plugin!`） |
| `snowluma` | 官方 SDK 动作名目录（生成）与文件流上传/下载辅助 |
| `setup` | 首次运行交互引导与配置模板写入 |
| `config` | 配置结构、加载/保存/校验、地址规范化 |
| `logging` | `tracing` 初始化（`XYBOT_LOG` 覆盖） |
| `error` | 统一错误类型 `Error` |
| `app` | `App` / `AppBuilder`：组装各层并管理生命周期 |

## 事件数据流

1. `transport` 从 WebSocket 读取文本帧（最大 `max_message_bytes`），解析 JSON：
   - 含 `echo` 键：视为 API 回执，按 `echo` 查等待表；单次调用唤醒 `oneshot`，流式调用向队列投递帧并判断终止帧
   - 不含 `echo` 键：视为事件，投递到有界事件队列（`events.queue_capacity`），队列满则丢弃并计数
2. `EventPump` 从事件队列接收原始 `Value`，通过 `EventEnvelope::from_value` 解析为强类型 `Event`（未知事件进入 `Event::Other`）；默认丢弃 `Heartbeat`（除非 `events.heartbeats = true`）；受 `events.max_concurrent` 信号量约束，每个事件并发执行 `bus.dispatch`
3. `EventBus::dispatch` 单事件内顺序执行：
   1. 中间件链（`MiddlewareControl::Continue` / `Stop`，或 `ctx.stop_propagation()`）
   2. 事件等待者（`bus.wait_for` 注册的谓词，同步匹配后唤醒）
   3. 类型化处理器（`bus.on::<P>`，按事件载荷匹配）
   4. 种类处理器（`bus.on_kind`）
   5. 通配处理器（`bus.on_any`；插件管理器通过它扇出给已启用插件）
   6. 命令匹配（仅消息事件：`bus.command` / `bus.command_with`）
4. 每个处理器受 `events.handler_timeout_ms` 超时保护，错误仅记录日志，不中断其它处理器

## 动作调用数据流

1. `Api::call_response(action)` 检查连接状态并获取并发许可
2. 为动作分配 UUID `echo`，先写入等待表再投递到发送通道（避免回执早于注册）
3. `transport` 发送会话把 JSON 写入 WebSocket（带 `write_timeout_ms`）
4. 下行分流把带相同 `echo` 的回执送回等待槽，`ApiResponse::parse` 校验信封后按 `is_ok` / `is_accepted` 给出结果
5. 超时时移除等待槽并返回 `Error::ApiTimeout`；断连时所有等待槽收到 `Error::Connection`
6. `Api::execute::<A: ApiAction>` 在 `call_response` 之后调用 `A::decode` 将 `data` 解析为动作对应的响应类型

## 流式响应

`Api::request_stream` 为动作注册流式等待槽（有界帧队列 + 溢出标记）：

- 同一 `echo` 持续接收帧，直到终止帧：
  - 动作名为 `upload_file_stream` 时首帧即终止
  - 非成功信封（`status != ok` 或 `retcode != 0`）终止，并由消费端转换为 API 错误
  - `data.type == "response"` 终止；`data.type == "stream"` 继续
- 成功帧必须带顶层 `"stream": "stream-action"` 标记
- 单帧字节数超过 `max_buffer_bytes` 或待消费帧超过 `max_buffered_frames` 时以 `Error::StreamOverflow` 结束
- 丢弃 `ResponseStream` 会移除等待槽，后续迟到帧被忽略

## 连接生命周期

- **正向**：监督任务循环执行 `连接 → 读取/写入会话 → 断开后清理等待槽 → 退避重试`；会话持续超过 `stable_after_ms` 后重置重试计数；`reconnect.enabled = false` 时不重连
- **反向**：启动时绑定 `connection.reverse.bind`；每个 TCP 连接在独立任务中完成握手校验并仅允许一个活动会话；会话结束后继续监听
- **关停顺序**（`App::shutdown`）：停止事件泵并等待在途处理（`events.shutdown_grace_ms`）→ `transport.close()`（取消监督任务、失败所有等待槽）→ 插件 `on_disable` → 插件 `on_unload`

## 并发模型

| 层面 | 机制 |
| --- | --- |
| API 调用 | `api.max_concurrent` 信号量限制并发的非流式调用；每次调用受 `api.timeout_ms` 限制 |
| 事件分发 | 事件泵按 `events.max_concurrent` 并发处理不同事件；同一事件内处理器顺序执行 |
| 处理器 | 每个处理器（含插件 `on_event`）单独超时与错误隔离 |
| 外部插件 | FFI 调用在 `spawn_blocking` 线程中执行；单个插件内部的钩子调用由互斥锁串行化；插件返回值 / panic 被捕获并转换为错误 |
| 状态共享 | 插件间使用 `StateMap`（类型擦除的线程安全表）；插件内部状态自行用锁或 `StateMap` 管理 |

## 错误模型

`crate::Error` 为结构化错误（`thiserror`），主要变体：

| 变体 | 含义 |
| --- | --- |
| `Config(String)` | 配置缺失或非法 |
| `NotConnected` | WebSocket 未连接 |
| `Connection(String)` | 连接失败 / 断开 |
| `ApiFailed { status, retcode, message }` | 协议端返回失败（含 `status` 与 `retcode`） |
| `ApiAccepted { retcode }` | 协议端异步受理（`async` / `retcode = 1`），不代表已完成 |
| `ApiTimeout(echo)` | 等待回执超时 |
| `InvalidResponse(String)` | 信封或数据格式无效 |
| `StreamOverflow` | 流式响应超出缓冲上限 |
| `NotMessage(&str)` / `NotRequest(&str)` | 上下文快捷操作不适用于当前事件类型 |
| `EventTimeout` | 等待事件超时 |
| `EventsLagged(u64)` | 事件订阅落后计数 |
| `Serde` / `Io` / `Plugin` / `Other` | 序列化、IO、插件与兜底错误 |

插件钩子返回 `anyhow::Result<()>`；管理器记录日志并隔离单个插件的失败或超时。
