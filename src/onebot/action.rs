use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::Result;
use crate::message::{Message, MessageFormat};

use super::message::ForwardMessage;
use super::model::{
    Anonymous, CapabilityInfo, CookiesInfo, CredentialsInfo, CsrfTokenInfo, DownloadedFile,
    FileInfoLike, FileUploadInfo, FileUrl, ForwardMessageInfo, ForwardMessageOut, FriendInfo,
    GroupFileSystemInfo, GroupFiles, GroupHonorInfo, GroupInfo, GroupMemberInfo,
    GroupSystemMessage, LoginInfo, MessageHistory, MessageIdOut, MessageInfo, RawData, StatusInfo,
    StrangerInfo, VersionInfo,
};
use super::response::ApiResponse;

pub trait ApiAction {
    const NAME: &'static str;
    type Output: DeserializeOwned;

    fn params(&self) -> Result<Value>;

    fn decode(response: ApiResponse) -> Result<Self::Output> {
        response.data_as()
    }

    fn to_action(&self) -> Result<Action> {
        Ok(Action::new(Self::NAME, self.params()?))
    }
}

#[derive(Debug, Clone)]
pub struct Action {
    pub action: String,
    pub params: Value,
    pub echo: Option<String>,
}

impl Action {
    pub fn new(action: impl Into<String>, params: Value) -> Self {
        Self {
            action: action.into(),
            params,
            echo: None,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"action": self.action, "params": self.params, "echo": self.echo})
    }

    pub fn custom(action: impl Into<String>, params: Value) -> Self {
        Self::new(action, params)
    }
}

fn decode_empty(response: ApiResponse) -> Result<()> {
    response.into_data().map(|_| ())
}

fn decode_upload(response: ApiResponse) -> Result<FileUploadInfo> {
    response
        .data_as::<Option<FileUploadInfo>>()
        .map(Option::unwrap_or_default)
}

