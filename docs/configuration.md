# 配置参考

[返回 README](../README.md) · [快速开始](getting-started.md)

配置文件为 TOML，默认路径 `config/Bot/xybot.toml`（可用 `--config` 或 `XYBOT_CONFIG` 覆盖）。所有字段都有默认值，缺失字段自动使用默认值；未知字段会被拒绝。

## 完整模板

模板位于 `config/Bot/xybot.example.toml`，`xybot init --template` 会将其写入目标路径：

```toml
[connection]
mode = "forward"
url = "ws://127.0.0.1:3001/"
token_location = "query"
message_format = "segments"
connect_timeout_ms = 10000
write_timeout_ms = 10000
heartbeat_interval_ms = 15000
idle_timeout_ms = 45000
max_message_bytes = 16777216

[connection.reverse]
bind = "127.0.0.1:3002"
path = "/onebot/v11/ws"

[connection.reconnect]
enabled = true
max_attempts = 0
initial_delay_ms = 1000
max_delay_ms = 30000
stable_after_ms = 10000

[api]
timeout_ms = 30000
max_concurrent = 32

[events]
queue_capacity = 128
max_frame_bytes = 262144
max_concurrent = 16
handler_timeout_ms = 30000
shutdown_grace_ms = 5000
heartbeats = false

[logging]
level = "info"
pretty = false

[plugins]
directory = "plugins"
config_root = "config"
data_root = "data"
enable_all = true
enabled = []
disabled = []
hook_timeout_ms = 10000
```

## `[connection]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `mode` | `"forward"` \| `"reverse"` | `"forward"` | 正向主动连接，或反向监听等待协议端拨入 |
| `url` | 字符串 | `"ws://127.0.0.1:3001/"` | 正向模式的协议端地址；必须为 `ws://` 或 `wss://`，不能包含用户信息或片段 |
| `access_token` | 字符串（可缺省） | 无 | 访问令牌；可用 `XYBOT_ACCESS_TOKEN` 覆盖 |
| `token_location` | `"query"` \| `"bearer"` | `"query"` | 正向模式下令牌的传递方式：URL 查询参数 `access_token` 或 `Authorization: Bearer` 头 |
| `message_format` | `"segments"` \| `"cq"` | `"segments"` | 出站消息编码格式 |
| `connect_timeout_ms` | 整数 | `10000` | 连接超时（正向握手 / 反向握手等待） |
| `write_timeout_ms` | 整数 | `10000` | WebSocket 单次写入超时 |
| `heartbeat_interval_ms` | 整数 | `15000` | 主动发送 WS Ping 的间隔；`0` 关闭 |
| `idle_timeout_ms` | 整数 | `45000` | 接收空闲超时，超过则断开并重连；`0` 关闭 |
| `max_message_bytes` | 整数 | `16777216` | 单条 WebSocket 消息最大字节数（1 KiB–1 GiB） |

### `[connection.reverse]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `bind` | `host:port` | `"127.0.0.1:3002"` | 反向监听地址 |
| `path` | 字符串 | `"/onebot/v11/ws"` | 期望的 WebSocket 路径，必须以 `/` 开头且不含空白、`?`、`#` |
| `self_id` | 整数（可缺省） | 无 | 账号白名单；设置后只接受 `X-Self-ID` 等于该值的连接，必须为正整数 |

反向握手要求：

- 头 `X-Self-ID`（必填，正整数）与 `X-Client-Role: Universal`（必填；单连接仅支持 `Universal`，`Api`/`Event` 角色会被拒绝）
- 配置了令牌时，接受 `Authorization: Bearer <token>` 或 URL 查询参数 `?access_token=<token>`（常量时间比较）
- 同一时间仅允许一个活动会话，重复连接返回 HTTP 409
- 路径不匹配返回 404；缺少或非法身份 / 角色 / 令牌分别返回 400 / 401

### `[connection.reconnect]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `enabled` | 布尔 | `true` | 是否在断开后自动重连 |
| `max_attempts` | 整数 | `0` | 最大重试次数；`0` 表示无限重试 |
| `initial_delay_ms` | 整数 | `1000` | 首次重试延迟 |
| `max_delay_ms` | 整数 | `30000` | 重试延迟上限（指数退避） |
| `stable_after_ms` | 整数 | `10000` | 会话持续超过该时长后重置重试计数 |

