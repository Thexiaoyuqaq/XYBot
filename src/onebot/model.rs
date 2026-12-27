use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::Result;
use crate::message::Message;

use super::message::{Segment, parse_segments};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sender {
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub card: String,

    #[serde(default)]
    pub role: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Sender {
    pub fn display_name(&self) -> &str {
        if self.card.is_empty() {
            &self.nickname
        } else {
            &self.card
        }
    }

    pub fn is_owner(&self) -> bool {
        self.role.as_deref() == Some("owner")
    }

    pub fn is_admin(&self) -> bool {
        matches!(self.role.as_deref(), Some("owner") | Some("admin"))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub size: i64,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub busid: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HonorType {
    Talkative,
    Performer,
    Emotion,
    #[serde(other)]
    Unknown,
}

impl HonorType {
    pub fn zh(&self) -> &'static str {
        match self {
            Self::Talkative => "龙王",
            Self::Performer => "群聊之火",
            Self::Emotion => "快乐源泉",
            Self::Unknown => "未知荣誉",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Anonymous {
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub flag: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LoginInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub nickname: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FriendInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub nickname: String,
    #[serde(default)]
    pub remark: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrangerInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub nickname: String,
    pub sex: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub age: Option<i64>,
    pub remark: Option<String>,
    pub long_nick: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GroupInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    pub group_name: String,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub member_count: i64,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub max_member_count: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GroupMemberInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub nickname: String,
    #[serde(default)]
    pub card: String,
    pub sex: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub age: Option<i64>,
    pub area: Option<String>,
    #[serde(default)]
    pub role: String,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub join_time: i64,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub last_sent_time: i64,

    #[serde(default, deserialize_with = "deserialize_optional_text")]
    pub level: Option<String>,
    pub unfriendly: Option<bool>,
    #[serde(default)]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub title_expire_time: Option<i64>,
    pub card_changeable: Option<bool>,
    #[serde(default)]
    pub is_robot: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupHonorInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    pub current_talkative: Option<CurrentTalkative>,
    pub talkative_list: Option<Vec<HonorMember>>,
    pub performer_list: Option<Vec<HonorMember>>,
    pub legend_list: Option<Vec<HonorMember>>,
    pub strong_newbie_list: Option<Vec<HonorMember>>,
    pub emotion_list: Option<Vec<HonorMember>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentTalkative {
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub nickname: String,
    pub avatar: Option<String>,
    #[serde(deserialize_with = "deserialize_i64")]
    pub day_count: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HonorMember {
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub nickname: String,
    pub avatar: Option<String>,
    pub description: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageIdOut {
    #[serde(deserialize_with = "deserialize_i64")]
    pub message_id: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub type MessageId = MessageIdOut;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MessageContent {
    Segments(Vec<Segment>),
    Cq(String),
}

impl MessageContent {
    pub fn to_message(&self) -> Result<Message> {
        let segments = match self {
            Self::Segments(segments) => segments.clone(),
            Self::Cq(cq) => parse_segments(&Value::String(cq.clone()))?,
        };
        Ok(Message::from_segments(segments))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub message_id: i64,
    pub message: MessageContent,
    pub sender: Option<Sender>,
    pub message_type: Option<String>,
    pub sub_type: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub time: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub real_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub group_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub user_id: Option<i64>,
    pub raw_message: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForwardMessageOut {
    #[serde(deserialize_with = "deserialize_i64")]
    pub message_id: i64,
    pub res_id: Option<String>,
    pub forward_id: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForwardMessageInfo {
    #[serde(alias = "message")]
    pub messages: Vec<ForwardMessageNode>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ForwardMessageNode {
    Message(ForwardedMessage),
    Segment(Segment),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForwardedMessage {
    pub message: MessageContent,
    pub sender: Option<Sender>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub time: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub message_id: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileInfoLike {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub file_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusInfo {
    pub online: bool,
    pub good: bool,

    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub time: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionInfo {
    pub app_name: String,
    #[serde(deserialize_with = "deserialize_text")]
    pub protocol_version: String,
    pub app_version: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityInfo {
    pub yes: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CookiesInfo {
    pub cookies: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsrfTokenInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub token: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialsInfo {
    pub cookies: String,
    #[serde(deserialize_with = "deserialize_i64")]
    pub csrf_token: i64,

    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub token: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl CredentialsInfo {
    pub fn csrf(&self) -> i64 {
        self.token.unwrap_or(self.csrf_token)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileUploadInfo {
    pub file_id: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupFileSystemInfo {
    #[serde(deserialize_with = "deserialize_i64")]
    pub file_count: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub limit_count: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub used_space: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub total_space: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupFiles {
    #[serde(default)]
    pub files: Vec<GroupFile>,
    #[serde(default)]
    pub folders: Vec<GroupFolder>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupFile {
    pub file_id: String,
    pub file_name: String,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub file_size: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub busid: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupFolder {
    pub folder_id: String,
    pub folder_name: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileUrl {
    pub url: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadedFile {
    pub file: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageHistory {
    pub messages: Vec<MessageInfo>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSystemMessage {
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    pub group_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub request_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub requester_uin: Option<i64>,
    pub requester_nick: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub invitor_uin: Option<i64>,
    pub invitor_nick: Option<String>,
    pub message: Option<String>,
    pub checked: Option<bool>,
    pub flag: String,

    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub target_uin: Option<i64>,
    pub target_nick: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawData(pub Value);

impl RawData {
    pub fn value(&self) -> &Value {
        &self.0
    }
}

pub fn message_segments(value: &Value) -> Vec<Segment> {
    parse_segments(value).unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(untagged)]
enum IntegerOrString {
    Integer(i64),
    String(String),
}

impl IntegerOrString {
    fn into_integer<E: serde::de::Error>(self) -> std::result::Result<i64, E> {
        match self {
            Self::Integer(number) => Ok(number),
            Self::String(text) => text.parse().map_err(E::custom),
        }
    }

    fn into_text(self) -> String {
        match self {
            Self::Integer(number) => number.to_string(),
            Self::String(text) => text,
        }
    }
}

fn deserialize_i64<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<i64, D::Error> {
    IntegerOrString::deserialize(d)?.into_integer()
}

fn deserialize_optional_i64<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<i64>, D::Error> {
    Option::<IntegerOrString>::deserialize(d)?
        .map(IntegerOrString::into_integer)
        .transpose()
}

fn deserialize_text<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    IntegerOrString::deserialize(d).map(IntegerOrString::into_text)
}

fn deserialize_optional_text<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    Option::<IntegerOrString>::deserialize(d).map(|value| value.map(IntegerOrString::into_text))
}
