use serde_json::Value;

use crate::event::types::{BotStatusSubType, Event, EventEnvelope, MemberChange, RecallScope};
use crate::message::{Mention, Message};
use crate::onebot::message::Segment;
use crate::onebot::model::Sender;

const MAX_CHARS: usize = 1000;

#[derive(Debug, Default)]
pub(crate) struct EventNames {
    pub group_name: Option<String>,
    pub users: std::collections::HashMap<i64, Option<String>>,
    pub bot_name: Option<String>,
}

impl EventNames {
    fn group(&self, group_id: i64) -> String {
        match non_empty(self.group_name.as_deref()) {
            Some(name) => format!("{name}({group_id})"),
            None => format!("群({group_id})"),
        }
    }

    fn user(&self, user_id: i64) -> String {
        match self
            .users
            .get(&user_id)
            .and_then(|name| name.as_deref())
            .and_then(|name| non_empty(Some(name)))
        {
            Some(name) => format!("{name}({user_id})"),
            None => user_id.to_string(),
        }
    }

    fn bot(&self, self_id: i64) -> String {
        match non_empty(self.bot_name.as_deref()) {
            Some(name) => format!("{name}({self_id})"),
            None => format!("账号 {self_id}"),
        }
    }
}

pub(crate) fn format_envelope(envelope: &EventEnvelope, names: &EventNames) -> String {
    let line = match &envelope.event {
        Event::PrivateMessage(message) => format!(
            "[好友][消息] {} → {} (#{})",
            sender_label(&message.sender, message.user_id),
            message_content(&message.message),
            message.message_id
        ),
        Event::GroupMessage(message) => format!(
            "[群聊][消息] {} | {} → {} (#{})",
            names.group(message.group_id),
            sender_label(&message.sender, message.user_id),
            message_content(&message.message),
            message.message_id
        ),
        Event::PrivateMessageSent(message) => {
            let target = message.target_id.unwrap_or(message.user_id);
            format!(
                "[好友][消息] 自己({}) → {} | {} (#{})",
                message.self_id,
                names.user(target),
                message_content(&message.message),
                message.message_id
            )
        }
        Event::GroupMessageSent(message) => format!(
            "[群聊][消息] {} | {} → {} (#{})",
            names.group(message.group_id),
            names.bot(message.self_id),
            message_content(&message.message),
            message.message_id
        ),
        Event::FriendRequest(request) => {
            let mut line = format!("[好友][请求] 申请人 {}", names.user(request.user_id));
            if let Some(sub_type) = non_empty(request.sub_type.as_deref()) {
                line.push_str(&format!(" 类型: {sub_type}"));
            }
            let comment = single_line(request.comment.trim());
            if !comment.is_empty() {
                line.push_str(&format!(" 验证信息: {comment}"));
            }
            line
        }
        Event::GroupRequest(request) => {
            let mut line = format!(
                "[群聊][请求] {} 申请人 {} 类型: {}",
                names.group(request.group_id),
                names.user(request.user_id),
                request.sub_type.as_str()
            );
            if let Some(invited_id) = request.invited_id.filter(|id| *id > 0) {
                line.push_str(&format!(" 被邀请人: {}", names.user(invited_id)));
            }
            let comment = single_line(request.comment.trim());
            if !comment.is_empty() {
                line.push_str(&format!(" 验证信息: {comment}"));
            }
            line
        }
        Event::GroupMemberChange(event) => {
            let action = match event.change {
                MemberChange::Joined => "加入群聊",
                MemberChange::Left => "离开群聊",
            };
            let mut line = format!(
                "[群聊][事件] {} 成员 {} {}",
                names.group(event.group_id),
                names.user(event.user_id),
                action
            );
            let sub_type = event.sub_type.trim();
            if !sub_type.is_empty() {
                line.push_str(&format!("（{sub_type}）"));
            }
            let operator_label = match event.change {
                MemberChange::Joined => {
                    if sub_type.eq_ignore_ascii_case("invite") {
                        "邀请人"
                    } else {
                        "管理员"
                    }
                }
                MemberChange::Left => "操作者",
            };
            let skip_operator = event.change == MemberChange::Left
                && sub_type.eq_ignore_ascii_case("leave")
                && event.operator_id == Some(event.user_id);
            if !skip_operator && let Some(operator) = event.operator_id {
                line.push_str(&format!(" {operator_label}: {}", names.user(operator)));
            }
            if let Some(invitor) = event.invitor_id.filter(|id| *id > 0)
                && Some(invitor) != event.operator_id
            {
                line.push_str(&format!(" 邀请人: {}", names.user(invitor)));
            }
            if let Some(reason) = non_empty(event.reason.as_deref()) {
                line.push_str(&format!(" 原因: {reason}"));
            }
            line
        }
        Event::GroupAdminChange(event) => {
            let action = match event.promoted() {
                Some(true) => "成为管理员",
                Some(false) => "取消管理员",
                None => "管理员变更",
            };
            let mut line = format!(
                "[群聊][事件] {} 成员 {} {}（{}）",
                names.group(event.group_id),
                names.user(event.user_id),
                action,
                event.sub_type
            );
            if let Some(reason) = non_empty(event.reason.as_deref()) {
                line.push_str(&format!(" 原因: {reason}"));
            }
            line
        }
        Event::GroupUpload(event) => format!(
            "[群聊][事件] {} 成员 {} 上传文件: {} ({} B)",
            names.group(event.group_id),
            names.user(event.user_id),
            event.file.name,
            event.file.size
        ),
        Event::GroupBan(event) => {
            if event.is_whole() {
                let action = if event.is_ban() {
                    "开启全员禁言"
                } else {
                    "解除全员禁言"
                };
                let mut line = format!(
                    "[群聊][事件] {} {}（操作者: {}）",
                    names.group(event.group_id),
                    action,
                    names.user(event.operator_id)
                );
                if let Some(reason) = non_empty(event.reason.as_deref()) {
                    line.push_str(&format!(" 原因: {reason}"));
                }
                line
            } else {
                let target = event.user_id.unwrap_or(0);
                let action = if event.is_ban() {
                    format!("被禁言 {} 秒", event.duration)
                } else {
                    "被解除禁言".to_owned()
                };
                let mut line = format!(
                    "[群聊][事件] {} 成员 {} {}（操作者: {}）",
                    names.group(event.group_id),
                    names.user(target),
                    action,
                    names.user(event.operator_id)
                );
                if let Some(reason) = non_empty(event.reason.as_deref()) {
                    line.push_str(&format!(" 原因: {reason}"));
                }
                line
            }
        }
        Event::MessageRecall(event) => match event.scope {
            RecallScope::Group => {
                let group = event.group_id.unwrap_or(0);
                let operator = event.operator_id.unwrap_or(event.user_id);
                let mut line = format!(
                    "[群聊][事件] {} 成员 {} 的消息 {} 被 {} 撤回",
                    names.group(group),
                    names.user(event.user_id),
                    event.message_id,
                    names.user(operator)
                );
                if let Some(reason) = non_empty(event.reason.as_deref()) {
                    line.push_str(&format!(" 原因: {reason}"));
                }
                line
            }
            RecallScope::Friend => format!(
                "[好友][事件] 成员 {} 撤回消息 (#{})",
                names.user(event.user_id),
                event.message_id
            ),
        },
        Event::FriendAdd(event) => format!("[好友][事件] 新增好友 {}", names.user(event.user_id)),
        Event::Poke(event) => {
            let suffix = non_empty(event.suffix.as_deref())
                .map(|suffix| format!(" {suffix}"))
                .unwrap_or_default();
            match event.group_id {
                Some(group_id) => format!(
                    "[群聊][事件] {} {} 戳了戳 {}{}",
                    names.group(group_id),
                    names.user(event.user_id),
                    names.user(event.target_id),
                    suffix
                ),
                None => format!(
                    "[好友][事件] {} 戳了戳 {}{}",
                    names.user(event.user_id),
                    names.user(event.target_id),
                    suffix
                ),
            }
        }
        Event::LuckyKing(event) => format!(
            "[群聊][事件] {} 红包运气王: {}（红包发送者: {}）",
            names.group(event.group_id),
            names.user(event.target_id),
            names.user(event.user_id)
        ),
        Event::GroupHonor(event) => format!(
            "[群聊][事件] {} 成员 {} 获得荣誉: {}（{}）",
            names.group(event.group_id),
            names.user(event.user_id),
            event.honor_type.zh(),
            event.sub_type
        ),
        Event::GroupCard(event) => format!(
            "[群聊][事件] {} 成员 {} 群名片: {} → {}",
            names.group(event.group_id),
            names.user(event.user_id),
            quoted_or_empty(&event.card_old),
            quoted_or_empty(&event.card_new)
        ),
        Event::GroupTitle(event) => format!(
            "[群聊][事件] {} 成员 {} 头衔: {}",
            names.group(event.group_id),
            names.user(event.user_id),
            event.title
        ),
        Event::Essence(event) => {
            let action = match event.sub_type.as_str() {
                "add" => "设为精华消息",
                "delete" => "移除精华消息",
                _ => "精华消息变更",
            };
            format!(
                "[群聊][事件] {} {}: 消息 {}（发送者: {} 操作者: {}）",
                names.group(event.group_id),
                action,
                event.message_id,
                names.user(event.sender_id),
                names.user(event.operator_id)
            )
        }
        Event::OfflineFile(event) => format!(
            "[好友][事件] 成员 {} 发送离线文件: {} ({} B)",
            names.user(event.user_id),
            event.file.name,
            event.file.size
        ),
        Event::BotStatus(event) => {
            let status = match event.sub_type {
                BotStatusSubType::Online => "上线",
                BotStatusSubType::Offline => "下线",
            };
            if event.user_id == event.self_id {
                format!("[系统][状态] {} {status}", names.bot(event.self_id))
            } else {
                format!(
                    "[系统][状态] {} 用户 {} {status}",
                    names.bot(event.self_id),
                    names.user(event.user_id)
                )
            }
        }
        Event::BotOffline(event) => {
            let mut line = format!("[系统][状态] {} 离线", names.bot(event.self_id));
            if let Some(user_id) = event.user_id {
                line.push_str(&format!(" 用户: {}", names.user(user_id)));
            }
            if let Some(reason) = non_empty(event.reason.as_deref()) {
                line.push_str(&format!(" 原因: {reason}"));
            }
            if let Some(title) = non_empty(event.title.as_deref()) {
                line.push_str(&format!(" 标题: {title}"));
            }
            if let Some(message) = non_empty(event.message.as_deref()) {
                line.push_str(&format!(" 信息: {message}"));
            }
            line
        }
        Event::Lifecycle(event) => {
            format!(
                "[系统][生命周期] {} {}",
                names.bot(event.self_id),
                event.sub_type
            )
        }
        Event::Heartbeat(event) => {
            let mut line = format!("[系统][心跳] {}", names.bot(event.self_id));
            if let Some(interval) = event.interval {
                line.push_str(&format!(" 间隔: {interval}ms"));
            }
            line
        }
        Event::Other(event) => format!(
            "[系统][其它] post_type={} raw={}",
            event.post_type,
            envelope.raw.as_ref()
        ),
    };
    finish(line)
}

