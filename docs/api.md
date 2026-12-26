# API 与 Bot 门面

[返回 README](../README.md) · [消息构造](messaging.md) · [SnowLuma 集成](snowluma.md)

## API 调用层 `Api`

`Api` 可克隆并共享同一连接与等待表；每层通过 `echo` 关联请求与回执。

| 方法 | 返回 | 说明 |
| --- | --- | --- |
| `Api::bind(config).await` | `(Api, Receiver<Arc<Value>>)` | 依据配置创建传输层与 API 层，返回事件接收端（通常由 `App::assemble` 使用） |
| `transport() -> &Transport` | 连接状态与关闭等 |
| `call_response(action).await` | `Result<ApiResponse>` | 发起调用并返回完整回执信封（保留 `status` / `retcode` / `wording` / `extra` 等元数据） |
| `call(action).await` | `Result<Value>` | 返回 `data`；失败映射为 `Error::ApiFailed` / `ApiAccepted` |
| `call_as::<T>(action).await` | `Result<T>` | 将 `data` 反序列化为 `T` |
| `execute::<A: ApiAction>(action).await` | `Result<A::Output>` | 执行类型化动作：编码参数、调用、按动作解码响应 |
| `call_async(action)` | `Result<()>` | 不等待回执的发送（`echo` 置空，协议端回执被忽略） |
| `request_stream(action, StreamOptions).await` | `Result<ResponseStream>` | 流式调用（SnowLuma 多帧响应） |

`cond` 说明：`call_async` 与 `request_stream` 在未连接时返回 `Error::NotConnected`。

### 原始动作 `Action`

```rust
use serde_json::json;
use xybot::onebot::action::Action;

let response = api.call(Action::custom("get_status", json!({}))).await?;
```

`Action { action, params, echo }` 提供 `new`、`custom`、`to_json` 以及一批原始构造器（如 `Action::group_poke(group_id, user_id)`、`Action::set_group_ban(group_id, user_id, duration)` 等），`echo` 由 `Api` 填充。

### 类型化动作 `ApiAction`

```rust
use xybot::onebot::action::SendGroupMsg;

for action in [
    SendGroupMsg { group_id: 123456, message: xybot::onebot::action::MessagePayload::new("hello", Default::default()) },
] {
    api.execute(action).await?;
}
```

`ApiAction` trait：

```rust
pub trait ApiAction {
    const NAME: &'static str;
    type Output: DeserializeOwned;
    fn params(&self) -> Result<Value>;
    fn decode(response: ApiResponse) -> Result<Self::Output> { response.data_as() }
    fn to_action(&self) -> Result<Action>;
}
```

已提供 72 个类型化动作（标准 OneBot v11 与标注的 SnowLuma / 常见扩展）：

| 类别 | 动作（结构体 → 线上动作名） |
| --- | --- |
| 消息 | `SendPrivateMsg` → `send_private_msg`、`SendGroupMsg` → `send_group_msg`、`SendMsg` → `send_msg`、`DeleteMsg` → `delete_msg`、`GetMsg` → `get_msg`、`GetForwardMsg` → `get_forward_msg`（`id`）、`GetForwardMsgByMessageId` → `get_forward_msg`（`message_id`） |
| 合并转发 | `SendGroupForwardMsg`、`SendPrivateForwardMsg`、`UploadForwardMsg` → `upload_forward_msg`、`SendForwardMsg` → `send_forward_msg`、`GetForwardMsgByMessageId` |
| 戳一戳 / 赞 | `GroupPoke` → `group_poke`、`FriendPoke` → `friend_poke`、`SendLike` → `send_like`、`SendGroupSign` → `send_group_sign` |
| 账号 | `GetLoginInfo`、`GetStatus`、`GetVersionInfo`、`CanSendImage`、`CanSendRecord`、`GetCookies`、`GetCsrfToken`、`GetCredentials`、`SetRestart`、`CleanCache` |
| 好友 | `GetFriendList`、`GetStrangerInfo`、`SetFriendRemark`、`DeleteFriend`、`SetFriendAddRequest` |
| 群信息 | `GetGroupList`、`GetGroupInfo`、`GetGroupMemberList`、`GetGroupMemberInfo`、`GetGroupHonorInfo`、`GetGroupShareLink`、`GetGroupSystemMsg` |
| 群管理 | `SetGroupKick`、`SetGroupBan`、`SetGroupAnonymousBan`、`SetGroupWholeBan`、`SetGroupAdmin`、`SetGroupAnonymous`、`SetGroupCard`、`SetGroupName`、`SetGroupLeave`、`SetGroupSpecialTitle` |
| 请求 | `SetFriendAddRequest`、`SetGroupAddRequest`（`sub_type`）、`SetGroupAddRequestByType`（旧版 `type` 字段） |
| 群文件 | `UploadGroupFile`、`UploadPrivateFile`、`GetGroupFileUrl`、`GetPrivateFileUrl`、`GetGroupFileSystemInfo`、`GetGroupRootFiles`、`GetGroupFilesByFolder`、`DeleteGroupFile`、`MoveGroupFile`、`CreateGroupFileFolder`、`DeleteGroupFileFolder`、`RenameGroupFileFolder` |
| 历史 / 已读 | `GetGroupMsgHistory`、`GetFriendMsgHistory`、`MarkMsgAsRead`、`MarkGroupMsgAsRead`、`MarkPrivateMsgAsRead` |
| 媒体 / 精华 | `GetImage`、`GetRecord`、`GetFile`、`GetEssenceMsgList`、`SetEssenceMsg`、`DeleteEssenceMsg` |
| 扩展 | `DownloadFile` → `download_file`、`HandleQuickOperation` → `.handle_quick_operation`、`ReloadEventFilter` → `reload_event_filter` |

