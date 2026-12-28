use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::HostBridge;
use crate::error::{Error, Result};
use crate::event::{Event, EventEnvelope};
use crate::message::{Message, MessageFormat};
use crate::onebot::action::{
    ApiAction, DeleteFriend, DeleteFriendOptions, DeleteMsg, GetFriendList, GetGroupInfo,
    GetGroupList, GetGroupMemberInfo, GetGroupMemberList, GetLoginInfo, GetMsg, GetStatus,
    GetStrangerInfo, GetVersionInfo, GroupRequestType, MessagePayload, SendGroupMsg, SendGroupSign,
    SendLike, SendPrivateMsg, SetFriendAddRequest, SetFriendRemark, SetGroupAddRequest,
    SetGroupAdmin, SetGroupBan, SetGroupCard, SetGroupKick, SetGroupLeave, SetGroupWholeBan,
};
use crate::onebot::model::{
    ForwardMessageInfo, FriendInfo, GroupInfo, GroupMemberInfo, LoginInfo, MessageInfo, StatusInfo,
    StrangerInfo, VersionInfo,
};
use crate::onebot::response::ApiResponse;

#[derive(Clone, Copy)]
pub struct PluginApi {
    bridge: *const HostBridge,
    pub config: ConfigApi,
    pub data: DataApi,
    pub group: GroupApi,
    pub message: MessageApi,
    pub friend: FriendApi,
    pub account: AccountApi,
    pub request: RequestApi,
}

unsafe impl Send for PluginApi {}
unsafe impl Sync for PluginApi {}

impl PluginApi {
    pub(super) unsafe fn from_bridge(bridge: *const HostBridge) -> Self {
        Self {
            bridge,
            config: ConfigApi { bridge },
            data: DataApi { bridge },
            group: GroupApi { bridge },
            message: MessageApi { bridge },
            friend: FriendApi { bridge },
            account: AccountApi { bridge },
            request: RequestApi { bridge },
        }
    }

    fn host_paths(&self) -> Option<Value> {
        let text = unsafe {
            let bridge = &*self.bridge;
            let pointer = (bridge.paths)(bridge.context);
            if pointer.is_null() {
                return None;
            }
            std::ffi::CStr::from_ptr(pointer).to_str().ok()?.to_owned()
        };
        serde_json::from_str(&text).ok()
    }

    fn request(&self, payload: &Value) -> Result<Value> {
        let text = serde_json::to_string(payload)?;
        let request =
            std::ffi::CString::new(text).map_err(|_| Error::other("请求包含 NUL 字符"))?;
        unsafe {
            let bridge = &*self.bridge;
            if bridge.abi_version != super::ABI_VERSION {
                return Err(Error::other("宿主 ABI 版本不匹配"));
            }
            let response = (bridge.call)(bridge.context, request.as_ptr());
            if response.is_null() {
                return Err(Error::other("宿主调用未返回响应"));
            }
            let text = match std::ffi::CStr::from_ptr(response).to_str() {
                Ok(text) => text.to_owned(),
                Err(_) => {
                    (bridge.free)(response);
                    return Err(Error::other("宿主响应不是 UTF-8"));
                }
            };
            (bridge.free)(response);
            serde_json::from_str(&text).map_err(Error::from)
        }
    }

    fn request_with_timeout(&self, payload: &Value, timeout_ms: u64) -> Result<Value> {
        let text = serde_json::to_string(payload)?;
        let request =
            std::ffi::CString::new(text).map_err(|_| Error::other("请求包含 NUL 字符"))?;
        unsafe {
            let bridge = &*self.bridge;
            if bridge.abi_version != super::ABI_VERSION {
                return Err(Error::other("宿主 ABI 版本不匹配"));
            }
            let response = (bridge.call_timeout)(bridge.context, request.as_ptr(), timeout_ms);
            if response.is_null() {
                return Err(Error::other("宿主调用未返回响应"));
            }
            let text = match std::ffi::CStr::from_ptr(response).to_str() {
                Ok(text) => text.to_owned(),
                Err(_) => {
                    (bridge.free)(response);
                    return Err(Error::other("宿主响应不是 UTF-8"));
                }
            };
            (bridge.free)(response);
            serde_json::from_str(&text).map_err(Error::from)
        }
    }