pub(crate) fn group_id(envelope: &EventEnvelope) -> Option<i64> {
    match &envelope.event {
        Event::GroupMessage(message) => Some(message.group_id),
        Event::GroupMessageSent(message) => Some(message.group_id),
        Event::GroupRequest(request) => Some(request.group_id),
        Event::GroupMemberChange(event) => Some(event.group_id),
        Event::GroupAdminChange(event) => Some(event.group_id),
        Event::GroupUpload(event) => Some(event.group_id),
        Event::GroupBan(event) => Some(event.group_id),
        Event::MessageRecall(event) if event.scope == RecallScope::Group => event.group_id,
        Event::Poke(event) => event.group_id,
        Event::LuckyKing(event) => Some(event.group_id),
        Event::GroupHonor(event) => Some(event.group_id),
        Event::GroupCard(event) => Some(event.group_id),
        Event::GroupTitle(event) => Some(event.group_id),
        Event::Essence(event) => Some(event.group_id),
        _ => None,
    }
}

pub(crate) fn user_ids(envelope: &EventEnvelope) -> Vec<i64> {
    let mut ids = Vec::new();
    match &envelope.event {
        Event::FriendRequest(event) => ids.push(event.user_id),
        Event::GroupRequest(event) => {
            ids.push(event.user_id);
            if let Some(invited_id) = event.invited_id {
                ids.push(invited_id);
            }
        }
        Event::GroupMemberChange(event) => {
            ids.push(event.user_id);
            if let Some(operator) = event.operator_id {
                ids.push(operator);
            }
            if let Some(invitor) = event.invitor_id {
                ids.push(invitor);
            }
        }
        Event::GroupAdminChange(event) => ids.push(event.user_id),
        Event::GroupUpload(event) => ids.push(event.user_id),
        Event::GroupBan(event) => {
            if let Some(target) = event.user_id {
                ids.push(target);
            }
            ids.push(event.operator_id);
        }
        Event::MessageRecall(event) => {
            ids.push(event.user_id);
            if let Some(operator) = event.operator_id {
                ids.push(operator);
            }
        }
        Event::FriendAdd(event) => ids.push(event.user_id),
        Event::Poke(event) => {
            ids.push(event.user_id);
            ids.push(event.target_id);
        }
        Event::LuckyKing(event) => {
            ids.push(event.user_id);
            ids.push(event.target_id);
        }
        Event::GroupHonor(event) => ids.push(event.user_id),
        Event::GroupCard(event) => ids.push(event.user_id),
        Event::GroupTitle(event) => ids.push(event.user_id),
        Event::Essence(event) => {
            ids.push(event.sender_id);
            ids.push(event.operator_id);
        }
        Event::OfflineFile(event) => ids.push(event.user_id),
        Event::BotStatus(event) if event.user_id != event.self_id => ids.push(event.user_id),
        Event::BotOffline(event) => {
            if let Some(user_id) = event.user_id {
                ids.push(user_id);
            }
        }
        Event::PrivateMessageSent(event) => ids.push(event.target_id.unwrap_or(event.user_id)),
        _ => {}
    }
    ids.retain(|id| *id > 0);
    ids.sort_unstable();
    ids.dedup();
    ids
}