未封装的协议端动作可通过 `Action::custom("动作名", params)` 或 `Bot::call_custom` 调用；`snowluma::catalog` 提供官方 SDK 的完整动作名清单。

### 并发与超时

- 非流式调用受 `api.max_concurrent` 信号量限制，单次调用受 `api.timeout_ms` 限制
- 超时后等待槽被移除并返回 `Error::ApiTimeout(echo)`
- 连接断开时所有等待中的调用返回 `Error::Connection`
- `call_async` 与流式调用不占用非流式并发闸门

### 响应解析 `ApiResponse`

```rust
pub struct ApiResponse {
    pub status: ApiStatus,
    pub retcode: i32,
    pub data: Value,
    pub echo: Option<String>,
    pub raw_echo: Option<Value>,
    pub wording: Option<String>,
    pub message: Option<String>,
    pub extra: Map<String, Value>,
}
```

| 方法 | 说明 |
| --- | --- |
| `ApiResponse::parse(&Value)` | 校验并解析信封：`status` 支持字符串（`ok`/`async`/`failed`/未知）与整数（`0`/`1`/其它）；`retcode` 必须为 i32；`data` 缺失时为 `Null` |
| `is_ok()` | `status == Ok` 且 `retcode == 0` |
| `is_accepted()` | `status == Async` 且 `retcode == 1` |
| `into_data()` | 成功返回 `data`；异步受理返回 `Error::ApiAccepted`；未知状态 / 格式错误返回 `Error::InvalidResponse`；其余返回 `Error::ApiFailed` |
| `data_as::<T>()` | `into_data()` 后反序列化 |

`ApiStatus::{Ok, Async, Failed, Unknown(String)}`，实现 `Display`。

### 流式响应

```rust
use xybot::api::StreamOptions;
use xybot::onebot::action::Action;
use serde_json::json;

let mut stream = api
    .request_stream(Action::custom("download_file_stream", json!({"file": "x"})), StreamOptions::default())
    .await?;
while let Some(frame) = stream.next().await {
    let response = frame?;
    println!("{}", response.data);
}
```

`StreamOptions`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `max_buffer_bytes` | 32 MiB | 单帧最大字节数 |
| `max_buffered_frames` | 256 | 待消费帧队列长度上限 |
| `timeout_ms` | `None` | `None` 使用 `api.timeout_ms`；`Some(0)` 禁用超时；`Some(ms)` 自定义 |

`ResponseStream`：`next().await -> Option<Result<ApiResponse>>`（流结束返回 `None`）、`echo()`。流被丢弃时移除等待槽。

终止条件：`upload_file_stream` 首帧即终止；非成功信封终止；`data.type == "response"` 终止。成功帧必须带 `stream: "stream-action"` 且 `data.type` 为 `stream` 或 `response`。溢出返回 `Error::StreamOverflow`。

## 传输层 `Transport`

通过 `bot.raw().transport()` 取得：