    pub fn call_response(&self, action: &str, params: Value) -> Result<ApiResponse> {
        let response = self.request(&json!({ "action": action, "params": params }))?;
        ApiResponse::parse(&response)
    }

    pub fn call_response_timeout(
        &self,
        action: &str,
        params: Value,
        timeout_ms: u64,
    ) -> Result<ApiResponse> {
        let response =
            self.request_with_timeout(&json!({ "action": action, "params": params }), timeout_ms)?;
        ApiResponse::parse(&response)
    }

    pub fn call_raw(&self, action: &str, params: Value) -> Result<Value> {
        self.call_response(action, params)?.into_data()
    }

    pub fn call_raw_timeout(&self, action: &str, params: Value, timeout_ms: u64) -> Result<Value> {
        self.call_response_timeout(action, params, timeout_ms)?
            .into_data()
    }

    pub fn execute<A: ApiAction>(&self, action: A) -> Result<A::Output> {
        let response = self.call_response(A::NAME, action.params()?)?;
        A::decode(response)
    }

    pub fn plugin_count(&self) -> usize {
        self.host_paths()
            .and_then(|value| value.get("plugin_count").and_then(Value::as_u64))
            .unwrap_or(0) as usize
    }

    fn log(&self, level: u32, message: &str) {
        if message.contains('\0') {
            return;
        }
        let Ok(text) = std::ffi::CString::new(message) else {
            return;
        };
        unsafe {
            let bridge = &*self.bridge;
            (bridge.log)(bridge.context, level, text.as_ptr());
        }
    }

    pub fn log_info(&self, message: &str) {
        self.log(1, message);
    }

    pub fn log_warn(&self, message: &str) {
        self.log(2, message);
    }

    pub fn log_debug(&self, message: &str) {
        self.log(3, message);
    }

    pub fn log_error(&self, message: &str) {
        self.log(4, message);
    }
}

#[derive(Clone, Copy)]
pub struct ConfigApi {
    bridge: *const HostBridge,
}

impl ConfigApi {
    fn api(&self) -> PluginApi {
        unsafe { PluginApi::from_bridge(self.bridge) }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.api()
            .host_paths()?
            .get("config_path")
            .and_then(Value::as_str)
            .map(PathBuf::from)
    }

    pub fn dir(&self) -> Option<PathBuf> {
        self.path()?.parent().map(PathBuf::from)
    }

    pub fn exists(&self) -> bool {
        self.path().is_some_and(|path| path.exists())
    }

    pub fn raw(&self) -> Option<Value> {
        self.api()
            .host_paths()?
            .get("settings")
            .cloned()
            .filter(|value| !value.is_null())
    }

    pub fn load<T: DeserializeOwned + Default>(&self) -> Result<T> {
        let Some(value) = self.raw() else {
            return Ok(T::default());
        };
        if value.is_null() || value.as_object().is_some_and(|object| object.is_empty()) {
            return Ok(T::default());
        }
        serde_json::from_value(value)
            .map_err(|error| Error::other(format!("插件配置解析失败: {error}")))
    }

