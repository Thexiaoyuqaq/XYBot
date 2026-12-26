use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Result;
use crate::onebot::message::{CustomReplyOptions, FaceOptions, Segment, deserialize_segments};

pub use crate::onebot::message::{ForwardMessage, ForwardNode, Mention};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageFormat {
    #[default]
    Segments,

    Cq,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    segments: Vec<Segment>,
}

impl Message {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_text(text: impl Into<String>) -> Self {
        Self::new().text(text)
    }

    pub fn from_segments(segments: Vec<Segment>) -> Self {
        Self { segments }
    }

    pub fn push(mut self, seg: Segment) -> Self {
        self.segments.push(seg);
        self
    }

    pub fn push_mut(&mut self, seg: Segment) -> &mut Self {
        self.segments.push(seg);
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.segments.push(Segment::text(text));
        self
    }

    pub fn line(self, text: impl Into<String>) -> Self {
        let mut s = text.into();
        s.push('\n');
        self.text(s)
    }

    pub fn mention(self, user_id: i64) -> Self {
        self.push(Segment::mention(user_id))
    }

    pub fn mention_all(self) -> Self {
        self.push(Segment::mention_all())
    }

    pub fn reply(self, message_id: i64) -> Self {
        self.push(Segment::reply(message_id))
    }

    pub fn reply_to(self, message_id: i64, user_id: i64) -> Self {
        self.reply(message_id).mention(user_id).text(" ")
    }

    pub fn quoted(self, message_id: i64) -> Result<Self> {
        if message_id == 0 || i32::try_from(message_id).is_err() {
            return Err(crate::Error::other(
                "引用的消息 ID 必须是非零的有符号 32 位整数",
            ));
        }
        if self.segments.iter().any(|seg| seg.kind == "reply") {
            return Err(crate::Error::other("消息已包含 reply 段，不能重复引用"));
        }

        let mut quoted = self;
        quoted.segments.insert(0, Segment::reply(message_id));
        Ok(quoted)
    }

    pub fn face(self, id: i32) -> Self {
        self.push(Segment::face(id))
    }

    pub fn face_with(self, id: i32, options: FaceOptions) -> Self {
        self.push(Segment::face_with(id, options))
    }

    pub fn image(self, file: impl Into<String>) -> Self {
        self.push(Segment::image(file))
    }

    pub fn image_named(self, file: impl Into<String>, name: impl Into<String>) -> Self {
        self.push(Segment::image_named(file, name))
    }

    pub fn voice(self, file: impl Into<String>) -> Self {
        self.push(Segment::record(file))
    }

    pub fn record(self, file: impl Into<String>) -> Self {
        self.push(Segment::record(file))
    }

    pub fn video(self, file: impl Into<String>) -> Self {
        self.push(Segment::video(file))
    }

    pub fn json_card(self, payload: impl Into<String>) -> Self {
        self.push(Segment::json_card(payload))
    }

    pub fn json_card_value(self, payload: &Value) -> Self {
        self.push(Segment::json_card_value(payload))
    }

    pub fn xml_card(self, payload: impl Into<String>) -> Self {
        self.push(Segment::xml_card(payload))
    }

    pub fn poke(self, user_id: i64) -> Self {
        self.push(Segment::poke(user_id))
    }

    pub fn group_poke(self, user_id: i64, target_id: i64) -> Self {
        self.push(Segment::group_poke(user_id, target_id))
    }

    pub fn dice(self) -> Self {
        self.push(Segment::dice())
    }

    pub fn rps(self) -> Self {
        self.push(Segment::rps())
    }

    pub fn node_ref(self, message_id: i64) -> Self {
        self.push(Segment::node_from(message_id))
    }

    pub fn node_custom(
        self,
        user_id: i64,
        nickname: impl Into<String>,
        content: impl Into<Message>,
    ) -> Self {
        let content = content.into();
        self.push(Segment::node_custom(user_id, nickname, content.segments))
    }

    pub fn custom_reply(self, content: impl Into<Message>, options: CustomReplyOptions) -> Self {
        self.push(Segment::custom_reply(content, options))
    }