| 方法 | 说明 |
| --- | --- |
| `state() -> LinkState` | `Connecting` / `Connected` / `Disconnected` |
| `watch_state() -> watch::Receiver<LinkState>` | 订阅连接状态变化 |
| `is_connected() -> bool` | 当前是否已连接 |
| `dropped_events() -> u64` | 因事件队列满而丢弃的事件数 |
| `close()` | 关闭连接、停止监督任务并失败所有等待槽 |
| `send_unawaited(action)` | 不等待回执的发送 |

## Bot 门面 `Bot`

`Bot { api, message_format }` 可克隆。`Bot::new(api)` 默认段数组格式；`Bot::with_message_format(api, format)` 指定格式；`Bot::raw() -> &Api` 取得底层 API 句柄。多数消息/查询方法返回类型化模型（`onebot::model`），发送消息返回 `i64` 消息 ID。

### 消息

| 方法 | 说明 |
| --- | --- |
| `send_to(Target, message)` | `Target::Group(i64)` / `Target::Private(i64)`；按配置格式编码并以对应发送动作发出 |
| `send_to_with_response(Target, message)` | 同上并返回 `MessageIdOut`（保留回执额外字段） |
| `send_group_message(group_id, message)` / `send_private_message(user_id, message)` | 发送消息，返回 `message_id: i64` |
| `send_message(Target, message)` | 通过 `send_msg` 的 `message_type` 发送 |
| `send_group_text(group_id, text)` / `send_private_text(user_id, text)` | 以 `auto_escape: true` 字面发送纯文本 |
| `send_forward(Target, forward)` / `send_forward_with_preview(Target, forward, ForwardPreview)` | 发送合并转发（SnowLuma 预览扩展） |
| `upload_forward(forward)` | `upload_forward_msg`，返回 `ForwardMessageOut`（含 `res_id`/`forward_id`） |
| `send_forward_message(Target, forward)` | `send_forward_msg`（按 `message_type`），返回 `ForwardMessageOut` |
| `send_group_forward(group_id, &[(i64, &str, Message)])` / `send_private_forward(user_id, ...)` | 由节点元组构造合并转发 |
| `recall_message(message_id)` | 撤回消息 |
| `get_message(message_id)` | 返回 `MessageInfo` |
| `get_forward(id)` / `get_forward_by_message_id(message_id)` | 获取合并转发内容（`ForwardMessageInfo`） |
| `group_poke(group_id, user_id)` / `friend_poke(user_id, target_id)` | 戳一戳 |

### 账号与信息

| 方法 | 说明 |
| --- | --- |
| `get_login_info()` | `LoginInfo` |
| `get_status()` | `StatusInfo { online, good, time, extra }` |
| `get_version_info()` | `VersionInfo` |
| `can_send_image()` / `can_send_record()` | `CapabilityInfo` |
| `get_friend_list()` / `get_friend_list_with_profile(with_profile: bool)` | `Vec<FriendInfo>`（后者可附带好友资料） |
| `get_stranger_info(user_id, no_cache)` | `StrangerInfo` |
| `get_group_list()` / `get_group_list_cached(no_cache)` | `Vec<GroupInfo>` |
| `get_group_share_link(group_id, need_short_url: Option<bool>)` | 群分享链接 `FileUrl`（SnowLuma 扩展） |
| `get_group_info(group_id, no_cache)` | `GroupInfo` |
| `get_group_member_list(group_id)` / `get_group_member_list_cached(group_id, no_cache)` | `Vec<GroupMemberInfo>` |
| `get_group_member_info(group_id, user_id, no_cache)` | `GroupMemberInfo` |
| `get_group_honor_info(group_id, honor_type)` | `GroupHonorInfo`（`GroupHonorType::{Talkative, Performer, Legend, StrongNewbie, Emotion, All}`） |
| `get_group_system_messages(group_id, only_pending, count)` | `Vec<GroupSystemMessage>`（SnowLuma 扩展） |

### 群管理

| 方法 | 说明 |
| --- | --- |
| `kick_member(group_id, user_id, reject_add_request)` | 踢出成员 |
| `ban_member(group_id, user_id, duration_secs)` / `unban_member(group_id, user_id)` | 禁言 / 解除禁言（秒） |
| `set_whole_ban(group_id, enable)` | 全员禁言 |
| `set_group_admin(group_id, user_id, enable)` | 设置 / 取消管理员 |
| `ban_anonymous(group_id, anonymous_flag, duration_secs)` / `ban_anonymous_user(group_id, Anonymous, duration_secs)` | 匿名禁言 |
| `set_group_card(group_id, user_id, card)` | 群名片 |
| `set_group_name(group_id, group_name)` | 群名称 |
| `set_special_title(group_id, user_id, title)` / `set_special_title_with_duration(..., duration_secs)` | 专属头衔 |
| `group_sign(group_id)` | 群签到 |
| `leave_group(group_id, is_dismiss: Option<bool>)` | 退群 / 解散 |

