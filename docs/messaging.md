# 消息构造

[返回 README](../README.md) · [事件](events.md) · [API 与 Bot 门面](api.md)

用户不需要手写 CQ 码：通过 `Message` 构造器链式组合消息段，发送时由框架编码为 JSON 段数组（默认）或 CQ 字符串（兼容模式）。

## `Message` 构造器

```rust
use xybot::message::Message;

let message = Message::new()
    .text("你好，")
    .mention(10086)
    .text(" 看这张图：")
    .image("https://example.com/a.png")
    .face(1);
```

### 基础

| 方法 | 说明 |
| --- | --- |
| `Message::new()` | 空消息 |
| `Message::from_text(s)` | 由纯文本构造（字面文本，不解析 CQ） |
| `Message::from_segments(vec)` | 由 `Vec<Segment>` 构造 |
| `push(seg)` / `push_mut(&mut self, seg)` | 追加任意 `Segment` |
| `text(s)` | 追加字面文本 |
| `line(s)` | 追加一行（自动补 `\n`） |
| `segments() -> &[Segment]` | 查看段列表 |
| `is_empty()` | 是否为空 |
| `plain_text() -> String` | 拼接所有 `text` 段（用于命令文本匹配、日志） |
| `to_json() -> Value` | JSON 段数组 |
| `encode(format) -> Result<Value>` | 按 `MessageFormat` 编码（`Segments` → 段数组；`Cq` → 字符串） |
| `to_cq() -> Result<String>` | 编码为 CQ 字符串 |

### 提及与引用

| 方法 | 说明 |
| --- | --- |
| `mention(user_id)` | @指定成员 |
| `mention_all()` | @全体成员 |
| `reply(message_id)` | 追加 `reply` 段（不校验，通常用 `quoted`） |
| `reply_to(message_id, user_id)` | `reply` + `mention` + 空格 |
| `quoted(message_id) -> Result<Self>` | 显式引用并校验：消息 ID 必须为非零有符号 32 位整数（负 ID 保留）；消息体已含 `reply` 段则报错；引用段置于消息首部，与 SnowLuma `quoteMessage` 一致 |

### 富媒体与卡片

| 方法 | 说明 |
| --- | --- |
| `image(file)` / `image_named(file, name)` | 图片（路径 / URL / base64 / `file://`） |
| `voice(file)` / `record(file)` | 语音 |
| `video(file)` | 视频 |
| `face(id)` / `face_with(id, FaceOptions)` | QQ 表情 / SnowLuma 大表情与动画结果（`FaceOptions { large, result_id }`） |
| `json_card(payload)` / `json_card_value(&Value)` | JSON 卡片 |
| `xml_card(payload)` | XML 卡片 |

### 互动与转发

| 方法 | 说明 |
| --- | --- |
| `poke(user_id)` / `group_poke(user_id, target_id)` | 戳一戳 |
| `dice()` / `rps()` | 骰子 / 猜拳 |
| `node_ref(message_id)` | 合并转发节点（引用已有消息） |
| `node_custom(user_id, nickname, content)` | 合并转发节点（自定义发送者与内容） |
| `custom_reply(content, CustomReplyOptions)` | SnowLuma 自定义引用预览段 |
| `forward(id)` | 合并转发资源段（`id`/`res_id`/`forward_id`） |

### 转换与宏

- `From<&Message>`、`From<Segment>`、`From<Vec<Segment>>`、`From<String>`、`From<&str>`（字面文本）
- `serde`：`Serialize` 输出段数组；`Deserialize` 接受段数组或 CQ 字符串
- `Display`：输出 CQ 字符串（无法编码时输出 JSON）

```rust
use xybot::message::{msg, Segment};

let message = msg!("你好", Segment::mention(10086), "，欢迎！");
```

## `Segment`（消息段）

底层模型为 `{ "type": "...", "data": { ... } }`，`Segment { kind, data }`，未知段与扩展字段完整保留。

```rust
use xybot::onebot::message::Segment;

let seg = Segment::mention(10086);
assert_eq!(seg.to_cq().unwrap(), "[CQ:at,qq=10086]");
```

### 构造器

