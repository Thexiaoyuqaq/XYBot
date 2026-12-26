# SnowLuma 集成

[返回 README](../README.md) · [API 与 Bot 门面](api.md) · [外部插件](plugins.md)

本框架以 SnowLuma 官方 TypeScript SDK（`@snowluma/sdk`，版本 **2.4.2**）作为协议行为参考，在其之上提供类型化 Rust 接口，同时保持与通用 OneBot v11 协议端兼容。

## 与官方 SDK 的对应关系

| SnowLuma SDK（TS） | xybot（Rust） |
| --- | --- |
| `new SnowLumaWebSocketClient({ url, accessToken, reconnect })` | 配置 `connection.mode = "forward"`、`connection.url`、`connection.access_token` |
| `bot.connect()` / 自动重连 | `transport` 正向监督任务（退避重连、心跳） |
| `bot.onEvent / onMessage / onGroupMessage / onNotice / onRequest` | `bus.on::<GroupMessageEvent, _, _>(..)` 等类型化订阅，或 `bus.on_kind` / `bus.on_any` |
| `bot.use(middleware)` | `bus.use_middleware(..)`；`MiddlewareControl::{Continue, Stop}` 对应短路 |
| `bot.command(name, handler)` | `bus.command(name, handler)` / `bus.command_with(name, options, handler)` |
| `ctx.reply / quote / approve / reject / quickOperation / stopPropagation` | `EventContext` 同名方法；外部插件使用 `PluginApi::reply/quote/approve/reject` |
| `bot.waitForEvent(predicate)` | `bus.wait_for(predicate)`（调用即注册的 `EventWaiter`） |
| `bot.request / raw / rawResponse` | `api.call_response / call / call_as / execute`；`bot.call_custom` |
| `echo` 关联响应 + `stream-action` 多帧 | `transport` 下行分流 + `api.request_stream` |
| `uploadFileStream / downloadFileStream` | `snowluma::files::{upload, upload_file, download, download_file}` |
| `createReverseWebSocketServer` | `connection.mode = "reverse"` 监听并校验握手 |
| `SNOWLUMA_ACTIONS` 常量 | `snowluma::catalog`（由脚本生成并校验） |
| 仅 `status=ok, retcode=0` 成功；`async` 单独语义 | `ApiResponse::is_ok / is_accepted`、`Error::ApiFailed / ApiAccepted / InvalidResponse` |
| 签名消息 ID（有符号 i32，负值有效） | 消息 ID 使用 `i64` 保留符号；`Message::quoted` 按 SnowLuma 规则校验 |
| `quoteMessage`（拒绝重复引用） | `Message::quoted(id)`，引用段置于消息首部 |
| `face(id, { resultId })` | `Message::face_with(id, FaceOptions { large, result_id })` |
| 自定义合并转发节点 `user_id` / `nickname` | `ForwardMessage::to_snowluma_json()`；`Bot` 转发方法自动使用 |
| `get_forward_msg` 的 `id`（资源 ID）与 `message_id` 两种入参 | `GetForwardMsg { id }` 与 `GetForwardMsgByMessageId { message_id }` |
| 群请求 `sub_type`（`add` / `invite`） | 动作 `SetGroupAddRequest { sub_type }`（新版）与 `SetGroupAddRequestByType { type }`（旧版） |
| 事件 `message_sent`、`auto_reply`、`bot_status`、`bot_offline`、入群邀请人身份 | 对应事件变体与字段，见 [事件](events.md) |

## 反向 WebSocket

协议端主动连接到本框架（`connection.mode = "reverse"`）：

```toml
[connection]
mode = "reverse"
access_token = "same-token"

[connection.reverse]
bind = "127.0.0.1:3002"
path = "/onebot/v11/ws"
# self_id = 10001
```

SnowLuma 侧 `networks.wsClients` 示例：

```json
{
  "name": "xybot",
  "url": "ws://127.0.0.1:3002/onebot/v11/ws",
  "accessToken": "same-token",
  "role": "Universal",
  "messageFormat": "array",
  "reportSelfMessage": false
}
```

握手校验规则：

- 路径必须与 `connection.reverse.path` 完全一致（不匹配返回 404）
- 头 `X-Self-ID` 必填且为正整数；配置 `self_id` 白名单时不一致返回 403
- 头 `X-Client-Role` 必须为 `Universal`（不区分大小写）；`Api` / `API` / `Event` 等拆分角色返回 400（本框架单连接同时承载事件与动作）
- 配置令牌时接受 `Authorization: Bearer <token>` 或查询参数 `?access_token=<token>`，不匹配返回 401
- 已存在活动会话时新连接返回 409；会话结束后继续等待下一次拨入

## 动作目录 `snowluma::catalog`

由 `tools/generate_snowluma.mjs` 从官方 SDK 的 `package.json`、`src/actions.ts`、`src/types/actions.ts`、`src/types/streaming.ts` 生成，包含 SDK 2.4.2 的全部 **230** 个动作名（含别名，如 `.handle_quick_operation`、`_send_group_notice`、`send_foward_msg` 等）与 **5** 个流式动作名。

```rust
use xybot::snowluma::catalog::{
    ACTION_CATALOG, SDK_VERSION, SNOWLUMA_ACTIONS, SNOWLUMA_STREAM_ACTIONS,
    action_descriptor, is_snowluma_action, is_snowluma_stream_action,
};

assert!(is_snowluma_action("send_group_msg"));
assert!(is_snowluma_stream_action("download_file_stream"));
assert_eq!(action_descriptor("get_group_info").unwrap().streaming, false);
```