    pub fn forward(self, id: impl Into<String>) -> Self {
        self.push(Segment::forward(id))
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn plain_text(&self) -> String {
        Segment::join_text(&self.segments)
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(&self.segments).expect("segments serialize")
    }

    pub fn encode(&self, format: MessageFormat) -> Result<Value> {
        match format {
            MessageFormat::Segments => Ok(self.to_json()),
            MessageFormat::Cq => Ok(Value::String(self.to_cq()?)),
        }
    }

    pub fn to_cq(&self) -> Result<String> {
        Segment::segments_to_cq(&self.segments)
    }
}

impl From<&Message> for Message {
    fn from(message: &Message) -> Self {
        message.clone()
    }
}

impl From<Segment> for Message {
    fn from(seg: Segment) -> Self {
        Self::from_segments(vec![seg])
    }
}

impl From<Vec<Segment>> for Message {
    fn from(segments: Vec<Segment>) -> Self {
        Self::from_segments(segments)
    }
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self::from_text(text)
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self::from_text(text)
    }
}

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.to_cq() {
            Ok(cq) => f.write_str(&cq),
            Err(_) => write!(f, "{}", self.to_json()),
        }
    }
}

impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.segments.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Ok(Self::from_segments(
            deserialize_segments(deserializer).map_err(de::Error::custom)?,
        ))
    }
}

#[macro_export]
macro_rules! msg {
    ($($part:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut message = $crate::message::Message::new();
        $(
            message = $crate::message::Message::push(
                message,
                $crate::message::_into_segment($part),
            );
        )*
        message
    }};
}

#[doc(hidden)]
pub fn _into_segment(part: impl Into<MessagePart>) -> Segment {
    part.into().0
}

#[doc(hidden)]
pub struct MessagePart(pub Segment);

impl From<Segment> for MessagePart {
    fn from(seg: Segment) -> Self {
        Self(seg)
    }
}

impl From<&str> for MessagePart {
    fn from(text: &str) -> Self {
        Self(Segment::text(text))
    }
}

impl From<String> for MessagePart {
    fn from(text: String) -> Self {
        Self(Segment::text(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chain_build_and_encode() {
        let m = Message::new()
            .text("hi ")
            .mention(42)
            .text(" check")
            .image("http://x/y.png");
        assert_eq!(m.plain_text(), "hi  check");
        assert_eq!(
            m.to_cq().unwrap(),
            "hi [CQ:at,qq=42] check[CQ:image,file=http://x/y.png]"
        );
        assert_eq!(m.segments().len(), 4);
        let json = m.encode(MessageFormat::Segments).unwrap();
        assert_eq!(json[1]["type"], "at");
        let cq = m.encode(MessageFormat::Cq).unwrap();
        assert_eq!(
            cq,
            Value::String("hi [CQ:at,qq=42] check[CQ:image,file=http://x/y.png]".into())
        );
    }

    #[test]
    fn literal_text_does_not_parse_cq() {
        let m = Message::from_text("[CQ:at,qq=all]");
        assert_eq!(m.segments().len(), 1);
        assert_eq!(m.segments()[0].kind, "text");
        assert_eq!(m.to_cq().unwrap(), "&#91;CQ:at,qq=all&#93;");
    }

    #[test]
    fn quote_validation() {
        assert!(Message::from_text("x").quoted(0).is_err());
        assert!(Message::from_text("x").quoted(i64::MIN).is_err());
        assert!(
            Message::from_text("x")
                .quoted(i64::from(i32::MAX) + 1)
                .is_err()
        );
        let quoted = Message::from_text("x").quoted(-42).unwrap();
        assert_eq!(quoted.segments()[0].kind, "reply");
        assert!(quoted.quoted(-41).is_err(), "重复引用应被拒绝");
    }

    #[test]
    fn reply_pattern() {
        let m = Message::new().reply_to(1001, 555).text("收到！");
        let cq = m.to_cq().unwrap();
        assert!(cq.starts_with("[CQ:reply,id=1001][CQ:at,qq=555] "));
        assert!(cq.ends_with("收到！"));
    }

    #[test]
    fn serde_roundtrip_from_cq_and_array() {
        let m: Message = serde_json::from_value(json!("a[CQ:face,id=1]b")).unwrap();
        assert_eq!(m.segments().len(), 3);
        let v = serde_json::to_value(&m).unwrap();
        let m2: Message = serde_json::from_value(v).unwrap();
        assert_eq!(m, m2);
    }

    #[test]
    fn msg_macro_mixes_text_and_segments() {
        let m = msg!("你好", Segment::mention(1), " ！");
        assert_eq!(m.segments().len(), 3);
        assert_eq!(m.segments()[0], Segment::text("你好"));
        assert_eq!(m.plain_text(), "你好 ！");
    }
}