pub(crate) fn needs_bot_name(envelope: &EventEnvelope) -> bool {
    matches!(
        &envelope.event,
        Event::BotStatus(_)
            | Event::BotOffline(_)
            | Event::Lifecycle(_)
            | Event::Heartbeat(_)
            | Event::GroupMessageSent(_)
            | Event::PrivateMessageSent(_)
    )
}

fn sender_label(sender: &Sender, fallback_id: i64) -> String {
    let id = if sender.user_id != 0 {
        sender.user_id
    } else {
        fallback_id
    };
    let name = sender.display_name().trim();
    if name.is_empty() {
        id.to_string()
    } else {
        format!("{name}({id})")
    }
}

fn message_content(message: &Message) -> String {
    let mut out = String::new();
    for segment in message.segments() {
        out.push_str(&segment_label(segment));
    }
    if out.is_empty() {
        "(空消息)".to_owned()
    } else {
        out
    }
}

fn segment_label(segment: &Segment) -> String {
    match segment.kind.as_str() {
        "text" => segment.as_text().unwrap_or_default().to_owned(),
        "at" => match segment.as_mention() {
            Some(Mention::All) => "@全体成员".to_owned(),
            Some(Mention::User(id)) => format!("@{id}"),
            None => "@?".to_owned(),
        },
        "reply" => match segment.reply_id() {
            Some(id) => format!("[回复:{id}]"),
            None => "[回复]".to_owned(),
        },
        "face" => match segment.face_id() {
            Some(id) => format!("[表情:{id}]"),
            None => "[表情]".to_owned(),
        },
        "image" => "[图片]".to_owned(),
        "record" => "[语音]".to_owned(),
        "video" => "[视频]".to_owned(),
        "file" => segment
            .data
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| format!("[文件:{name}]"))
            .unwrap_or_else(|| "[文件]".to_owned()),
        "json" | "xml" => match card_summary(segment) {
            Some(summary) => format!("[卡片:{summary}]"),
            None => "[卡片]".to_owned(),
        },
        "forward" => "[合并转发]".to_owned(),
        "node" => "[转发节点]".to_owned(),
        "poke" => "[戳一戳]".to_owned(),
        "dice" => "[骰子]".to_owned(),
        "rps" => "[猜拳]".to_owned(),
        "shake" => "[窗口抖动]".to_owned(),
        "share" => segment
            .data
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(|title| format!("[分享:{title}]"))
            .unwrap_or_else(|| "[分享]".to_owned()),
        "music" => "[音乐]".to_owned(),
        "contact" => "[名片]".to_owned(),
        "location" => "[位置]".to_owned(),
        "honor" => "[荣誉]".to_owned(),
        "markdown" => "[Markdown]".to_owned(),
        "anonymous" => "[匿名]".to_owned(),
        "ban" => "[禁言]".to_owned(),
        other => format!("[{other}]"),
    }
}