### 请求与好友

| 方法 | 说明 |
| --- | --- |
| `accept_friend_request(flag, remark)` / `reject_friend_request(flag)` | 处理好友请求 |
| `accept_group_request(flag, is_invite)` / `reject_group_request(flag, reason)` | 处理加群请求 / 邀请 |
| `set_friend_remark(user_id, remark)` | 好友备注 |
| `delete_friend(user_id, block: Option<bool>)` | 删除好友（可拉黑） |
| `send_like(user_id, times)` | 点赞 |

### 媒体、文件、历史

| 方法 | 说明 |
| --- | --- |
| `get_image(file)` / `get_image_by_id(file_id)` | `FileInfoLike` |
| `get_record(file, out_format)` / `get_record_by_id(file_id, out_format)` | `FileInfoLike` |
| `get_cookies(domain)` / `get_csrf_token()` / `get_credentials(domain)` | 协议端凭据信息（按需使用，勿泄露） |
| `set_essence(message_id, enable)` / `get_essence_list(group_id)` | 精华消息 |
| `upload_group_file(group_id, file, name, folder)` / `upload_private_file(user_id, file, name)` | 上传群 / 私聊文件（`FileUploadInfo`） |
| `get_group_file_url(group_id, file_id, busid)` / `get_private_file_url(user_id, file_id, file_hash)` | 文件下载地址 |
| `get_group_file_system_info(group_id)`、`get_group_root_files(group_id)`、`get_group_files_by_folder(group_id, folder_id)`、`get_group_files_by_legacy_folder(group_id, folder)` | 群文件列表 |
| `rename_group_file_folder(group_id, folder_id, new_name)` | 重命名群文件目录 |
| `get_group_msg_history(group_id, HistoryOptions)` / `get_friend_msg_history(user_id, HistoryOptions)` | 消息历史（`MessageHistory`） |
| `mark_message_as_read(message_id, target_id)` | 标记已读 |

### 其它

| 方法 | 说明 |
| --- | --- |
| `call_custom(action, params)` | 任意协议端动作，返回 `Value` |
| `download_file(source, name, headers)` | 下载文件到协议端缓存（`DownloadedFile`） |
| `clean_cache()` | 清理协议端缓存 |
| `set_restart(delay)` | 请求协议端重启（延迟毫秒） |
| `handle_quick_operation(context, operation)` | `.handle_quick_operation` |

### 模型概览 `onebot::model`

`Sender`（`display_name()`, `is_owner()`, `is_admin()`）、`FileInfo`、`HonorType`、`Anonymous`、`LoginInfo`、`FriendInfo`、`StrangerInfo`、`GroupInfo`、`GroupMemberInfo`、`GroupHonorInfo`、`CurrentTalkative`、`HonorMember`、`MessageIdOut`、`MessageContent`、`MessageInfo`、`ForwardMessageOut`、`ForwardMessageInfo`、`ForwardMessageNode`、`ForwardedMessage`、`FileInfoLike`、`StatusInfo`、`VersionInfo`、`CapabilityInfo`、`CookiesInfo`、`CsrfTokenInfo`、`CredentialsInfo`、`FileUploadInfo`、`GroupFileSystemInfo`、`GroupFiles`、`GroupFile`、`GroupFolder`、`FileUrl`、`DownloadedFile`、`MessageHistory`、`GroupSystemMessage`、`RawData`。所有模型使用 `i64` ID 并保留协议端额外字段（`extra`）。

## 错误分类

见 [架构设计 · 错误模型](architecture.md#错误模型)。调用方通常按需匹配：

```rust
match bot.get_group_info(123456, false).await {
    Ok(info) => println!("{}", info.group_name),
    Err(xybot::Error::ApiFailed { retcode, message, .. }) => eprintln!("协议端失败 {retcode}: {message}"),
    Err(xybot::Error::ApiTimeout(echo)) => eprintln!("超时: {echo}"),
    Err(xybot::Error::NotConnected) => eprintln!("未连接"),
    Err(other) => eprintln!("其它错误: {other}"),
}
```