- 目录仅用于本地动作发现（精确区分大小写、含 `.`/`_` 前缀别名），不代表已连接协议端实际支持
- 流式动作：`download_file_stream`、`download_file_image_stream`、`download_file_record_stream`、`test_download_stream`、`upload_file_stream`
- 重新生成与校验：

```bash
node tools/generate_snowluma.mjs           # 重新生成 src/snowluma/catalog.rs
node tools/generate_snowluma.mjs --check   # 校验目录与 SDK 同步（不一致时退出码非 0）
```

未包含在类型化动作中的协议端扩展，通过 `Bot::call_custom(action, params)`、`api.call(Action::custom(action, params))` 或插件侧 `PluginApi::call_raw` 调用。

## 文件流辅助 `snowluma::files`

共享 WebSocket 上的增量文件上传与下载（基于 `api.request_stream` 的多帧响应），并提供分块确认、帧序与大小校验。

### 上传

```rust
use xybot::snowluma::files::{UploadOptions, upload, upload_file};

let complete = upload_file(bot.raw(), "./photo.png", UploadOptions {
    filename: Some("photo.png".into()),
    ..Default::default()
}).await?;
println!("{} bytes -> {}", complete.file_size, complete.file_path);
```

| 成员 | 说明 |
| --- | --- |
| `upload(api, source: impl AsyncRead + Unpin, declared_size: u64, options) -> Result<UploadComplete>` | 逐块读取并等待每个块 ACK 后再读下一块；必须精确读取 `declared_size` 字节（末尾多出字节会报错） |
| `upload_file(api, path, options) -> Result<UploadComplete>` | 打开本地常规文件，自动推断大小与文件名（`options.filename` 优先） |
| `UploadOptions::chunk_size` | 每块解码后字节数，1–1048576，默认 64 KiB |
| `UploadOptions::stream_id` | 1–128 位 ASCII 字母/数字/`_`/`-`；缺省随机 UUID |
| `UploadOptions::filename` | 服务端保存的文件名 |
| `UploadOptions::expected_sha256` | 64 位十六进制摘要；服务端校验，补全结果也会与之比对 |
| `UploadOptions::file_retention` | 服务端保留毫秒数；`0` 表示不过期 |
| `UploadOptions::stream_options` | 每块与完成请求的 `StreamOptions` |
| `UploadComplete` | `stream_id`、`received_chunks`、`total_chunks`、`file_path`（服务端路径）、`file_name`、`file_size`、`sha256` |

每个上传请求只产生一个确认帧（`data.type` 为 `stream` 的 `chunk_received` 或 `response` 的 `file_complete`）；完成请求单独发送。丢弃 future 会停止继续发送请求，已发送的完成请求可能仍然生效；失败或取消的分块上传由服务端过期。

### 下载

```rust
use xybot::snowluma::files::{Download, DownloadKind, download_file};

let done = download_file(
    bot.raw(),
    Download::file("<server file path>").with_kind(DownloadKind::Image).with_chunk_size(64 * 1024),
    "./downloaded.png",
    Default::default(),
).await?;
println!("{} bytes in {} chunks", done.total_bytes, done.total_chunks);
```

| 成员 | 说明 |
| --- | --- |
| `download(api, request, target: impl AsyncWrite + Unpin, options) -> Result<DownloadComplete>` | 写入异步 writer，完成后 flush |
| `download_file(api, request, path, options) -> Result<DownloadComplete>` | 目标路径已存在时报错；失败或中断可能留下部分文件 |
| `Download::file(path)` / `Download::file_id(id)` | 服务端文件定位（至少提供一个） |
| `Download::with_kind(DownloadKind)` | `File`（`download_file_stream`，默认）/ `Image`（`download_file_image_stream`）/ `Record`（`download_file_record_stream`） |
| `Download::with_chunk_size(usize)` | 期望的分块大小 |
| `DownloadInfo` | 首帧 `file_info`：`file_name`、`file_size`（0 可能表示未知）、`chunk_size` |
| `DownloadComplete` | `info`、`total_chunks`、`total_bytes`、`message` |

校验规则：首帧必须是 `stream` / `file_info` 且 `chunk_size > 0`；分块必须是连续 `index`、合法规范 base64、解码长度等于 `size`、`base64_size` 等于源串长度、`progress` 在 `[0,100]`；最终 `response` / `file_complete` 的 `file_name`、`total_chunks`、`total_bytes` 必须与已接收数据一致；`file_size != 0` 时总字节必须相等。任何缺失元数据、乱序、截断或失败信封都返回错误。

## 其它协议细节

- 出站消息优先使用 `message_format = "segments"`（JSON 段数组），支持 SnowLuma 结构化扩展；`cq` 模式对无法表达的结构化内容返回错误
- `get_record` 参数为 `file`（与 SnowLuma 一致）；`get_group_info` / `get_group_member_info` / `get_group_list` 等支持 `no_cache`
- 群文件上传 `UploadGroupFile` 兼容 `folder`（旧版目录标识）与 `folder_id`
- 事件 `message_sent`（自身发送的消息）与常规 `message` 事件分开建模，不会被普通消息处理器误匹配
- 反向/正向连接均支持 `access_token`；正向可选查询参数或 `Authorization: Bearer` 头