| 类型 | 构造器 |
| --- | --- |
| 文本 | `Segment::text(s)` |
| 提及 | `Segment::mention(uid)`、`Segment::mention_all()` |
| 表情 | `Segment::face(id)`、`Segment::face_with(id, FaceOptions)` |
| 引用 | `Segment::reply(id)`、`Segment::custom_reply(content, CustomReplyOptions)` |
| 媒体 | `Segment::image(file)`、`Segment::image_named(file, name)`、`Segment::record(file)`、`Segment::video(file)` |
| 卡片 | `Segment::json_card(s)`、`Segment::json_card_value(&Value)`、`Segment::xml_card(s)` |
| 互动 | `Segment::poke(uid)`、`Segment::poke_effect(kind, id)`、`Segment::group_poke(uid, target)`、`Segment::rps()`、`Segment::dice()`、`Segment::shake()` |
| 社交 | `Segment::anonymous(ignore_failure)`、`Segment::share(url, title)`、`Segment::contact_user(uid)`、`Segment::contact_group(gid)`、`Segment::location(lat, lon)`、`Segment::music(platform, id)`、`Segment::music_custom(url, audio, title)` |
| 群管理 | `Segment::group_ban_member(uid, duration)`、`Segment::group_ban_all()`、`Segment::honor(title)` |
| 转发 | `Segment::forward(id)`、`Segment::node_from(message_id)`、`Segment::node_custom(uid, nickname, Vec<Segment>)` |
| 透传 | `Segment::raw(kind, data)` |

### 读取器

| 方法 | 返回 |
| --- | --- |
| `as_text()` | `Option<&str>`（`text` 段文本） |
| `as_mention()` | `Option<Mention>`（`Mention::User(i64)` / `Mention::All`） |
| `reply_id()` | `Option<i64>` |
| `face_id()` / `face_options()` | `Option<i32>` / `Option<FaceOptions>` |
| `media_file()` | `Option<&str>`（`image`/`record`/`video` 的 `file`） |
| `forward_id()` | `Option<&str>`（`id` / `res_id` / `forward_id`） |

静态辅助：`Segment::join_text(&[Segment])`、`Segment::parse_cq(raw)`、`Segment::segments_to_cq(&[Segment])`、`Segment::to_cq(&self)`。

## 合并转发

```rust
use xybot::message::{ForwardMessage, Message};

let forward = ForwardMessage::new()
    .node_ref(-42)
    .node_custom(10001, "发送者", Message::new().text("转发内容"));
```

- `ForwardNode::reference(message_id)` / `ForwardNode::custom(user_id, name, content)`
- `ForwardMessage::new()`、`from_nodes(vec)`、`push(node)`、`node_ref(id)`、`node_custom(uid, name, content)`、`nodes()`、`is_empty()`、`to_snowluma_json()`
- Serde 输出标准 OneBot `node` 数组，自定义节点使用字符串 `uin`、`name`、`content`；`to_snowluma_json()` 输出 SnowLuma 使用的数字 `user_id` 与 `nickname`（`Bot::send_forward` 与 `SendForwardMsg`/`SendGroupForwardMsg` 等动作自动使用该格式）
- 反序列化同时兼容两种格式

## 出站编码与 CQ 规则

`MessageFormat`：

| 值 | 含义 |
| --- | --- |
| `Segments`（默认） | JSON 段数组，支持任意结构化扩展 |
| `Cq` | CQ 字符串 |

`Message::encode(MessageFormat::Cq)` / `to_cq()` 的规则：

- 文本段：`&` → `&amp;`、`[` → `&#91;`、`]` → `&#93;`
- 段参数：额外将 `,` 转义为 `&#44;`
- 相邻文本段合并、空文本段省略
- 无法用 CQ 表达的内容返回错误而不是静默丢弃：非对象 `data`、嵌套对象 / 数组 / `null` 参数、非法的段名或参数名、带多余字段的文本段
- `parse_cq` 对实体只解码一次，畸形或未闭合的 CQ 标记保留为字面文本

## 入站消息

事件载荷（如 `GroupMessageEvent`）中的 `message` 字段为已解析的 `Message`；`segments()` 返回段列表，`text()` / `plain_text()` 拼接文本段，`raw_message` 保留协议端提供的原始 CQ 文本。

查询到的消息（`get_msg`）返回 `MessageInfo`，其中 `message` 为 `MessageContent`：

```rust
match message_info.message.to_message() {
    Ok(message) => { let _ = message.to_cq(); }
    Err(error) => tracing::warn!(%error, "消息转换失败"),
}
```
