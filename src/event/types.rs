use std::sync::Arc;

use serde::{Deserialize, Deserializer, de};
use serde_json::Value;

use crate::message::Message;
use crate::onebot::event::{
    deserialize_i64, deserialize_nonzero_id, deserialize_optional_i64,
    deserialize_optional_nonzero_id, required_tag,
};
use crate::onebot::message::Segment;
use crate::onebot::model::{Anonymous, FileInfo, HonorType, Sender};

#[derive(Debug, Clone)]
pub struct EventEnvelope {
    pub event: Event,
    pub raw: Arc<Value>,
}

impl EventEnvelope {
    pub fn from_value(raw: Value) -> crate::Result<Self> {
        Ok(Self::decode(raw)?)
    }

    fn decode(raw: Value) -> serde_json::Result<Self> {
        let raw = Arc::new(raw);
        let event = Event::decode(&raw)?;
        Ok(Self { event, raw })
    }
}

impl<'de> Deserialize<'de> for EventEnvelope {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::decode(Value::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EventKind {
    PrivateMessage,
    GroupMessage,
    PrivateMessageSent,
    GroupMessageSent,
    FriendRequest,
    GroupRequest,
    GroupIncrease,
    GroupDecrease,
    GroupAdmin,
    GroupUpload,
    GroupBan,
    GroupRecall,
    FriendRecall,
    FriendAdd,
    Poke,
    LuckyKing,
    GroupHonor,
    GroupCard,
    GroupTitle,
    Essence,
    OfflineFile,
    BotStatus,
    BotOffline,
    Lifecycle,
    Heartbeat,
    Other,
}

impl EventKind {
    pub fn from_notice(notice_type: &str, sub_type: &str) -> Self {
        match notice_type {
            "group_upload" => Self::GroupUpload,
            "group_admin" => Self::GroupAdmin,
            "group_decrease" => Self::GroupDecrease,
            "group_increase" => Self::GroupIncrease,
            "group_ban" => Self::GroupBan,
            "group_recall" => Self::GroupRecall,
            "friend_recall" => Self::FriendRecall,
            "friend_add" => Self::FriendAdd,
            "group_card" => Self::GroupCard,
            "essence" => Self::Essence,
            "offline_file" => Self::OfflineFile,
            "bot_status" => match sub_type {
                "online" | "offline" => Self::BotStatus,
                _ => Self::Other,
            },
            "bot_offline" => Self::BotOffline,
            "poke" | "group_poke" => Self::Poke,
            "notify" => match sub_type {
                "poke" | "group_poke" => Self::Poke,
                "lucky_king" | "luckiest_king" => Self::LuckyKing,
                "honor" => Self::GroupHonor,
                "title" => Self::GroupTitle,
                _ => Self::Other,
            },
            "lifecycle" => Self::Lifecycle,
            "heartbeat" => Self::Heartbeat,
            _ => Self::Other,
        }
    }

    fn classify(raw: &Value, post_type: &str) -> serde_json::Result<Self> {
        Ok(match post_type {
            "message" | "message_sent" => match (post_type, required_tag(raw, "message_type")?) {
                ("message", "private") => Self::PrivateMessage,
                ("message", "group") => Self::GroupMessage,
                ("message_sent", "private") => Self::PrivateMessageSent,
                ("message_sent", "group") => Self::GroupMessageSent,
                _ => Self::Other,
            },
            "request" => match required_tag(raw, "request_type")? {
                "friend" => Self::FriendRequest,
                "group" => Self::GroupRequest,
                _ => Self::Other,
            },
            "notice" => {
                let notice_type = required_tag(raw, "notice_type")?;
                let sub_type = match notice_type {
                    "notify" | "bot_status" => required_tag(raw, "sub_type")?,
                    _ => "",
                };
                Self::from_notice(notice_type, sub_type)
            }
            "meta_event" => match required_tag(raw, "meta_event_type")? {
                "lifecycle" => Self::Lifecycle,
                "heartbeat" => Self::Heartbeat,
                _ => Self::Other,
            },
            _ => Self::Other,
        })
    }
}

pub trait EventPayload: Send + Sync + 'static {
    fn select(event: &Event) -> Option<Arc<Self>>;
}

macro_rules! impl_event_payloads {
    ($($variant:ident($payload:ident)),+ $(,)?) => {
        $(
            impl EventPayload for $payload {
                fn select(event: &Event) -> Option<Arc<Self>> {
                    match event {
                        Event::$variant(payload) => Some(Arc::clone(payload)),
                        _ => None,
                    }
                }
            }
        )+
    };
}

macro_rules! define_event {
    ($($(#[$doc:meta])* $variant:ident($payload:ident)),+ $(,)?) => {

        #[derive(Debug, Clone)]
        #[non_exhaustive]
        pub enum Event {
            $($(#[$doc])* $variant(Arc<$payload>),)+

            Other(Arc<OtherEvent>),
        }

        impl Event {
            fn metadata(&self) -> (Option<i64>, Option<i64>) {
                match self {
                    $(Self::$variant(payload) => (Some(payload.self_id), Some(payload.time)),)+
                    Self::Other(payload) => (payload.self_id, payload.time),
                }
            }
        }

        impl_event_payloads!($($variant($payload),)+ Other(OtherEvent));
    };
}

define_event!(
    PrivateMessage(PrivateMessageEvent),
    GroupMessage(GroupMessageEvent),
    PrivateMessageSent(PrivateMessageSentEvent),
    GroupMessageSent(GroupMessageSentEvent),
    FriendRequest(FriendRequestEvent),
    GroupRequest(GroupRequestEvent),
    GroupMemberChange(GroupMemberChangeEvent),
    GroupAdminChange(GroupAdminChangeEvent),
    GroupUpload(GroupUploadEvent),
    GroupBan(GroupBanEvent),
    MessageRecall(MessageRecallEvent),
    FriendAdd(FriendAddEvent),
    Poke(PokeEvent),
    LuckyKing(LuckyKingEvent),
    GroupHonor(GroupHonorEvent),
    GroupCard(GroupCardEvent),
    GroupTitle(GroupTitleEvent),
    Essence(EssenceEvent),
    OfflineFile(OfflineFileEvent),
    BotStatus(BotStatusEvent),
    BotOffline(BotOfflineEvent),
    Lifecycle(LifecycleEvent),
    Heartbeat(HeartbeatEvent),
);

impl Event {
    pub fn kind(&self) -> EventKind {
        match self {
            Self::PrivateMessage(_) => EventKind::PrivateMessage,
            Self::GroupMessage(_) => EventKind::GroupMessage,
            Self::PrivateMessageSent(_) => EventKind::PrivateMessageSent,
            Self::GroupMessageSent(_) => EventKind::GroupMessageSent,
            Self::FriendRequest(_) => EventKind::FriendRequest,
            Self::GroupRequest(_) => EventKind::GroupRequest,
            Self::GroupMemberChange(payload) => match payload.change {
                MemberChange::Joined => EventKind::GroupIncrease,
                MemberChange::Left => EventKind::GroupDecrease,
            },
            Self::GroupAdminChange(_) => EventKind::GroupAdmin,
            Self::GroupUpload(_) => EventKind::GroupUpload,
            Self::GroupBan(_) => EventKind::GroupBan,
            Self::MessageRecall(payload) => match payload.scope {
                RecallScope::Group => EventKind::GroupRecall,
                RecallScope::Friend => EventKind::FriendRecall,
            },
            Self::FriendAdd(_) => EventKind::FriendAdd,
            Self::Poke(_) => EventKind::Poke,
            Self::LuckyKing(_) => EventKind::LuckyKing,
            Self::GroupHonor(_) => EventKind::GroupHonor,
            Self::GroupCard(_) => EventKind::GroupCard,
            Self::GroupTitle(_) => EventKind::GroupTitle,
            Self::Essence(_) => EventKind::Essence,
            Self::OfflineFile(_) => EventKind::OfflineFile,
            Self::BotStatus(_) => EventKind::BotStatus,
            Self::BotOffline(_) => EventKind::BotOffline,
            Self::Lifecycle(_) => EventKind::Lifecycle,
            Self::Heartbeat(_) => EventKind::Heartbeat,
            Self::Other(_) => EventKind::Other,
        }
    }

    pub fn self_id(&self) -> Option<i64> {
        self.metadata().0
    }

    pub fn time(&self) -> Option<i64> {
        self.metadata().1
    }

    fn decode(raw: &Arc<Value>) -> serde_json::Result<Self> {
        let post_type = required_tag(raw, "post_type")?;
        match EventKind::classify(raw, post_type)? {
            EventKind::PrivateMessage => decode_payload(raw, Self::PrivateMessage),
            EventKind::GroupMessage => decode_payload(raw, Self::GroupMessage),
            EventKind::PrivateMessageSent => decode_payload(raw, Self::PrivateMessageSent),
            EventKind::GroupMessageSent => decode_payload(raw, Self::GroupMessageSent),
            EventKind::FriendRequest => decode_payload(raw, Self::FriendRequest),
            EventKind::GroupRequest => decode_payload(raw, Self::GroupRequest),
            EventKind::GroupIncrease | EventKind::GroupDecrease => {
                decode_payload(raw, Self::GroupMemberChange)
            }
            EventKind::GroupAdmin => decode_payload(raw, Self::GroupAdminChange),
            EventKind::GroupUpload => decode_payload(raw, Self::GroupUpload),
            EventKind::GroupBan => decode_payload(raw, Self::GroupBan),
            EventKind::GroupRecall | EventKind::FriendRecall => {
                let recall = MessageRecallEvent::deserialize(raw.as_ref())?;
                if recall.scope == RecallScope::Group && recall.group_id.is_none() {
                    return Err(de::Error::missing_field("group_id"));
                }
                Ok(Self::MessageRecall(Arc::new(recall)))
            }
            EventKind::FriendAdd => decode_payload(raw, Self::FriendAdd),
            EventKind::Poke => decode_payload(raw, Self::Poke),
            EventKind::LuckyKing => decode_payload(raw, Self::LuckyKing),
            EventKind::GroupHonor => decode_payload(raw, Self::GroupHonor),
            EventKind::GroupCard => decode_payload(raw, Self::GroupCard),
            EventKind::GroupTitle => decode_payload(raw, Self::GroupTitle),
            EventKind::Essence => decode_payload(raw, Self::Essence),
            EventKind::OfflineFile => decode_payload(raw, Self::OfflineFile),
            EventKind::BotStatus => decode_payload(raw, Self::BotStatus),
            EventKind::BotOffline => decode_payload(raw, Self::BotOffline),
            EventKind::Lifecycle => decode_payload(raw, Self::Lifecycle),
            EventKind::Heartbeat => decode_payload(raw, Self::Heartbeat),
            EventKind::Other => Ok(Self::Other(Arc::new(OtherEvent {
                time: raw
                    .get("time")
                    .and_then(|value| deserialize_i64(value).ok()),
                self_id: raw
                    .get("self_id")
                    .and_then(|value| deserialize_i64(value).ok()),
                post_type: post_type.to_owned(),
                raw: Arc::clone(raw),
            }))),
        }
    }
}

fn decode_payload<T: de::DeserializeOwned>(
    raw: &Value,
    wrap: impl FnOnce(Arc<T>) -> Event,
) -> serde_json::Result<Event> {
    Ok(wrap(Arc::new(T::deserialize(raw)?)))
}

#[derive(Debug, Clone)]
pub struct OtherEvent {
    pub time: Option<i64>,
    pub self_id: Option<i64>,
    pub post_type: String,
    pub raw: Arc<Value>,
}

macro_rules! message_payload {
    ($(#[$doc:meta])* $payload:ident { $($specific_fields:tt)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Deserialize)]
        pub struct $payload {
            #[serde(deserialize_with = "deserialize_i64")]
            pub time: i64,
            #[serde(deserialize_with = "deserialize_i64")]
            pub self_id: i64,
            #[serde(deserialize_with = "deserialize_i64")]
            pub message_id: i64,
            #[serde(default, deserialize_with = "deserialize_optional_i64")]
            pub message_seq: Option<i64>,
            #[serde(deserialize_with = "deserialize_i64")]
            pub user_id: i64,
            #[serde(default)]
            pub sub_type: String,
            pub message: Message,

            #[serde(default)]
            pub raw_message: String,
            #[serde(default)]
            pub sender: Sender,
            #[serde(default, deserialize_with = "deserialize_optional_i64")]
            pub font: Option<i64>,
            $($specific_fields)*
        }

        impl $payload {

            pub fn text(&self) -> String {
                self.message.plain_text()
            }


            pub fn segments(&self) -> &[Segment] {
                self.message.segments()
            }
        }
    };
}

message_payload! {

    PrivateMessageEvent {

        #[serde(default)]
        pub auto_reply: bool,
    }
}

message_payload! {

    GroupMessageEvent {
        #[serde(deserialize_with = "deserialize_i64")]
        pub group_id: i64,
        pub anonymous: Option<Anonymous>,
    }
}

message_payload! {

    PrivateMessageSentEvent {

        #[serde(default)]
        pub auto_reply: bool,

        #[serde(default, deserialize_with = "deserialize_optional_i64")]
        pub target_id: Option<i64>,
    }
}

message_payload! {

    GroupMessageSentEvent {
        #[serde(deserialize_with = "deserialize_i64")]
        pub group_id: i64,
        pub anonymous: Option<Anonymous>,
    }
}

impl GroupMessageEvent {
    pub fn is_anonymous(&self) -> bool {
        self.anonymous.is_some()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct FriendRequestEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: Option<String>,
    #[serde(default)]
    pub comment: String,
    pub flag: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupRequestEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,

    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub invited_id: Option<i64>,
    pub sub_type: GroupRequestType,
    #[serde(default)]
    pub comment: String,
    pub flag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupRequestType {
    Apply,
    Invite,
    Unknown(String),
}

impl GroupRequestType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Apply => "add",
            Self::Invite => "invite",
            Self::Unknown(value) => value,
        }
    }
}

impl<'de> Deserialize<'de> for GroupRequestType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "add" => Self::Apply,
            "invite" => Self::Invite,
            _ => Self::Unknown(value),
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupMemberChangeEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    #[serde(default, deserialize_with = "deserialize_optional_nonzero_id")]
    pub operator_id: Option<i64>,

    #[serde(default, deserialize_with = "deserialize_optional_nonzero_id")]
    pub invitor_id: Option<i64>,
    pub invitor_status: Option<GroupIdentityStatus>,
    #[serde(rename = "notice_type")]
    pub change: MemberChange,

    pub sub_type: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum MemberChange {
    #[serde(rename = "group_increase")]
    Joined,
    #[serde(rename = "group_decrease")]
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupIdentityStatus {
    Known,

    Unknown,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupAdminChangeEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: String,
    pub reason: Option<String>,
}

impl GroupAdminChangeEvent {
    pub fn promoted(&self) -> Option<bool> {
        match self.sub_type.as_str() {
            "set" => Some(true),
            "unset" => Some(false),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupUploadEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub file: FileInfo,
    pub sub_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupBanEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,

    #[serde(deserialize_with = "deserialize_nonzero_id")]
    pub user_id: Option<i64>,
    #[serde(deserialize_with = "deserialize_i64")]
    pub operator_id: i64,

    #[serde(deserialize_with = "deserialize_i64")]
    pub duration: i64,
    pub sub_type: String,
    pub reason: Option<String>,
}

impl GroupBanEvent {
    pub fn is_ban(&self) -> bool {
        self.sub_type == "ban"
    }

    pub fn is_whole(&self) -> bool {
        self.user_id.is_none()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageRecallEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub group_id: Option<i64>,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    #[serde(default, deserialize_with = "deserialize_optional_nonzero_id")]
    pub operator_id: Option<i64>,
    #[serde(deserialize_with = "deserialize_i64")]
    pub message_id: i64,
    #[serde(rename = "notice_type")]
    pub scope: RecallScope,
    pub sub_type: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum RecallScope {
    #[serde(rename = "group_recall")]
    Group,
    #[serde(rename = "friend_recall")]
    Friend,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FriendAddEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PokeEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,

    #[serde(default, deserialize_with = "deserialize_optional_nonzero_id")]
    pub group_id: Option<i64>,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub target_id: i64,
    pub sub_type: Option<String>,
    pub action: Option<String>,
    pub suffix: Option<String>,
}

impl PokeEvent {
    pub fn pokes_me(&self) -> bool {
        self.target_id == self.self_id
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LuckyKingEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,

    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,

    #[serde(deserialize_with = "deserialize_i64")]
    pub target_id: i64,
    pub sub_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupHonorEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: String,
    pub honor_type: HonorType,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupCardEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: Option<String>,
    pub card_new: String,
    pub card_old: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupTitleEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: String,
    pub title: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EssenceEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub group_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub message_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub sender_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub operator_id: i64,
    pub sub_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OfflineFileEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: Option<String>,
    pub file: OfflineFileInfo,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OfflineFileInfo {
    pub name: String,
    #[serde(deserialize_with = "deserialize_i64")]
    pub size: i64,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BotStatusEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub user_id: i64,
    pub sub_type: BotStatusSubType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotStatusSubType {
    Online,
    Offline,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BotOfflineEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,
    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub user_id: Option<i64>,
    pub sub_type: Option<String>,
    pub reason: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LifecycleEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,

    pub sub_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HeartbeatEvent {
    #[serde(deserialize_with = "deserialize_i64")]
    pub time: i64,
    #[serde(deserialize_with = "deserialize_i64")]
    pub self_id: i64,

    #[serde(default, deserialize_with = "deserialize_optional_i64")]
    pub interval: Option<i64>,

    pub status: Option<Value>,
}
