use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Value, json};

use crate::message::Message;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mention {
    User(i64),

    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FaceOptions {
    pub large: Option<bool>,

    pub result_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CustomReplyOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qq: Option<i64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<u32>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    #[serde(rename = "type")]
    pub kind: String,

    #[serde(default = "empty_data")]
    pub data: Value,
}

impl Segment {
    pub fn new(kind: impl Into<String>, data: Value) -> Self {
        Self {
            kind: kind.into(),
            data,
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new("text", json!({ "text": text.into() }))
    }

    pub fn mention(user_id: i64) -> Self {
        Self::new("at", json!({ "qq": user_id.to_string() }))
    }

    pub fn mention_all() -> Self {
        Self::new("at", json!({ "qq": "all" }))
    }

    pub fn reply(message_id: i64) -> Self {
        Self::new("reply", json!({ "id": message_id.to_string() }))
    }

    pub fn custom_reply(content: impl Into<Message>, options: CustomReplyOptions) -> Self {
        let mut data = json!(options);
        data["message"] = content.into().to_json();
        Self::new("reply", data)
    }

    pub fn face(id: i32) -> Self {
        Self::face_with(id, FaceOptions::default())
    }

    pub fn face_with(id: i32, options: FaceOptions) -> Self {
        let mut data = json!({ "id": id.to_string() });
        if let Some(large) = options.large {
            data["large"] = Value::Bool(large);
        }
        if let Some(result_id) = options.result_id {
            data["resultId"] = Value::String(result_id);
        }
        Self::new("face", data)
    }

    pub fn image(file: impl Into<String>) -> Self {
        Self::new("image", json!({ "file": file.into() }))
    }

    pub fn image_named(file: impl Into<String>, name: impl Into<String>) -> Self {
        Self::new("image", json!({ "file": file.into(), "name": name.into() }))
    }

    pub fn record(file: impl Into<String>) -> Self {
        Self::new("record", json!({ "file": file.into() }))
    }

    pub fn video(file: impl Into<String>) -> Self {
        Self::new("video", json!({ "file": file.into() }))
    }

    pub fn json_card(payload: impl Into<String>) -> Self {
        Self::new("json", json!({ "data": payload.into() }))
    }

    pub fn json_card_value(payload: &Value) -> Self {
        Self::json_card(payload.to_string())
    }

    pub fn xml_card(payload: impl Into<String>) -> Self {
        Self::new("xml", json!({ "data": payload.into() }))
    }

    pub fn poke(user_id: i64) -> Self {
        Self::new("poke", json!({ "qq": user_id.to_string() }))
    }

    pub fn poke_effect(kind: i32, id: i32) -> Self {
        Self::new(
            "poke",
            json!({ "type": kind.to_string(), "id": id.to_string() }),
        )
    }

    pub fn group_poke(user_id: i64, target_id: i64) -> Self {
        Self::new(
            "poke",
            json!({ "user_id": user_id.to_string(), "target_id": target_id.to_string() }),
        )
    }

    pub fn rps() -> Self {
        Self::new("rps", empty_data())
    }

    pub fn dice() -> Self {
        Self::new("dice", empty_data())
    }

    pub fn shake() -> Self {
        Self::new("shake", empty_data())
    }

    pub fn anonymous(ignore_failure: bool) -> Self {
        Self::new(
            "anonymous",
            json!({ "ignore": if ignore_failure { "1" } else { "0" } }),
        )
    }

    pub fn share(url: impl Into<String>, title: impl Into<String>) -> Self {
        Self::new("share", json!({ "url": url.into(), "title": title.into() }))
    }

    pub fn contact_user(user_id: i64) -> Self {
        Self::new(
            "contact",
            json!({ "type": "qq", "id": user_id.to_string() }),
        )
    }

    pub fn contact_group(group_id: i64) -> Self {
        Self::new(
            "contact",
            json!({ "type": "group", "id": group_id.to_string() }),
        )
    }

    pub fn location(latitude: f64, longitude: f64) -> Self {
        Self::new(
            "location",
            json!({ "lat": latitude.to_string(), "lon": longitude.to_string() }),
        )
    }

    pub fn music(platform: impl Into<String>, id: impl ToString) -> Self {
        Self::new(
            "music",
            json!({ "type": platform.into(), "id": id.to_string() }),
        )
    }

    pub fn music_custom(
        url: impl Into<String>,
        audio: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self::new(
            "music",
            json!({ "type": "custom", "url": url.into(), "audio": audio.into(), "title": title.into() }),
        )
    }

    pub fn forward(id: impl Into<String>) -> Self {
        let id = id.into();
        Self::new(
            "forward",
            json!({ "id": id, "res_id": id, "forward_id": id }),
        )
    }

    pub fn honor(title: impl Into<String>) -> Self {
        Self::new("honor", json!({ "type": title.into() }))
    }

    pub fn group_ban_member(user_id: i64, duration: i64) -> Self {
        Self::new(
            "ban",
            json!({ "user_id": user_id.to_string(), "duration": duration.to_string() }),
        )
    }

    pub fn group_ban_all() -> Self {
        Self::new("ban", json!({ "type": "all" }))
    }

    pub fn node_from(message_id: i64) -> Self {
        Self::new("node", json!({ "id": message_id.to_string() }))
    }

    pub fn node_custom(user_id: i64, nickname: impl Into<String>, content: Vec<Segment>) -> Self {
        Self::new(
            "node",
            json!({ "user_id": user_id.to_string(), "nickname": nickname.into(), "content": content }),
        )
    }

    pub fn raw(kind: impl Into<String>, data: Value) -> Self {
        Self::new(kind, data)
    }

    pub fn as_text(&self) -> Option<&str> {
        if self.kind == "text" {
            self.data.get("text")?.as_str()
        } else {
            None
        }
    }

    pub fn as_mention(&self) -> Option<Mention> {
        if self.kind != "at" {
            return None;
        }
        let qq = self.data.get("qq")?;
        if qq.as_str() == Some("all") {
            Some(Mention::All)
        } else {
            id_value(qq).map(Mention::User)
        }
    }

    pub fn reply_id(&self) -> Option<i64> {
        if self.kind == "reply" {
            id_value(self.data.get("id")?)
        } else {
            None
        }
    }

    pub fn face_id(&self) -> Option<i32> {
        if self.kind == "face" {
            id_value(self.data.get("id")?)?.try_into().ok()
        } else {
            None
        }
    }

    pub fn face_options(&self) -> Option<FaceOptions> {
        if self.kind != "face" {
            return None;
        }
        let large = self.data.get("large").and_then(|value| {
            value.as_bool().or_else(|| {
                value
                    .as_str()
                    .and_then(parse_face_large)
                    .or_else(|| match value.as_i64()? {
                        0 => Some(false),
                        1 => Some(true),
                        _ => None,
                    })
            })
        });
        Some(FaceOptions {
            large,
            result_id: self
                .data
                .get("resultId")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    pub fn media_file(&self) -> Option<&str> {
        if matches!(self.kind.as_str(), "image" | "record" | "video") {
            self.data.get("file")?.as_str()
        } else {
            None
        }
    }

    pub fn forward_id(&self) -> Option<&str> {
        if self.kind != "forward" {
            return None;
        }
        ["id", "res_id", "forward_id"]
            .iter()
            .find_map(|key| self.data.get(*key)?.as_str().filter(|id| !id.is_empty()))
    }

    pub fn join_text(segments: &[Segment]) -> String {
        segments.iter().filter_map(Segment::as_text).collect()
    }

    pub fn to_cq(&self) -> Result<String> {
        let mut output = String::new();
        self.write_cq(&mut output)?;
        Ok(output)
    }

    pub fn segments_to_cq(segments: &[Segment]) -> Result<String> {
        let mut output = String::new();
        for (index, segment) in segments.iter().enumerate() {
            segment.write_cq(&mut output).map_err(|error| {
                Error::other(format!("第 {} 个消息段无法编码为 CQ（{error}）", index + 1))
            })?;
        }
        Ok(output)
    }

    fn write_cq(&self, output: &mut String) -> Result<()> {
        let data = self.data.as_object().ok_or_else(|| {
            Error::other(format!(
                "段 {:?} 的 data 必须是对象，请使用 JSON 段数组传输该段",
                self.kind
            ))
        })?;
        if self.kind == "text" {
            let text = self.as_text().filter(|_| data.len() == 1).ok_or_else(|| {
                Error::other("CQ 文本段只支持一个字符串 text 字段，请使用 JSON 段数组传输该段")
            })?;
            escape_cq(text, false, output);
            return Ok(());
        }
        if !is_cq_name(&self.kind) {
            return Err(Error::other(format!("非法的 CQ 段名 {:?}", self.kind)));
        }

        output.push_str("[CQ:");
        output.push_str(&self.kind);
        for (key, value) in data {
            if !is_cq_name(key) {
                return Err(Error::other(format!(
                    "段 {:?} 含有非法的 CQ 参数名 {key:?}",
                    self.kind
                )));
            }
            output.push(',');
            output.push_str(key);
            output.push('=');
            match value {
                Value::String(value) => escape_cq(value, true, output),
                Value::Number(value) => output.push_str(&value.to_string()),
                Value::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
                Value::Array(_) | Value::Object(_) | Value::Null => {
                    return Err(Error::other(format!(
                        "段 {:?} 的参数 {key:?} 含有结构化数据或 null，请使用 JSON 段数组",
                        self.kind
                    )));
                }
            }
        }
        output.push(']');
        Ok(())
    }

    pub fn parse_cq(raw: &str) -> Vec<Segment> {
        const PREFIX: &str = "[CQ:";
        let mut segments = Vec::new();
        let mut text_start = 0;
        let mut cursor = 0;

        while let Some(offset) = raw[cursor..].find(PREFIX) {
            let start = cursor + offset;
            let body_start = start + PREFIX.len();
            let Some(offset) = raw[body_start..].find(['[', ']']) else {
                break;
            };
            let end = body_start + offset;
            if raw.as_bytes()[end] == b'[' {
                cursor = end;
                continue;
            }

            cursor = end + 1;
            if let Some(segment) = parse_cq_body(&raw[body_start..end]) {
                if text_start < start {
                    segments.push(Self::text(unescape_cq(&raw[text_start..start], false)));
                }
                segments.push(segment);
                text_start = cursor;
            }
        }

        if text_start < raw.len() {
            segments.push(Self::text(unescape_cq(&raw[text_start..], false)));
        }
        segments
    }
}

fn empty_data() -> Value {
    Value::Object(Map::new())
}

fn id_value(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

fn is_cq_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'-' | b'.'))
}

fn parse_cq_body(body: &str) -> Option<Segment> {
    let mut parts = body.split(',');
    let kind = parts.next().filter(|kind| is_cq_name(kind))?;
    let mut data = Map::new();
    for part in parts {
        let (key, raw_value) = part.split_once('=')?;
        if !is_cq_name(key) || data.contains_key(key) {
            return None;
        }
        let value = unescape_cq(raw_value, true);
        let value = if kind == "face" && key == "large" {
            parse_face_large(&value).map_or(Value::String(value), Value::Bool)
        } else {
            Value::String(value)
        };
        data.insert(key.to_owned(), value);
    }
    Some(Segment::new(kind, Value::Object(data)))
}

fn parse_face_large(value: &str) -> Option<bool> {
    match value {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn escape_cq(input: &str, parameter: bool, output: &mut String) {
    for ch in input.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '[' => output.push_str("&#91;"),
            ']' => output.push_str("&#93;"),
            ',' if parameter => output.push_str("&#44;"),
            _ => output.push(ch),
        }
    }
}

fn unescape_cq(mut input: &str, parameter: bool) -> String {
    let mut output = String::with_capacity(input.len());
    while let Some(offset) = input.find('&') {
        output.push_str(&input[..offset]);
        input = &input[offset..];
        let (ch, len) = if input.starts_with("&amp;") {
            ('&', 5)
        } else if input.starts_with("&#91;") {
            ('[', 5)
        } else if input.starts_with("&#93;") {
            (']', 5)
        } else if parameter && input.starts_with("&#44;") {
            (',', 5)
        } else {
            ('&', 1)
        };
        output.push(ch);
        input = &input[len..];
    }
    output.push_str(input);
    output
}

pub fn parse_segments(value: &Value) -> Result<Vec<Segment>> {
    Ok(deserialize_segments(value)?)
}

pub(crate) fn deserialize_segments<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<Segment>, D::Error>
where
    D: Deserializer<'de>,
{
    struct SegmentsVisitor;

    impl<'de> de::Visitor<'de> for SegmentsVisitor {
        type Value = Vec<Segment>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a OneBot segment array or CQ string")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<Self::Value, E> {
            Ok(Segment::parse_cq(value))
        }

        fn visit_seq<A: de::SeqAccess<'de>>(
            self,
            seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            Vec::<Segment>::deserialize(de::value::SeqAccessDeserializer::new(seq))
        }
    }

    deserializer.deserialize_any(SegmentsVisitor)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForwardNode {
    #[serde(rename = "type")]
    kind: ForwardNodeKind,
    data: ForwardNodeData,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ForwardNodeKind {
    Node,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum ForwardNodeData {
    Reference {
        #[serde(with = "wire_id")]
        id: i64,
    },
    Custom {
        #[serde(with = "wire_id", alias = "user_id")]
        uin: i64,
        #[serde(alias = "nickname")]
        name: String,
        content: Message,
    },
}

impl ForwardNode {
    pub fn reference(message_id: i64) -> Self {
        Self {
            kind: ForwardNodeKind::Node,
            data: ForwardNodeData::Reference { id: message_id },
        }
    }

    pub fn custom(user_id: i64, name: impl Into<String>, content: impl Into<Message>) -> Self {
        Self {
            kind: ForwardNodeKind::Node,
            data: ForwardNodeData::Custom {
                uin: user_id,
                name: name.into(),
                content: content.into(),
            },
        }
    }

    fn to_snowluma_json(&self) -> Value {
        match &self.data {
            ForwardNodeData::Reference { .. } => json!(self),
            ForwardNodeData::Custom { uin, name, content } => json!({
                "type": "node",
                "data": { "user_id": uin, "nickname": name, "content": content },
            }),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ForwardMessage {
    nodes: Vec<ForwardNode>,
}

impl ForwardMessage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_nodes(nodes: Vec<ForwardNode>) -> Self {
        Self { nodes }
    }

    pub fn push(mut self, node: ForwardNode) -> Self {
        self.nodes.push(node);
        self
    }

    pub fn node_ref(self, message_id: i64) -> Self {
        self.push(ForwardNode::reference(message_id))
    }

    pub fn node_custom(
        self,
        user_id: i64,
        name: impl Into<String>,
        content: impl Into<Message>,
    ) -> Self {
        self.push(ForwardNode::custom(user_id, name, content))
    }

    pub fn nodes(&self) -> &[ForwardNode] {
        &self.nodes
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn to_snowluma_json(&self) -> Value {
        Value::Array(
            self.nodes
                .iter()
                .map(ForwardNode::to_snowluma_json)
                .collect(),
        )
    }
}

impl From<Vec<ForwardNode>> for ForwardMessage {
    fn from(nodes: Vec<ForwardNode>) -> Self {
        Self::from_nodes(nodes)
    }
}

impl From<&ForwardMessage> for ForwardMessage {
    fn from(forward: &ForwardMessage) -> Self {
        forward.clone()
    }
}

mod wire_id {
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub(super) fn serialize<S: Serializer>(id: &i64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(id)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Id {
            Integer(i64),
            Text(String),
        }
        match Id::deserialize(deserializer)? {
            Id::Integer(id) => Ok(id),
            Id::Text(id) => id.parse().map_err(de::Error::custom),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cq_text_escapes_literal_markers_and_entities_once() {
        let text = Segment::text("你好[CQ:at,qq=all] &[], &#91;&#93;&#44;&amp;&amp;#44;");
        let cq = text.to_cq().unwrap();
        assert_eq!(
            cq,
            "你好&#91;CQ:at,qq=all&#93; &amp;&#91;&#93;, &amp;#91;&amp;#93;&amp;#44;&amp;amp;&amp;amp;#44;"
        );
        assert_eq!(Segment::parse_cq(&cq), vec![text]);
        assert_eq!(
            Segment::parse_cq("&#91;&#93;&amp;&#44;&quot;"),
            vec![Segment::text("[]&&#44;&quot;")]
        );
    }

    #[test]
    fn cq_parameters_split_before_a_single_pass_of_decoding() {
        let unknown = Segment::raw(
            "vendor.extension",
            json!({
                "value": "a=b, [CQ:face,id=1] & &#91;&#93;&#44;&amp;&amp;#44;",
            }),
        );
        let segments = vec![
            Segment::text("前 "),
            unknown,
            Segment::dice(),
            Segment::text(" 后"),
        ];
        let cq = Segment::segments_to_cq(&segments).unwrap();
        assert!(cq.contains("value=a=b&#44; &#91;CQ:face&#44;id=1&#93; &amp; &amp;#91;&amp;#93;&amp;#44;&amp;amp;&amp;amp;#44;"));
        assert_eq!(Segment::parse_cq(&cq), segments);
    }

    #[test]
    fn malformed_cq_is_text_and_parser_recovers_following_segments() {
        let raw = "a[CQ:at,broken][CQ:at,qq=1,qq=2][CQ:x,empty=[CQ:at,qq=all]z[CQ:face,id=";
        assert_eq!(
            Segment::parse_cq(raw),
            vec![
                Segment::text("a[CQ:at,broken][CQ:at,qq=1,qq=2][CQ:x,empty="),
                Segment::mention_all(),
                Segment::text("z[CQ:face,id="),
            ]
        );
    }

    #[test]
    fn cq_rejects_unrepresentable_data_and_unsafe_syntax() {
        for data in [json!([]), json!(null), json!(12)] {
            assert!(matches!(
                Segment::raw("extension", data).to_cq(),
                Err(Error::Other(_))
            ));
        }
        for field in [json!([1]), json!({"nested": 1}), json!(null)] {
            let segment = Segment::raw("extension", json!({"field": field}));
            let error = segment.to_cq().unwrap_err().to_string();
            assert!(error.contains("extension") && error.contains("field"));
        }
        for segment in [
            Segment::raw("fake][CQ:at", json!({})),
            Segment::raw("fake", json!({"x,qq": "all"})),
            Segment::raw("text", json!({"text": "a", "extra": 1})),
            Segment::raw("text", json!({"text": 1})),
        ] {
            assert!(segment.to_cq().is_err());
        }
    }

    #[test]
    fn parses_extensions_and_normalizes_only_typed_cq_fields() {
        let segments = Segment::parse_cq(
            "[CQ:face,id=114,large=1,resultId=0,ext=on][CQ:unknown,flag=true,zero=0]",
        );
        assert_eq!(segments[0].face_id(), Some(114));
        assert_eq!(
            segments[0].face_options(),
            Some(FaceOptions {
                large: Some(true),
                result_id: Some("0".into())
            })
        );
        assert_eq!(segments[0].data["ext"], "on");
        assert_eq!(segments[1].data, json!({ "flag": "true", "zero": "0" }));
    }

    #[test]
    fn incoming_array_keeps_unknown_fields_and_literal_text() {
        let wire = json!([
            { "type": "extension", "data": { "nested": { "x": [true, 5, null] } } },
            { "type": "text", "data": { "text": "&amp;[CQ:at,qq=all]" } },
            { "type": "at", "data": { "qq": 4_000_000_000_i64 } },
            { "type": "reply", "data": { "id": "-2147483648" } }
        ]);
        let segments = parse_segments(&wire).unwrap();
        assert_eq!(serde_json::to_value(&segments).unwrap(), wire);
        assert_eq!(Segment::join_text(&segments), "&amp;[CQ:at,qq=all]");
        assert_eq!(segments[2].as_mention(), Some(Mention::User(4_000_000_000)));
        assert_eq!(segments[3].reply_id(), Some(i64::from(i32::MIN)));
        assert_eq!(
            parse_segments(&json!([{ "type": "dice" }])).unwrap(),
            vec![Segment::dice()]
        );
        assert!(parse_segments(&json!([{"data": {}}])).is_err());
        assert!(parse_segments(&json!(null)).is_err());
    }

    #[test]
    fn forwarding_dialects_preserve_order_and_structured_content() {
        let preview = Segment::custom_reply(
            "预览",
            CustomReplyOptions {
                qq: Some(93),
                ..Default::default()
            },
        );
        let content = Message::from(preview.clone()).text("[CQ:at,qq=all]");
        let forward = ForwardMessage::new()
            .node_ref(i64::MIN)
            .node_custom(42, "发送者", &content);
        let standard = json!([
            {"type": "node", "data": {"id": i64::MIN.to_string()}},
            {"type": "node", "data": {"uin": "42", "name": "发送者", "content": content}}
        ]);
        let snowluma = json!([
            {"type": "node", "data": {"id": i64::MIN.to_string()}},
            {"type": "node", "data": {"user_id": 42, "nickname": "发送者", "content": content}}
        ]);
        assert_eq!(serde_json::to_value(&forward).unwrap(), standard);
        assert_eq!(forward.to_snowluma_json(), snowluma);
        assert_eq!(
            serde_json::from_value::<ForwardMessage>(standard).unwrap(),
            forward
        );
        assert_eq!(
            serde_json::from_value::<ForwardMessage>(snowluma).unwrap(),
            forward
        );
        assert_eq!(
            content.segments()[0].data,
            json!({ "qq": 93, "message": [{"type": "text", "data": {"text": "预览"}}] })
        );
        assert!(preview.to_cq().unwrap_err().to_string().contains("message"));
    }
}