macro_rules! api_action {
    ($(#[$meta:meta])* $name:ident ($wire:literal) -> () { $($fields:tt)* }) => {
        api_action!(@define $(#[$meta])* $name ($wire) -> () { $($fields)* } => decode_empty);
    };
    ($(#[$meta:meta])* $name:ident ($wire:literal) -> $output:ty { $($fields:tt)* } $(=> $decode:path)?) => {
        api_action!(@define $(#[$meta])* $name ($wire) -> $output { $($fields)* } $(=> $decode)?);
    };
    (@define $(#[$meta:meta])* $name:ident ($wire:literal) -> $output:ty {
        $($(#[$field_meta:meta])* $field:ident : $kind:ty),* $(,)?
    } $(=> $decode:path)?) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Serialize)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: $kind,)*
        }

        impl ApiAction for $name {
            const NAME: &'static str = $wire;
            type Output = $output;

            fn params(&self) -> Result<Value> {
                Ok(serde_json::to_value(self)?)
            }

            $(fn decode(response: ApiResponse) -> Result<Self::Output> {
                $decode(response)
            })?
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageTarget {
    Group(i64),
    Private(i64),
}

#[derive(Debug, Clone)]
pub enum MessagePayload {
    Built {
        message: Message,
        format: MessageFormat,
    },

    LiteralText(String),
}

impl MessagePayload {
    pub fn new(message: impl Into<Message>, format: MessageFormat) -> Self {
        Self::Built {
            message: message.into(),
            format,
        }
    }

    fn encode(&self) -> Result<(Value, bool)> {
        match self {
            Self::Built { message, format } => Ok((message.encode(*format)?, false)),
            Self::LiteralText(text) => Ok((Value::String(text.clone()), true)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SendPrivateMsg {
    pub user_id: i64,
    pub message: MessagePayload,
}

impl ApiAction for SendPrivateMsg {
    const NAME: &'static str = "send_private_msg";
    type Output = MessageIdOut;

    fn params(&self) -> Result<Value> {
        let (message, auto_escape) = self.message.encode()?;
        Ok(json!({ "user_id": self.user_id, "message": message, "auto_escape": auto_escape }))
    }
}

#[derive(Debug, Clone)]
pub struct SendGroupMsg {
    pub group_id: i64,
    pub message: MessagePayload,
}

impl ApiAction for SendGroupMsg {
    const NAME: &'static str = "send_group_msg";
    type Output = MessageIdOut;

    fn params(&self) -> Result<Value> {
        let (message, auto_escape) = self.message.encode()?;
        Ok(json!({ "group_id": self.group_id, "message": message, "auto_escape": auto_escape }))
    }
}

#[derive(Debug, Clone)]
pub struct SendMsg {
    pub target: MessageTarget,
    pub message: MessagePayload,
}

impl ApiAction for SendMsg {
    const NAME: &'static str = "send_msg";
    type Output = MessageIdOut;

    fn params(&self) -> Result<Value> {
        let (message, auto_escape) = self.message.encode()?;
        let mut params = json!({ "message": message, "auto_escape": auto_escape });
        match self.target {
            MessageTarget::Group(id) => {
                params["message_type"] = json!("group");
                params["group_id"] = json!(id);
            }
            MessageTarget::Private(id) => {
                params["message_type"] = json!("private");
                params["user_id"] = json!(id);
            }
        }
        Ok(params)
    }
}

api_action!(

    DeleteMsg("delete_msg") -> () { message_id: i64 }
);
api_action!(

    GetMsg("get_msg") -> MessageInfo { message_id: i64 }
);
api_action!(

    GetForwardMsg("get_forward_msg") -> ForwardMessageInfo { id: String }
);
api_action!(

    SendLike("send_like") -> () { user_id: i64, times: i32 }
);
api_action!(

    SetGroupKick("set_group_kick") -> () { group_id: i64, user_id: i64, reject_add_request: bool }
);
api_action!(

    SetGroupBan("set_group_ban") -> () { group_id: i64, user_id: i64, duration: i64 }
);

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum AnonymousBanTarget {
    User { anonymous: Anonymous },
    Flag { anonymous_flag: String },
}

api_action!(

    SetGroupAnonymousBan("set_group_anonymous_ban") -> () {
        group_id: i64,
        #[serde(flatten)]
        target: AnonymousBanTarget,
        duration: i64,
    }
);
api_action!(

    SetGroupWholeBan("set_group_whole_ban") -> () { group_id: i64, enable: bool }
);
api_action!(

    SetGroupAdmin("set_group_admin") -> () { group_id: i64, user_id: i64, enable: bool }
);
api_action!(

    SetGroupAnonymous("set_group_anonymous") -> () { group_id: i64, enable: bool }
);
api_action!(

    SetGroupCard("set_group_card") -> () { group_id: i64, user_id: i64, card: String }
);
api_action!(

    SetGroupName("set_group_name") -> () { group_id: i64, group_name: String }
);
api_action!(

    SetGroupLeave("set_group_leave") -> () {
        group_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        is_dismiss: Option<bool>,
    }
);
api_action!(

    SetGroupSpecialTitle("set_group_special_title") -> () {
        group_id: i64,
        user_id: i64,
        special_title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration: Option<i64>,
    }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupRequestType {
    Add,
    Invite,
}

api_action!(

    SetFriendAddRequest("set_friend_add_request") -> () {
        flag: String,
        approve: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        remark: Option<String>,
    }
);
api_action!(

    SetGroupAddRequest("set_group_add_request") -> () {
        flag: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sub_type: Option<GroupRequestType>,
        approve: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    }
);
api_action!(

    GetLoginInfo("get_login_info") -> LoginInfo {}
);
api_action!(

    GetStrangerInfo("get_stranger_info") -> StrangerInfo {
        user_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        no_cache: Option<bool>,
    }
);
api_action!(

    GetFriendList("get_friend_list") -> Vec<FriendInfo> {
        #[serde(skip_serializing_if = "Option::is_none")]
        with_profile: Option<bool>,
    }
);
api_action!(

    GetGroupInfo("get_group_info") -> GroupInfo { group_id: i64, no_cache: bool }
);
api_action!(

    GetGroupList("get_group_list") -> Vec<GroupInfo> {
        #[serde(skip_serializing_if = "Option::is_none")]
        no_cache: Option<bool>,
    }
);
api_action!(

    GetGroupMemberInfo("get_group_member_info") -> GroupMemberInfo { group_id: i64, user_id: i64, no_cache: bool }
);
api_action!(

    GetGroupMemberList("get_group_member_list") -> Vec<GroupMemberInfo> {
        group_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        no_cache: Option<bool>,
    }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupHonorType {
    Talkative,
    Performer,
    Legend,
    StrongNewbie,
    Emotion,
    All,
}

api_action!(

    GetGroupHonorInfo("get_group_honor_info") -> GroupHonorInfo {
        group_id: i64,
        #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
        honor_type: Option<GroupHonorType>,
    }
);
api_action!(

    GetCookies("get_cookies") -> CookiesInfo {
        #[serde(skip_serializing_if = "Option::is_none")]
        domain: Option<String>,
    }
);
api_action!(

    GetCsrfToken("get_csrf_token") -> CsrfTokenInfo {}
);
api_action!(

    GetCredentials("get_credentials") -> CredentialsInfo {
        #[serde(skip_serializing_if = "Option::is_none")]
        domain: Option<String>,
    }
);

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum MediaFile {
    File { file: String },
    FileId { file_id: String },
}

impl MediaFile {
    pub fn file(file: impl Into<String>) -> Self {
        Self::File { file: file.into() }
    }

    pub fn id(file_id: impl Into<String>) -> Self {
        Self::FileId {
            file_id: file_id.into(),
        }
    }
}

api_action!(

    GetRecord("get_record") -> FileInfoLike {
        #[serde(flatten)]
        file: MediaFile,
        #[serde(skip_serializing_if = "Option::is_none")]
        out_format: Option<String>,
    }
);
api_action!(

    GetImage("get_image") -> FileInfoLike { #[serde(flatten)] file: MediaFile }
);
api_action!(

    CanSendImage("can_send_image") -> CapabilityInfo {}
);
api_action!(

    CanSendRecord("can_send_record") -> CapabilityInfo {}
);
api_action!(

    GetStatus("get_status") -> StatusInfo {}
);
api_action!(

    GetVersionInfo("get_version_info") -> VersionInfo {}
);
api_action!(

    SetRestart("set_restart") -> () {
        #[serde(skip_serializing_if = "Option::is_none")]
        delay: Option<u64>,
    }
);
api_action!(

    CleanCache("clean_cache") -> () {}
);

#[derive(Debug, Clone, Default, Serialize)]
pub struct ForwardPreview {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub news: Option<Vec<ForwardPreviewLine>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ForwardPreviewLine {
    pub text: String,
}

struct SnowLumaForward<'a>(&'a ForwardMessage);

impl Serialize for SnowLumaForward<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.0.to_snowluma_json().serialize(serializer)
    }
}

api_action!(

    SendGroupForwardMsg("send_group_forward_msg") -> ForwardMessageOut {
        group_id: i64,
        #[serde(serialize_with = "serialize_snowluma_forward")]
        messages: ForwardMessage,
        #[serde(flatten)]
        preview: ForwardPreview,
    }
);
api_action!(

    SendPrivateForwardMsg("send_private_forward_msg") -> ForwardMessageOut {
        user_id: i64,
        #[serde(serialize_with = "serialize_snowluma_forward")]
        messages: ForwardMessage,
        #[serde(flatten)]
        preview: ForwardPreview,
    }
);

fn serialize_snowluma_forward<S: serde::Serializer>(
    value: &ForwardMessage,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    SnowLumaForward(value).serialize(serializer)
}
api_action!(

    GetForwardMsgByMessageId("get_forward_msg") -> ForwardMessageInfo { message_id: i64 }
);
api_action!(

    SetGroupAddRequestByType("set_group_add_request") -> () {
        flag: String,
        #[serde(rename = "type")]
        request_type: GroupRequestType,
        approve: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    }
);
api_action!(

    GetGroupSystemMsg("get_group_system_msg") -> Vec<GroupSystemMessage> {
        #[serde(skip_serializing_if = "Option::is_none")]
        group_id: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        only_pending: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
    }
);
api_action!(

    UploadGroupFile("upload_group_file") -> FileUploadInfo {
        group_id: i64,
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        folder_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        upload_file: Option<bool>,
    } => decode_upload
);
api_action!(

    UploadPrivateFile("upload_private_file") -> FileUploadInfo {
        user_id: i64,
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        upload_file: Option<bool>,
    } => decode_upload
);
api_action!(

    GetGroupFileUrl("get_group_file_url") -> FileUrl {
        group_id: i64,
        file_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        busid: Option<i64>,
    }
);
api_action!(

    GetPrivateFileUrl("get_private_file_url") -> FileUrl { user_id: i64, file_id: String, file_hash: String }
);
api_action!(

    GetGroupFileSystemInfo("get_group_file_system_info") -> GroupFileSystemInfo { group_id: i64 }
);
api_action!(

    GetGroupRootFiles("get_group_root_files") -> GroupFiles { group_id: i64 }
);
api_action!(

    DeleteGroupFile("delete_group_file") -> () { group_id: i64, file_id: String }
);
api_action!(

    MoveGroupFile("move_group_file") -> () { group_id: i64, file_id: String, parent_directory: String, target_directory: String }
);
api_action!(

    CreateGroupFileFolder("create_group_file_folder") -> () {
        group_id: i64,
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        parent_id: Option<String>,
    }
);
api_action!(

    DeleteGroupFileFolder("delete_group_file_folder") -> () { group_id: i64, folder_id: String }
);

#[derive(Debug, Clone, Default, Serialize)]
pub struct HistoryOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub reverse_order: Option<bool>,
}

api_action!(

    GetGroupMsgHistory("get_group_msg_history") -> MessageHistory { group_id: i64, #[serde(flatten)] history: HistoryOptions }
);
api_action!(

    GetFriendMsgHistory("get_friend_msg_history") -> MessageHistory { user_id: i64, #[serde(flatten)] history: HistoryOptions }
);
api_action!(

    MarkMsgAsRead("mark_msg_as_read") -> () {
        message_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        target_id: Option<i64>,
    }
);
api_action!(

    MarkGroupMsgAsRead("mark_group_msg_as_read") -> () {
        message_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        group_id: Option<i64>,
    }
);
api_action!(

    MarkPrivateMsgAsRead("mark_private_msg_as_read") -> () {
        message_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        user_id: Option<i64>,
    }
);
api_action!(

    GroupPoke("group_poke") -> () { group_id: i64, user_id: i64 }
);
api_action!(

    FriendPoke("friend_poke") -> () {
        user_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        target_id: Option<i64>,
    }
);
api_action!(

    SendGroupSign("send_group_sign") -> () { group_id: i64 }
);
api_action!(

    SetFriendRemark("set_friend_remark") -> () { user_id: i64, remark: String }
);
api_action!(

    GetFile("get_file") -> FileInfoLike { file: String }
);
api_action!(

    GetEssenceMsgList("get_essence_msg_list") -> Vec<RawData> { group_id: i64 }
);
api_action!(

    SetEssenceMsg("set_essence_msg") -> () { message_id: i64 }
);
api_action!(

    DeleteEssenceMsg("delete_essence_msg") -> () { message_id: i64 }
);
api_action!(

    ReloadEventFilter("reload_event_filter") -> () {}
);

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum DownloadSource {
    Url { url: String },
    Base64 { base64: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum DownloadHeaders {
    Text(String),
    Lines(Vec<String>),
}

api_action!(

    DownloadFile("download_file") -> DownloadedFile {
        #[serde(flatten)]
        source: DownloadSource,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        headers: Option<DownloadHeaders>,
    }
);
api_action!(

    HandleQuickOperation(".handle_quick_operation") -> () { context: Map<String, Value>, operation: Map<String, Value> }
);
api_action!(

    UploadForwardMsg("upload_forward_msg") -> ForwardMessageOut {
        #[serde(serialize_with = "serialize_snowluma_forward")]
        messages: ForwardMessage,
        #[serde(flatten)]
        preview: ForwardPreview,
    }
);
api_action!(

    SendForwardMsg("send_forward_msg") -> ForwardMessageOut {
        #[serde(flatten)]
        target: ForwardTarget,
        #[serde(serialize_with = "serialize_snowluma_forward")]
        messages: ForwardMessage,
        #[serde(flatten)]
        preview: ForwardPreview,
    }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "message_type", rename_all = "lowercase")]
pub enum ForwardTarget {
    Group {
        #[serde(rename = "group_id")]
        id: i64,
    },
    Private {
        #[serde(rename = "user_id")]
        id: i64,
    },
}

api_action!(

    GetGroupShareLink("get_group_share_link") -> FileUrl {
        group_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        need_short_url: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        src_id: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        additional_param: Option<String>,
    }
);

#[derive(Debug, Clone, Default, Serialize)]
pub struct GroupFolderSelector {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

api_action!(

    GetGroupFilesByFolder("get_group_files_by_folder") -> GroupFiles {
        group_id: i64,
        #[serde(flatten)]
        folder: GroupFolderSelector,
    }
);

#[derive(Debug, Clone, Serialize)]
pub struct RenameFolderName {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_folder_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

api_action!(

    RenameGroupFileFolder("rename_group_file_folder") -> () {
        group_id: i64,
        folder_id: String,
        #[serde(flatten)]
        rename: RenameFolderName,
    }
);

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeleteFriendOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<bool>,
}

api_action!(

    DeleteFriend("delete_friend") -> () {
        user_id: i64,
        #[serde(flatten)]
        options: DeleteFriendOptions,
    }
);

macro_rules! raw_actions {
    ($($method:ident : $typed:ident ($($field:ident : $kind:ident),*);)+) => {
        impl Action {
            $(#[doc = concat!("构造 `", stringify!($method), "` 原始动作。")]
            pub fn $method($($field: raw_actions!(@type $kind)),*) -> Self {
                #[allow(unused_mut)]
                let mut params = Map::new();
                $(params.insert(stringify!($field).into(), raw_actions!(@value $kind $field));)*
                Self::new($typed::NAME, Value::Object(params))
            })+
        }
    };
    (@type i64) => { i64 };
    (@type i32) => { i32 };
    (@type bool) => { bool };
    (@type string) => { impl Into<String> };
    (@type Value) => { Value };
    (@value i64 $field:ident) => { json!($field) };
    (@value i32 $field:ident) => { json!($field) };
    (@value bool $field:ident) => { json!($field) };
    (@value string $field:ident) => { Value::String($field.into()) };
    (@value Value $field:ident) => { $field };
}

raw_actions! {
    send_group_msg: SendGroupMsg(group_id: i64, message: Value, auto_escape: bool);
    send_private_msg: SendPrivateMsg(user_id: i64, message: Value, auto_escape: bool);
    send_group_forward_msg: SendGroupForwardMsg(group_id: i64, messages: Value);
    send_private_forward_msg: SendPrivateForwardMsg(user_id: i64, messages: Value);
    delete_msg: DeleteMsg(message_id: i64);
    get_msg: GetMsg(message_id: i64);
    get_forward_msg: GetForwardMsg(id: string);
    mark_msg_as_read: MarkMsgAsRead(message_id: i64);
    group_poke: GroupPoke(group_id: i64, user_id: i64);
    get_login_info: GetLoginInfo();
    get_friend_list: GetFriendList();
    get_stranger_info: GetStrangerInfo(user_id: i64, no_cache: bool);
    get_group_list: GetGroupList();
    get_group_info: GetGroupInfo(group_id: i64, no_cache: bool);
    get_group_member_list: GetGroupMemberList(group_id: i64);
    get_group_member_info: GetGroupMemberInfo(group_id: i64, user_id: i64, no_cache: bool);
    get_version_info: GetVersionInfo();
    get_image: GetImage(file: string);
    get_record: GetRecord(out_format: string, file: string);
    get_file: GetFile(file: string);
    set_group_kick: SetGroupKick(group_id: i64, user_id: i64, reject_add_request: bool);
    set_group_ban: SetGroupBan(group_id: i64, user_id: i64, duration: i64);
    set_group_whole_ban: SetGroupWholeBan(group_id: i64, enable: bool);
    set_group_admin: SetGroupAdmin(group_id: i64, user_id: i64, enable: bool);
    set_group_anonymous_ban: SetGroupAnonymousBan(group_id: i64, anonymous_flag: string, duration: i64);
    set_group_card: SetGroupCard(group_id: i64, user_id: i64, card: string);
    set_group_special_title: SetGroupSpecialTitle(group_id: i64, user_id: i64, special_title: string);
    send_group_sign: SendGroupSign(group_id: i64);
    set_group_anonymous: SetGroupAnonymous(group_id: i64, enable: bool);
    set_group_leave: SetGroupLeave(group_id: i64, is_dismiss: bool);
    set_friend_remark: SetFriendRemark(user_id: i64, remark: string);
    delete_friend: DeleteFriend(user_id: i64);
    get_cookies: GetCookies(domain: string);
    get_csrf_token: GetCsrfToken();
    get_essence_msg_list: GetEssenceMsgList(group_id: i64);
    set_essence_msg: SetEssenceMsg(message_id: i64);
    delete_essence_msg: DeleteEssenceMsg(message_id: i64);
    send_like: SendLike(user_id: i64, times: i32);
    reload_event_filter: ReloadEventFilter();
}

impl Action {
    pub fn set_friend_add_request(
        flag: impl Into<String>,
        approve: bool,
        remark: Option<String>,
    ) -> Self {
        let mut params = json!({ "flag": Into::<String>::into(flag), "approve": approve });
        if let Some(remark) = remark {
            params["remark"] = json!(remark);
        }
        Self::new(SetFriendAddRequest::NAME, params)
    }

    pub fn set_group_add_request(
        flag: impl Into<String>,
        sub_type: impl Into<String>,
        approve: bool,
        reason: Option<String>,
    ) -> Self {
        let mut params = json!({
            "flag": Into::<String>::into(flag),
            "sub_type": Into::<String>::into(sub_type),
            "approve": approve,
        });
        if let Some(reason) = reason.filter(|_| !approve) {
            params["reason"] = json!(reason);
        }
        Self::new(SetGroupAddRequest::NAME, params)
    }

    pub fn download_file(url: impl Into<String>, headers: Option<Value>) -> Self {
        let mut params = json!({ "url": Into::<String>::into(url) });
        if let Some(headers) = headers {
            params["headers"] = headers;
        }
        Self::new(DownloadFile::NAME, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::onebot::model::ForwardMessageNode;
    use crate::onebot::response::ApiResponse;
    use serde_json::json;

    fn decode<A: ApiAction>(_action: &A, reply: Value) -> Result<A::Output> {
        A::decode(ApiResponse::parse(&reply)?)
    }

    #[test]
    fn ids_and_forward_resource_names_are_exact() {
        let id = -9_007_199_254_740_993_i64;
        assert_eq!(
            DeleteMsg { message_id: id }.params().unwrap(),
            json!({"message_id": id})
        );
        assert_eq!(
            GetMsg { message_id: id }.params().unwrap(),
            json!({"message_id": id})
        );
        assert_eq!(
            GetForwardMsg {
                id: "opaque:/res=1".into()
            }
            .params()
            .unwrap(),
            json!({"id": "opaque:/res=1"})
        );
        assert_eq!(
            GetForwardMsgByMessageId { message_id: id }
                .params()
                .unwrap(),
            json!({"message_id": id})
        );
        assert_eq!(
            Action::get_forward_msg("opaque:/res=1").params,
            json!({"id": "opaque:/res=1"})
        );
        assert_eq!(Action::delete_msg(id).params, json!({"message_id": id}));
        assert_eq!(
            Action::send_like(-42, 10).params,
            json!({"user_id": -42, "times": 10})
        );
    }

    #[test]
    fn audio_and_capability_parameters_follow_the_wire_contract() {
        assert_eq!(
            GetRecord {
                file: MediaFile::file("abc.amr"),
                out_format: Some("mp3".into())
            }
            .params()
            .unwrap(),
            json!({"file": "abc.amr", "out_format": "mp3"})
        );
        assert_eq!(
            GetRecord {
                file: MediaFile::id("cached-1"),
                out_format: None
            }
            .params()
            .unwrap(),
            json!({"file_id": "cached-1"})
        );
        assert_eq!(
            Action::get_record("mp3", "abc.amr").params,
            json!({"file": "abc.amr", "out_format": "mp3"})
        );
        assert_eq!(
            GetImage {
                file: MediaFile::file("abc.png")
            }
            .params()
            .unwrap(),
            json!({"file": "abc.png"})
        );
        assert_eq!(GetCookies { domain: None }.params().unwrap(), json!({}));
        assert_eq!(
            GetCredentials {
                domain: Some("qun.qq.com".into())
            }
            .params()
            .unwrap(),
            json!({"domain": "qun.qq.com"})
        );
        assert_eq!(GetCsrfToken {}.params().unwrap(), json!({}));
        assert_eq!(CanSendRecord {}.params().unwrap(), json!({}));
        assert_eq!(GetStatus {}.params().unwrap(), json!({}));
        assert_eq!(GetVersionInfo {}.params().unwrap(), json!({}));
        assert_eq!(
            SetRestart { delay: Some(250) }.params().unwrap(),
            json!({"delay": 250})
        );
        assert_eq!(CleanCache {}.params().unwrap(), json!({}));
    }

    #[test]
    fn request_bodies_use_v11_names_and_preserve_legacy_rules() {
        let add = SetGroupAddRequest {
            flag: "flag".into(),
            sub_type: Some(GroupRequestType::Invite),
            approve: true,
            reason: None,
        };
        assert_eq!(
            add.params().unwrap(),
            json!({"flag": "flag", "sub_type": "invite", "approve": true})
        );
        let reject = SetGroupAddRequest {
            flag: "flag".into(),
            sub_type: Some(GroupRequestType::Add),
            approve: false,
            reason: Some("no".into()),
        };
        assert_eq!(
            reject.params().unwrap(),
            json!({"flag": "flag", "sub_type": "add", "approve": false, "reason": "no"})
        );
        assert_eq!(
            Action::set_group_add_request("flag", "invite", true, Some("unused".into())).params,
            add.params().unwrap()
        );
        let by_type = SetGroupAddRequestByType {
            flag: "flag".into(),
            request_type: GroupRequestType::Add,
            approve: false,
            reason: None,
        };
        assert_eq!(
            by_type.params().unwrap(),
            json!({"flag": "flag", "type": "add", "approve": false})
        );
        assert_eq!(
            SetFriendAddRequest {
                flag: "flag".into(),
                approve: true,
                remark: None
            }
            .params()
            .unwrap(),
            json!({"flag": "flag", "approve": true})
        );
        assert_eq!(
            SetGroupLeave {
                group_id: 10,
                is_dismiss: None
            }
            .params()
            .unwrap(),
            json!({"group_id": 10})
        );
        assert_eq!(
            SetGroupSpecialTitle {
                group_id: 10,
                user_id: 20,
                special_title: "title".into(),
                duration: None
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "user_id": 20, "special_title": "title"})
        );
    }

    #[test]
    fn standard_queries_and_moderation_preserve_fields() {
        assert_eq!(
            GetGroupHonorInfo {
                group_id: 10,
                honor_type: Some(GroupHonorType::StrongNewbie)
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "type": "strong_newbie"})
        );
        assert_eq!(
            GetGroupSystemMsg {
                group_id: Some(10),
                only_pending: Some(true),
                count: Some(5)
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "only_pending": true, "count": 5})
        );
        assert_eq!(
            SetGroupBan {
                group_id: 10,
                user_id: 20,
                duration: 60
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "user_id": 20, "duration": 60})
        );
        let anonymous = Anonymous {
            id: 1,
            name: "nick".into(),
            flag: "flag".into(),
        };
        assert_eq!(
            SetGroupAnonymousBan {
                group_id: 10,
                target: AnonymousBanTarget::User { anonymous },
                duration: 0
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "anonymous": {"id": 1, "name": "nick", "flag": "flag"}, "duration": 0})
        );
        assert_eq!(
            SetGroupAnonymousBan {
                group_id: 10,
                target: AnonymousBanTarget::Flag {
                    anonymous_flag: "flag".into()
                },
                duration: 60
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "anonymous_flag": "flag", "duration": 60})
        );
        assert_eq!(
            SetFriendRemark {
                user_id: 20,
                remark: "note".into()
            }
            .params()
            .unwrap(),
            json!({"user_id": 20, "remark": "note"})
        );
        assert_eq!(
            DeleteFriend {
                user_id: 20,
                options: DeleteFriendOptions { block: Some(true) }
            }
            .params()
            .unwrap(),
            json!({"user_id": 20, "block": true})
        );
        assert_eq!(
            GroupPoke {
                group_id: 10,
                user_id: 20
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "user_id": 20})
        );
        assert_eq!(
            FriendPoke {
                user_id: 20,
                target_id: None
            }
            .params()
            .unwrap(),
            json!({"user_id": 20})
        );
        assert_eq!(
            GetStrangerInfo {
                user_id: 20,
                no_cache: Some(true)
            }
            .params()
            .unwrap(),
            json!({"user_id": 20, "no_cache": true})
        );
    }

    #[test]
    fn files_and_history_keep_opaque_ids_and_exact_parameter_names() {
        let upload = UploadGroupFile {
            group_id: 10,
            file: "file:///tmp/a.txt".into(),
            name: Some("a.txt".into()),
            folder: Some("/legacy".into()),
            folder_id: None,
            upload_file: None,
        };
        assert_eq!(
            upload.params().unwrap(),
            json!({"group_id": 10, "file": "file:///tmp/a.txt", "name": "a.txt", "folder": "/legacy"})
        );
        assert_eq!(
            UploadGroupFile {
                group_id: 10,
                file: "file:///tmp/a.txt".into(),
                name: None,
                folder: None,
                folder_id: Some("folder-1".into()),
                upload_file: Some(false)
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "file": "file:///tmp/a.txt", "folder_id": "folder-1", "upload_file": false})
        );
        assert_eq!(
            GetGroupFileUrl {
                group_id: 10,
                file_id: "file-1".into(),
                busid: Some(102)
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "file_id": "file-1", "busid": 102})
        );
        assert_eq!(
            GetPrivateFileUrl {
                user_id: 20,
                file_id: "file-1".into(),
                file_hash: "hash-1".into()
            }
            .params()
            .unwrap(),
            json!({"user_id": 20, "file_id": "file-1", "file_hash": "hash-1"})
        );
        assert_eq!(
            MoveGroupFile {
                group_id: 10,
                file_id: "file-1".into(),
                parent_directory: "/".into(),
                target_directory: "/a".into()
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "file_id": "file-1", "parent_directory": "/", "target_directory": "/a"})
        );
        assert_eq!(
            GetGroupFilesByFolder {
                group_id: 10,
                folder: GroupFolderSelector {
                    folder_id: Some("/folder".into()),
                    folder: None
                }
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "folder_id": "/folder"})
        );
        assert_eq!(
            GetGroupFilesByFolder {
                group_id: 10,
                folder: GroupFolderSelector {
                    folder_id: None,
                    folder: Some("/legacy".into())
                }
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "folder": "/legacy"})
        );
        assert_eq!(
            RenameGroupFileFolder {
                group_id: 10,
                folder_id: "/folder".into(),
                rename: RenameFolderName {
                    new_folder_name: Some("/renamed".into()),
                    name: None
                }
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "folder_id": "/folder", "new_folder_name": "/renamed"})
        );
        assert_eq!(
            GetGroupShareLink {
                group_id: 10,
                need_short_url: Some(true),
                src_id: None,
                additional_param: None
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "need_short_url": true})
        );
        assert_eq!(
            DownloadFile {
                source: DownloadSource::Url {
                    url: "https://example.invalid/a".into()
                },
                name: None,
                headers: Some(DownloadHeaders::Text("X-Test: 1".into()))
            }
            .params()
            .unwrap(),
            json!({"url": "https://example.invalid/a", "headers": "X-Test: 1"})
        );
        assert_eq!(
            GetGroupMsgHistory {
                group_id: 10,
                history: HistoryOptions {
                    message_id: Some(-42),
                    count: Some(5),
                    reverse_order: Some(false)
                }
            }
            .params()
            .unwrap(),
            json!({"group_id": 10, "message_id": -42, "count": 5, "reverse_order": false})
        );
        assert_eq!(
            GetFriendMsgHistory {
                user_id: 20,
                history: HistoryOptions::default()
            }
            .params()
            .unwrap(),
            json!({"user_id": 20})
        );
    }

    #[test]
    fn forward_wire_uses_opaque_resource_ids_and_numeric_node_senders() {
        let id = "res:opaque/123?x=1";
        let segment = crate::onebot::message::Segment::forward(id);
        let forward = ForwardMessage::new().node_ref(-42).node_custom(
            10001,
            "Alice",
            Message::new().text("hello"),
        );
        let group = SendGroupForwardMsg {
            group_id: 10,
            messages: forward.clone(),
            preview: ForwardPreview::default(),
        };
        let params = group.params().unwrap();
        assert_eq!(
            params,
            json!({
                "group_id": 10,
                "messages": [
                    {"type": "node", "data": {"id": "-42"}},
                    {"type": "node", "data": {"user_id": 10001, "nickname": "Alice", "content": [{"type": "text", "data": {"text": "hello"}}]}}
                ]
            })
        );
        assert_eq!(segment.data["id"], id);
        let private = SendPrivateForwardMsg {
            user_id: 20,
            messages: ForwardMessage::new(),
            preview: ForwardPreview::default(),
        };
        assert_eq!(
            private.params().unwrap(),
            json!({"user_id": 20, "messages": []})
        );
        let upload = UploadForwardMsg {
            messages: forward.clone(),
            preview: ForwardPreview::default(),
        };
        assert_eq!(
            upload.params().unwrap(),
            json!({"messages": params["messages"]})
        );
        let send = SendForwardMsg {
            target: ForwardTarget::Group { id: 10 },
            messages: forward.clone(),
            preview: ForwardPreview::default(),
        };
        assert_eq!(
            send.params().unwrap(),
            json!({"message_type": "group", "group_id": 10, "messages": params["messages"]})
        );
        let send = SendForwardMsg {
            target: ForwardTarget::Private { id: 20 },
            messages: forward,
            preview: ForwardPreview::default(),
        };
        assert_eq!(
            send.params().unwrap(),
            json!({"message_type": "private", "user_id": 20, "messages": params["messages"]})
        );
    }

    #[test]
    fn raw_actions_and_custom_json_stay_available() {
        let action = Action::custom("vendor_specific", json!({"x": [1, null]}));
        let envelope = action.to_json();
        assert_eq!(
            envelope,
            json!({"action": "vendor_specific", "params": {"x": [1, null]}, "echo": null})
        );
        let mut action = Action::send_group_msg(10, json!("hi"), false);
        action.echo = Some("e1".into());
        assert_eq!(action.to_json()["echo"], "e1");
        assert_eq!(
            Action::custom("vendor_specific", json!({"x": [1, null]})).params,
            envelope["params"]
        );
        assert_eq!(
            Action::send_group_msg(10, json!("hi"), false).params,
            json!({"group_id": 10, "message": "hi", "auto_escape": false})
        );
        assert_eq!(
            Action::send_private_msg(20, json!("hi"), true).params,
            json!({"user_id": 20, "message": "hi", "auto_escape": true})
        );
        assert_eq!(
            Action::get_group_member_info(10, 20, false).params,
            json!({"group_id": 10, "user_id": 20, "no_cache": false})
        );
        assert_eq!(
            Action::get_cookies("qun.qq.com").params,
            json!({"domain": "qun.qq.com"})
        );
        assert_eq!(
            Action::set_group_ban(10, 20, 60).params,
            json!({"group_id": 10, "user_id": 20, "duration": 60})
        );
    }

    #[test]
    fn decoding_separates_failure_malformed_data_and_async() {
        let failed = decode(
            &DeleteMsg { message_id: -42 },
            json!({"status": "ok", "retcode": 1200, "wording": "not allowed"}),
        );
        assert!(matches!(
            failed,
            Err(Error::ApiFailed { retcode: 1200, .. })
        ));
        let failed = decode(
            &SetGroupBan {
                group_id: 10,
                user_id: 20,
                duration: 60,
            },
            json!({"status": "failed", "retcode": 0, "data": {}}),
        );
        assert!(matches!(failed, Err(Error::ApiFailed { retcode: 0, .. })));
        let accepted = decode(
            &SendGroupMsg {
                group_id: 10,
                message: MessagePayload::LiteralText("hi".into()),
            },
            json!({"status": "async", "retcode": 1}),
        );
        assert!(matches!(accepted, Err(Error::ApiAccepted { retcode: 1 })));
        let accepted = decode(
            &SetRestart { delay: None },
            json!({"status": 1, "retcode": 1}),
        );
        assert!(matches!(accepted, Err(Error::ApiAccepted { retcode: 1 })));
        let malformed = decode(
            &GetStatus {},
            json!({"status": "ok", "retcode": 0, "data": {}}),
        );
        assert!(matches!(malformed, Err(Error::InvalidResponse(_))));
        let bad_envelope = decode(&CleanCache {}, json!([]));
        assert!(matches!(bad_envelope, Err(Error::InvalidResponse(_))));
        assert_eq!(
            decode(&CleanCache {}, json!({"status": "ok", "retcode": 0})).unwrap(),
            ()
        );
        assert_eq!(
            decode(
                &SetGroupName {
                    group_id: 10,
                    group_name: "a".into()
                },
                json!({"status": "ok", "retcode": 0, "data": {"extra": 1}})
            )
            .unwrap(),
            ()
        );
    }

    #[test]
    fn decoding_keeps_metadata_signed_ids_and_optional_upload_receipts() {
        let reply = decode(&GetMsg { message_id: -42 }, json!({
            "status": "ok", "retcode": 0,
            "data": {"message_id": -42, "message": [{"type": "text", "data": {"text": "hi"}}], "sender": {"user_id": 10001, "nickname": "Alice", "unknown": true}, "provider_marker": "keep"}
        })).unwrap();
        assert_eq!(reply.message_id, -42);
        assert_eq!(reply.sender.unwrap().extra["unknown"], true);
        assert_eq!(reply.extra["provider_marker"], "keep");
        let forward = decode(&SendGroupForwardMsg { group_id: 10, messages: ForwardMessage::new(), preview: ForwardPreview::default() }, json!({
            "status": "ok", "retcode": 0, "data": {"message_id": "-42", "res_id": "opaque/res", "forward_id": "forward-opaque", "extra": "keep"}
        })).unwrap();
        assert_eq!(forward.message_id, -42);
        assert_eq!(forward.res_id.as_deref(), Some("opaque/res"));
        assert_eq!(forward.forward_id.as_deref(), Some("forward-opaque"));
        assert_eq!(forward.extra["extra"], "keep");
        let upload = UploadGroupFile {
            group_id: 10,
            file: "file:///tmp/a".into(),
            name: None,
            folder: None,
            folder_id: None,
            upload_file: None,
        };
        assert_eq!(
            decode(&upload, json!({"status": "ok", "retcode": 0, "data": null}))
                .unwrap()
                .file_id,
            None
        );
        assert_eq!(
            decode(
                &upload,
                json!({"status": "ok", "retcode": 0, "data": {"file_id": "opaque-file"}})
            )
            .unwrap()
            .file_id
            .as_deref(),
            Some("opaque-file")
        );
    }

    #[test]
    fn typed_query_responses_accept_snowluma_and_v11_shapes() {
        let status = decode(&GetStatus {}, json!({"status": "ok", "retcode": 0, "data": {"online": true, "good": false, "time": 12, "other": "keep"}})).unwrap();
        assert!(status.online && !status.good);
        assert_eq!(status.time, Some(12));
        assert_eq!(status.extra["other"], "keep");
        assert!(
            !decode(
                &CanSendImage {},
                json!({"status": "ok", "retcode": 0, "data": {"yes": false}})
            )
            .unwrap()
            .yes
        );
        let version = decode(&GetVersionInfo {}, json!({"status": "ok", "retcode": 0, "data": {"app_name": "a", "app_version": "b", "protocol_version": 11}})).unwrap();
        assert_eq!(version.protocol_version, "11");
        let member = decode(&GetGroupMemberInfo { group_id: 10, user_id: 20, no_cache: true }, json!({
            "status": "ok", "retcode": 0, "data": {"group_id": "10", "user_id": "20", "nickname": "Alice", "role": "owner", "level": 9, "title": "", "card": "A", "provider_extra": true}
        })).unwrap();
        assert_eq!(member.user_id, 20);
        assert_eq!(member.level.as_deref(), Some("9"));
        assert_eq!(member.extra["provider_extra"], true);
        let honor = decode(&GetGroupHonorInfo { group_id: 10, honor_type: None }, json!({
            "status": "ok", "retcode": 0, "data": {"group_id": 10, "current_talkative": {"user_id": 20, "nickname": "Alice", "day_count": 3}, "strong_newbie_list": [{"user_id": 21, "nickname": "Bob", "description": "new"}]}
        })).unwrap();
        assert_eq!(honor.current_talkative.unwrap().day_count, 3);
        assert_eq!(
            honor.strong_newbie_list.unwrap()[0].description.as_deref(),
            Some("new")
        );
        let credentials = decode(&GetCredentials { domain: None }, json!({"status": "ok", "retcode": 0, "data": {"cookies": "a=b", "token": 12, "csrf_token": 12, "extra": 1}})).unwrap();
        assert_eq!(credentials.token, Some(12));
        assert_eq!(credentials.extra["extra"], 1);
        let legacy = decode(
            &GetCredentials { domain: None },
            json!({"status": "ok", "retcode": 0, "data": {"cookies": "a=b", "csrf_token": 7}}),
        )
        .unwrap();
        assert_eq!(legacy.csrf(), 7);
        let forward = decode(&GetForwardMsg { id: "opaque".into() }, json!({
            "status": "ok", "retcode": 0, "data": {"messages": [{"sender": {"user_id": 1, "nickname": "A"}, "message": [{"type": "text", "data": {"text": "hello"}}], "time": 1}], "provider": 1}
        })).unwrap();
        assert_eq!(forward.extra["provider"], 1);
        assert!(matches!(
            &forward.messages[0],
            ForwardMessageNode::Message(_)
        ));
        let forward = decode(&GetForwardMsgByMessageId { message_id: -42 }, json!({
            "status": "ok", "retcode": 0, "data": {"message": [{"type": "node", "data": {"id": "1", "name": "A", "uin": "2", "content": [{"type": "text", "data": {"text": "hi"}}]}}]}
        })).unwrap();
        assert!(matches!(
            &forward.messages[0],
            ForwardMessageNode::Segment(_)
        ));
    }
}