fn card_summary(segment: &Segment) -> Option<String> {
    if let Some(summary) = non_empty(segment.data.get("summary").and_then(Value::as_str)) {
        return Some(summary.to_owned());
    }
    let raw = segment.data.get("data")?.as_str()?;
    let value: Value = serde_json::from_str(raw).ok()?;
    if let Some(prompt) = non_empty(value.get("prompt").and_then(Value::as_str)) {
        return Some(prompt.to_owned());
    }
    let mut found = None;
    collect_card_text(&value, 0, &mut found);
    found
}

fn collect_card_text(value: &Value, depth: usize, found: &mut Option<String>) {
    if found.is_some() || depth > 6 {
        return;
    }
    match value {
        Value::Object(map) => {
            for key in ["title", "desc", "nickname"] {
                if let Some(text) = non_empty(map.get(key).and_then(Value::as_str)) {
                    *found = Some(text.to_owned());
                    return;
                }
            }
            for child in map.values() {
                collect_card_text(child, depth + 1, found);
                if found.is_some() {
                    break;
                }
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_card_text(child, depth + 1, found);
                if found.is_some() {
                    break;
                }
            }
        }
        _ => {}
    }
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

fn quoted_or_empty(text: &str) -> String {
    let text = single_line(text.trim());
    if text.is_empty() {
        "\"\"".to_owned()
    } else {
        format!("\"{text}\"")
    }
}

fn single_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push(' '),
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    out
}