## `[api]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `timeout_ms` | 整数 | `30000` | 单次 API 调用等待回执的超时 |
| `max_concurrent` | 整数 | `32` | 同时在途的非流式 API 调用上限（1–4096） |

## `[events]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `queue_capacity` | 整数 | `128` | 事件队列容量（1–65536）；队列满时丢弃并计数告警，可通过 `transport().dropped_events()` 查询 |
| `max_frame_bytes` | 整数 | `262144` | 事件帧大小上限（1–`connection.max_message_bytes`） |
| `max_concurrent` | 整数 | `16` | 同时在途的事件分发任务数（1–4096） |
| `handler_timeout_ms` | 整数 | `30000` | 单个事件处理器超时 |
| `shutdown_grace_ms` | 整数 | `5000` | 关停时等待在途事件处理的宽限时间 |
| `heartbeats` | 布尔 | `false` | 是否把心跳事件分发给总线 |

## `[logging]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `level` | 字符串 | `"info"` | `tracing` 过滤级别；可被 `XYBOT_LOG` 覆盖 |
| `pretty` | 布尔 | `false` | 是否使用 `tracing-subscriber` 的 pretty 格式 |
| `event_log` | 布尔 | `true` | 是否在控制台打印格式化事件日志（`[群聊][消息]`、`[群聊][事件]`、`[好友][消息]` 等），级别为 info（心跳为 debug），target 为 `xybot::event` |

## `[plugins]`

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `directory` | 路径 | `"plugins"` | 外部插件动态库目录（相对运行目录） |
| `config_root` | 路径 | `"config"` | 插件配置根目录；插件配置位于 `<config_root>/<plugin_name>/config.toml` |
| `data_root` | 路径 | `"data"` | 插件数据根目录；插件数据位于 `<data_root>/<plugin_name>/` |
| `enable_all` | 布尔 | `true` | 为 `true` 时启用除 `disabled` 外的全部插件；为 `false` 时仅启用 `enabled` 中的插件 |
| `enabled` | 字符串数组 | `[]` | 显式启用的插件名 |
| `disabled` | 字符串数组 | `[]` | 显式禁用的插件名（优先级高于 `enabled` 与 `enable_all`） |
| `hook_timeout_ms` | 整数 | `10000` | 每个插件钩子（含单次 `on_event`）的超时 |
| `dispatch_timeout_ms` | 整数 | `25000` | 单次事件分发的总时间预算；超过预算后尚未开始执行的事件任务会被跳过 |
| `lock_timeout_ms` | 整数 | `2000` | 宿主等待外部插件串行锁的超时，避免被阻塞的旧调用长期占锁 |
| `call_timeout_ms` | 整数 | `8000` | 插件调用宿主 OneBot API 的默认超时（可被单次调用更小的超时覆盖） |
| `queue_capacity` | 整数 | `64` | 每个插件事件队列容量（1～65536）；队列已满时丢弃新事件并记录 WARN |
| `settings` | 表 | `{}` | 按插件名分组的覆盖配置：`[plugins.settings.<插件名>]`，覆盖该插件 `config.toml` 中的同名键 |

## 校验规则

`Config::validate()` 在加载时执行以下检查，失败会返回 `Error::Config`：

- 正向 `url` 必须是合法的 `ws://` / `wss://` 地址
- 反向路径必须以 `/` 开头且不含空白、`?`、`#`；`self_id` 必须大于 0；绑定非回环地址时必须配置访问令牌
- `reconnect.initial_delay_ms > 0` 且 `initial_delay_ms <= max_delay_ms`
- `connection.max_message_bytes` 在 1 KiB 到 1 GiB 之间
- `api.max_concurrent`、`events.queue_capacity`、`events.max_concurrent`、`events.max_frame_bytes` 在允许范围内
- `connection.connect_timeout_ms`、`connection.write_timeout_ms`、`api.timeout_ms`、`events.handler_timeout_ms`、`plugins.hook_timeout_ms`、`plugins.dispatch_timeout_ms`、`plugins.lock_timeout_ms`、`plugins.call_timeout_ms` 必须大于 0；`plugins.queue_capacity` 必须在 1～65536 之间

## 配置文件的写入

- `xybot init` / 首次引导：目标已存在时不覆盖；交互引导生成的配置以 `toml::to_string_pretty` 写出
- `Config::save(&self, path)`：覆盖写入当前配置；`Config::write_default(path)`：仅在文件不存在时写入模板
- 配置文件与模板均不含注释