    pub fn save<T: Serialize>(&self, value: &T) -> Result<()> {
        let path = self
            .path()
            .ok_or_else(|| Error::other("插件配置路径不可用"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(value)
            .map_err(|error| Error::Config(format!("插件配置序列化失败: {error}")))?;
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn save_default<T: Serialize>(&self, value: &T) -> Result<bool> {
        let path = self
            .path()
            .ok_or_else(|| Error::other("插件配置路径不可用"))?;
        if path.exists() {
            return Ok(false);
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(value)
            .map_err(|error| Error::Config(format!("插件配置序列化失败: {error}")))?;
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write as _;
                file.write_all(text.as_bytes())?;
                Ok(true)
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

#[derive(Clone, Copy)]
pub struct DataApi {
    bridge: *const HostBridge,
}

impl DataApi {
    fn api(&self) -> PluginApi {
        unsafe { PluginApi::from_bridge(self.bridge) }
    }

    pub fn dir(&self) -> Option<PathBuf> {
        self.api()
            .host_paths()?
            .get("data_dir")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(PathBuf::from)
    }

    pub fn path(&self, name: &str) -> Result<PathBuf> {
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(Error::other(
                "插件数据文件名必须是不含路径分隔符的单个文件名",
            ));
        }
        let directory = self
            .dir()
            .ok_or_else(|| Error::other("插件数据目录不可用"))?;
        Ok(directory.join(name))
    }

    pub fn exists(&self, name: &str) -> bool {
        self.path(name).is_ok_and(|path| path.exists())
    }

    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let path = self.path(name)?;
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> Result<PathBuf> {
        let path = self.path(name)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, bytes)?;
        Ok(path)
    }

    pub fn read_text(&self, name: &str) -> Result<Option<String>> {
        match self.read(name)? {
            Some(bytes) => Ok(Some(
                String::from_utf8(bytes).map_err(|_| Error::other("插件数据文件不是有效 UTF-8"))?,
            )),
            None => Ok(None),
        }
    }

    pub fn write_text(&self, name: &str, text: &str) -> Result<PathBuf> {
        self.write(name, text)
    }

    pub fn read_json<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        match self.read(name)? {
            Some(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            None => Ok(None),
        }
    }

    pub fn write_json<T: Serialize>(&self, name: &str, value: &T) -> Result<PathBuf> {
        let text = serde_json::to_string_pretty(value)?;
        self.write(name, text)
    }

    pub fn remove(&self, name: &str) -> Result<bool> {
        let path = self.path(name)?;
        match std::fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

fn decode_optional_member(response: ApiResponse) -> Result<Option<GroupMemberInfo>> {
    if response.retcode == 1404 {
        return Ok(None);
    }
    if response.is_ok() && response.data.is_null() {
        return Ok(None);
    }
    let value = response.into_data()?;
    serde_json::from_value(value).map(Some).map_err(Error::from)
}

fn sub_api(bridge: *const HostBridge) -> PluginApi {
    unsafe { PluginApi::from_bridge(bridge) }
}

#[derive(Clone, Copy)]
pub struct GroupApi {
    bridge: *const HostBridge,
}

impl GroupApi {
    fn api(&self) -> PluginApi {
        sub_api(self.bridge)
    }

    pub fn list(&self, no_cache: bool) -> Result<Vec<GroupInfo>> {
        self.api().execute(GetGroupList {
            no_cache: Some(no_cache),
        })
    }

    pub fn info(&self, group_id: i64, no_cache: bool) -> Result<GroupInfo> {
        self.api().execute(GetGroupInfo { group_id, no_cache })
    }

    pub fn members(&self, group_id: i64, no_cache: bool) -> Result<Vec<GroupMemberInfo>> {
        self.api().execute(GetGroupMemberList {
            group_id,
            no_cache: Some(no_cache),
        })
    }

    pub fn member(&self, group_id: i64, user_id: i64, no_cache: bool) -> Result<GroupMemberInfo> {
        self.api().execute(GetGroupMemberInfo {
            group_id,
            user_id,
            no_cache,
        })
    }

    pub fn member_optional(
        &self,
        group_id: i64,
        user_id: i64,
        no_cache: bool,
    ) -> Result<Option<GroupMemberInfo>> {
        let api = self.api();
        let response = api.call_response(
            "get_group_member_info",
            json!({"group_id": group_id, "user_id": user_id, "no_cache": no_cache}),
        )?;
        decode_optional_member(response)
    }

    pub fn member_optional_timeout(
        &self,
        group_id: i64,
        user_id: i64,
        no_cache: bool,
        timeout_ms: u64,
    ) -> Result<Option<GroupMemberInfo>> {
        let api = self.api();
        let response = api.call_response_timeout(
            "get_group_member_info",
            json!({"group_id": group_id, "user_id": user_id, "no_cache": no_cache}),
            timeout_ms,
        )?;
        decode_optional_member(response)
    }

    pub fn list_timeout(&self, no_cache: bool, timeout_ms: u64) -> Result<Vec<GroupInfo>> {
        let response = self.api().call_response_timeout(
            "get_group_list",
            json!({"no_cache": no_cache}),
            timeout_ms,
        )?;
        response.data_as()
    }

    pub fn members_timeout(
        &self,
        group_id: i64,
        no_cache: bool,
        timeout_ms: u64,
    ) -> Result<Vec<GroupMemberInfo>> {
        let response = self.api().call_response_timeout(
            "get_group_member_list",
            json!({"group_id": group_id, "no_cache": no_cache}),
            timeout_ms,
        )?;
        response.data_as()
    }

    pub fn kick_timeout(
        &self,
        group_id: i64,
        user_id: i64,
        reject_add_request: bool,
        timeout_ms: u64,
    ) -> Result<()> {
        let response = self.api().call_response_timeout(
            "set_group_kick",
            json!({
                "group_id": group_id,
                "user_id": user_id,
                "reject_add_request": reject_add_request,
            }),
            timeout_ms,
        )?;
        let _ = response.into_data()?;
        Ok(())
    }

    pub fn is_admin(&self, group_id: i64, user_id: i64) -> bool {
        match self.member(group_id, user_id, false) {
            Ok(member) => matches!(member.role.to_ascii_lowercase().as_str(), "owner" | "admin"),
            Err(_) => false,
        }
    }

    pub fn kick(&self, group_id: i64, user_id: i64, reject_add_request: bool) -> Result<()> {
        self.api().execute(SetGroupKick {
            group_id,
            user_id,
            reject_add_request,
        })
    }

    pub fn ban(&self, group_id: i64, user_id: i64, duration: i64) -> Result<()> {
        self.api().execute(SetGroupBan {
            group_id,
            user_id,
            duration,
        })
    }

    pub fn unban(&self, group_id: i64, user_id: i64) -> Result<()> {
        self.ban(group_id, user_id, 0)
    }

    pub fn whole_ban(&self, group_id: i64, enable: bool) -> Result<()> {
        self.api().execute(SetGroupWholeBan { group_id, enable })
    }

    pub fn set_admin(&self, group_id: i64, user_id: i64, enable: bool) -> Result<()> {
        self.api().execute(SetGroupAdmin {
            group_id,
            user_id,
            enable,
        })
    }

    pub fn set_card(&self, group_id: i64, user_id: i64, card: impl Into<String>) -> Result<()> {
        self.api().execute(SetGroupCard {
            group_id,
            user_id,
            card: card.into(),
        })
    }

    pub fn leave(&self, group_id: i64, is_dismiss: Option<bool>) -> Result<()> {
        self.api().execute(SetGroupLeave {
            group_id,
            is_dismiss,
        })
    }

    pub fn sign(&self, group_id: i64) -> Result<()> {
        self.api().execute(SendGroupSign { group_id })
    }
}

#[derive(Clone, Copy)]
pub struct MessageApi {
    bridge: *const HostBridge,
}

impl MessageApi {
    fn api(&self) -> PluginApi {
        sub_api(self.bridge)
    }

    pub fn send_group(&self, group_id: i64, message: impl Into<Message>) -> Result<i64> {
        let reply = self.api().execute(SendGroupMsg {
            group_id,
            message: MessagePayload::new(message.into(), MessageFormat::Segments),
        })?;
        Ok(reply.message_id)
    }

    pub fn send_private(&self, user_id: i64, message: impl Into<Message>) -> Result<i64> {
        let reply = self.api().execute(SendPrivateMsg {
            user_id,
            message: MessagePayload::new(message.into(), MessageFormat::Segments),
        })?;
        Ok(reply.message_id)
    }

    pub fn send_group_text(&self, group_id: i64, text: impl Into<String>) -> Result<i64> {
        self.send_group(group_id, Message::from_text(text))
    }

    pub fn send_private_text(&self, user_id: i64, text: impl Into<String>) -> Result<i64> {
        self.send_private(user_id, Message::from_text(text))
    }

    pub fn send_group_quoted(
        &self,
        group_id: i64,
        message: impl Into<Message>,
        reply_to: Option<i64>,
    ) -> Result<i64> {
        self.send_group(group_id, quoted(message.into(), reply_to))
    }

    pub fn send_private_quoted(
        &self,
        user_id: i64,
        message: impl Into<Message>,
        reply_to: Option<i64>,
    ) -> Result<i64> {
        self.send_private(user_id, quoted(message.into(), reply_to))
    }

    pub fn reply(&self, event: &EventEnvelope, message: impl Into<Message>) -> Result<i64> {
        let message = message.into();
        match &event.event {
            Event::GroupMessage(event) => self.send_group(event.group_id, message),
            Event::PrivateMessage(event) => self.send_private(event.user_id, message),
            _ => Err(Error::NotMessage("reply")),
        }
    }

    pub fn quote(&self, event: &EventEnvelope, message: impl Into<Message>) -> Result<i64> {
        let message_id = match &event.event {
            Event::GroupMessage(event) => event.message_id,
            Event::PrivateMessage(event) => event.message_id,
            _ => return Err(Error::NotMessage("quote")),
        };
        let message = message.into().quoted(message_id)?;
        self.reply(event, message)
    }

    pub fn recall(&self, message_id: i64) -> Result<()> {
        self.api().execute(DeleteMsg { message_id })
    }

    pub fn get(&self, message_id: i64) -> Result<MessageInfo> {
        self.api().execute(GetMsg { message_id })
    }

    pub fn forward(&self, id: impl Into<String>) -> Result<ForwardMessageInfo> {
        let id = id.into();
        let response = self
            .api()
            .call_response("get_forward_msg", json!({"id": id}))?;
        response.data_as()
    }
}

fn quoted(message: Message, reply_to: Option<i64>) -> Message {
    match reply_to {
        Some(id) if id != 0 => message.clone().quoted(id).unwrap_or(message),
        _ => message,
    }
}

#[derive(Clone, Copy)]
pub struct FriendApi {
    bridge: *const HostBridge,
}

impl FriendApi {
    fn api(&self) -> PluginApi {
        sub_api(self.bridge)
    }

    pub fn list(&self) -> Result<Vec<FriendInfo>> {
        self.api().execute(GetFriendList { with_profile: None })
    }

    pub fn info(&self, user_id: i64, no_cache: bool) -> Result<StrangerInfo> {
        self.api().execute(GetStrangerInfo {
            user_id,
            no_cache: Some(no_cache),
        })
    }

    pub fn remark(&self, user_id: i64, remark: impl Into<String>) -> Result<()> {
        self.api().execute(SetFriendRemark {
            user_id,
            remark: remark.into(),
        })
    }

    pub fn delete(&self, user_id: i64, block: Option<bool>) -> Result<()> {
        self.api().execute(DeleteFriend {
            user_id,
            options: DeleteFriendOptions { block },
        })
    }

    pub fn like(&self, user_id: i64, times: i32) -> Result<()> {
        self.api().execute(SendLike { user_id, times })
    }
}

#[derive(Clone, Copy)]
pub struct AccountApi {
    bridge: *const HostBridge,
}

impl AccountApi {
    fn api(&self) -> PluginApi {
        sub_api(self.bridge)
    }

    pub fn login_info(&self) -> Result<LoginInfo> {
        self.api().execute(GetLoginInfo {})
    }

    pub fn status(&self) -> Result<StatusInfo> {
        self.api().execute(GetStatus {})
    }

    pub fn version(&self) -> Result<VersionInfo> {
        self.api().execute(GetVersionInfo {})
    }
}

#[derive(Clone, Copy)]
pub struct RequestApi {
    bridge: *const HostBridge,
}

impl RequestApi {
    fn api(&self) -> PluginApi {
        sub_api(self.bridge)
    }

    pub fn approve_friend(&self, flag: impl Into<String>, remark: Option<String>) -> Result<()> {
        self.api().execute(SetFriendAddRequest {
            flag: flag.into(),
            approve: true,
            remark,
        })
    }

    pub fn reject_friend(&self, flag: impl Into<String>) -> Result<()> {
        self.api().execute(SetFriendAddRequest {
            flag: flag.into(),
            approve: false,
            remark: None,
        })
    }

    pub fn approve_group(&self, flag: impl Into<String>, sub_type: GroupRequestType) -> Result<()> {
        self.api().execute(SetGroupAddRequest {
            flag: flag.into(),
            sub_type: Some(sub_type),
            approve: true,
            reason: None,
        })
    }

    pub fn reject_group(
        &self,
        flag: impl Into<String>,
        sub_type: Option<GroupRequestType>,
        reason: Option<String>,
    ) -> Result<()> {
        self.api().execute(SetGroupAddRequest {
            flag: flag.into(),
            sub_type,
            approve: false,
            reason,
        })
    }
}