fn finish(line: String) -> String {
    let line = single_line(&line);
    if line.chars().count() <= MAX_CHARS {
        line
    } else {
        let mut out: String = line.chars().take(MAX_CHARS).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn envelope(value: Value) -> EventEnvelope {
        EventEnvelope::from_value(value).unwrap()
    }

    fn group_names() -> EventNames {
        EventNames {
            group_name: Some("测试群".into()),
            ..EventNames::default()
        }
    }

    #[test]
    fn formats_group_message_with_mentions_and_segments() {
        let event = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "message",
            "message_type": "group",
            "sub_type": "normal",
            "message_id": 42,
            "group_id": 100,
            "user_id": 200,
            "message": [
                {"type": "at", "data": {"qq": "300"}},
                {"type": "text", "data": {"text": " 你好\n世界"}},
                {"type": "image", "data": {"file": "a.png"}},
                {"type": "reply", "data": {"id": "7"}}
            ],
            "raw_message": "",
            "sender": {"user_id": 200, "nickname": "小明", "card": "明"}
        }));
        assert_eq!(
            format_envelope(&event, &group_names()),
            "[群聊][消息] 测试群(100) | 明(200) → @300 你好\\n世界[图片][回复:7] (#42)"
        );
    }

    #[test]
    fn formats_private_message_and_card_summary() {
        let event = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "message",
            "message_type": "private",
            "sub_type": "friend",
            "message_id": 9,
            "user_id": 201,
            "message": [
                {"type": "json", "data": {"data": "{\"meta\":{\"news\":{\"title\":\"一起听歌\"}}}"}}
            ],
            "sender": {"user_id": 201, "nickname": "小红"}
        }));
        assert_eq!(
            format_envelope(&event, &EventNames::default()),
            "[好友][消息] 小红(201) → [卡片:一起听歌] (#9)"
        );
    }

    #[test]
    fn formats_group_events_and_recall() {
        let join = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "notice",
            "notice_type": "group_increase",
            "sub_type": "approve",
            "group_id": 100,
            "user_id": 200,
            "operator_id": 201,
            "invitor_id": 0
        }));
        let mut names = group_names();
        names.users.insert(200, Some("小明".into()));
        names.users.insert(201, Some("群管".into()));
        assert_eq!(
            format_envelope(&join, &names),
            "[群聊][事件] 测试群(100) 成员 小明(200) 加入群聊（approve） 管理员: 群管(201)"
        );
        assert_eq!(group_id(&join), Some(100));
        assert_eq!(
            format_envelope(&join, &EventNames::default()),
            "[群聊][事件] 群(100) 成员 200 加入群聊（approve） 管理员: 201"
        );

        let recall = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "notice",
            "notice_type": "group_recall",
            "group_id": 100,
            "user_id": 200,
            "operator_id": 201,
            "message_id": 77
        }));
        assert_eq!(
            format_envelope(&recall, &names),
            "[群聊][事件] 测试群(100) 成员 小明(200) 的消息 77 被 群管(201) 撤回"
        );

        let friend_recall = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "notice",
            "notice_type": "friend_recall",
            "user_id": 200,
            "message_id": 77
        }));
        assert_eq!(
            format_envelope(&friend_recall, &names),
            "[好友][事件] 成员 小明(200) 撤回消息 (#77)"
        );
        assert_eq!(group_id(&friend_recall), None);

        let invited = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "notice",
            "notice_type": "group_increase",
            "sub_type": "invite",
            "group_id": 100,
            "user_id": 200,
            "operator_id": 201,
            "invitor_id": 0
        }));
        assert_eq!(
            format_envelope(&invited, &names),
            "[群聊][事件] 测试群(100) 成员 小明(200) 加入群聊（invite） 邀请人: 群管(201)"
        );
    }

    #[test]
    fn formats_friend_and_status_events_with_resolved_names() {
        let friend = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "notice",
            "notice_type": "friend_add",
            "user_id": 300
        }));
        let mut names = EventNames::default();
        names.users.insert(300, Some("小红".into()));
        assert_eq!(
            format_envelope(&friend, &names),
            "[好友][事件] 新增好友 小红(300)"
        );

        let status = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "notice",
            "notice_type": "bot_status",
            "sub_type": "online",
            "user_id": 10
        }));
        let names = EventNames {
            bot_name: Some("测试机器人".into()),
            ..EventNames::default()
        };
        assert_eq!(
            format_envelope(&status, &names),
            "[系统][状态] 测试机器人(10) 上线"
        );
    }

    #[test]
    fn formats_lifecycle_and_truncates_long_content() {
        let lifecycle = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "meta_event",
            "meta_event_type": "lifecycle",
            "sub_type": "connect"
        }));
        let names = EventNames {
            bot_name: Some("测试机器人".into()),
            ..EventNames::default()
        };
        assert_eq!(
            format_envelope(&lifecycle, &names),
            "[系统][生命周期] 测试机器人(10) connect"
        );

        let long = "a".repeat(MAX_CHARS + 20);
        let event = envelope(json!({
            "time": 1,
            "self_id": 10,
            "post_type": "message",
            "message_type": "private",
            "message_id": 1,
            "user_id": 201,
            "message": [{"type": "text", "data": {"text": long}}],
            "sender": {"user_id": 201, "nickname": "n"}
        }));
        let line = format_envelope(&event, &EventNames::default());
        assert_eq!(line.chars().count(), MAX_CHARS + 1);
        assert!(line.ends_with('…'));
    }
}
