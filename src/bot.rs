use crate::api::Api;
use crate::error::Result;
use crate::message::{ForwardMessage, Message, MessageFormat};
use crate::onebot::action::*;
use crate::onebot::model::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Group(i64),
    Private(i64),
}

#[derive(Clone)]
pub struct Bot {
    api: Api,
    message_format: MessageFormat,
}

impl Bot {
    pub fn new(api: Api) -> Self {
        Self::with_message_format(api, MessageFormat::Segments)
    }

    pub fn with_message_format(api: Api, message_format: MessageFormat) -> Self {
        Self {
            api,
            message_format,
        }
    }

    pub fn raw(&self) -> &Api {
        &self.api
    }

    pub async fn call_custom(
        &self,
        action: impl Into<String>,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        self.api.call(Action::custom(action, params)).await
    }

    pub async fn send_to(&self, target: Target, message: impl Into<Message>) -> Result<i64> {
        let message = MessagePayload::new(message, self.message_format);
        let reply = match target {
            Target::Group(group_id) => self.api.execute(SendGroupMsg { group_id, message }).await?,
            Target::Private(user_id) => {
                self.api
                    .execute(SendPrivateMsg { user_id, message })
                    .await?
            }
        };
        Ok(reply.message_id)
    }

    pub async fn send_to_with_response(
        &self,
        target: Target,
        message: impl Into<Message>,
    ) -> Result<MessageIdOut> {
        let message = MessagePayload::new(message, self.message_format);
        match target {
            Target::Group(group_id) => self.api.execute(SendGroupMsg { group_id, message }).await,
            Target::Private(user_id) => self.api.execute(SendPrivateMsg { user_id, message }).await,
        }
    }

    pub async fn send_group_message(
        &self,
        group_id: i64,
        message: impl Into<Message>,
    ) -> Result<i64> {
        self.send_to(Target::Group(group_id), message).await
    }

    pub async fn send_private_message(
        &self,
        user_id: i64,
        message: impl Into<Message>,
    ) -> Result<i64> {
        self.send_to(Target::Private(user_id), message).await
    }

    pub async fn send_message(&self, target: Target, message: impl Into<Message>) -> Result<i64> {
        let message = MessagePayload::new(message, self.message_format);
        let target = match target {
            Target::Group(id) => MessageTarget::Group(id),
            Target::Private(id) => MessageTarget::Private(id),
        };
        let reply = self.api.execute(SendMsg { target, message }).await?;
        Ok(reply.message_id)
    }

    pub async fn send_group_text(&self, group_id: i64, text: impl Into<String>) -> Result<i64> {
        let message = MessagePayload::LiteralText(text.into());
        let reply = self.api.execute(SendGroupMsg { group_id, message }).await?;
        Ok(reply.message_id)
    }

    pub async fn send_private_text(&self, user_id: i64, text: impl Into<String>) -> Result<i64> {
        let message = MessagePayload::LiteralText(text.into());
        let reply = self
            .api
            .execute(SendPrivateMsg { user_id, message })
            .await?;
        Ok(reply.message_id)
    }

    pub async fn send_forward(
        &self,
        target: Target,
        messages: impl Into<ForwardMessage>,
    ) -> Result<i64> {
        let reply = self
            .send_forward_result(target, messages, ForwardPreview::default())
            .await?;
        Ok(reply.message_id)
    }

    pub async fn send_forward_with_preview(
        &self,
        target: Target,
        messages: impl Into<ForwardMessage>,
        preview: ForwardPreview,
    ) -> Result<i64> {
        let reply = self.send_forward_result(target, messages, preview).await?;
        Ok(reply.message_id)
    }

    async fn send_forward_result(
        &self,
        target: Target,
        messages: impl Into<ForwardMessage>,
        preview: ForwardPreview,
    ) -> Result<ForwardMessageOut> {
        let messages = messages.into();
        match target {
            Target::Group(group_id) => {
                self.api
                    .execute(SendGroupForwardMsg {
                        group_id,
                        messages,
                        preview,
                    })
                    .await
            }
            Target::Private(user_id) => {
                self.api
                    .execute(SendPrivateForwardMsg {
                        user_id,
                        messages,
                        preview,
                    })
                    .await
            }
        }
    }

    pub async fn upload_forward(
        &self,
        messages: impl Into<ForwardMessage>,
    ) -> Result<ForwardMessageOut> {
        self.api
            .execute(UploadForwardMsg {
                messages: messages.into(),
                preview: ForwardPreview::default(),
            })
            .await
    }

    pub async fn send_forward_message(
        &self,
        target: Target,
        messages: impl Into<ForwardMessage>,
    ) -> Result<ForwardMessageOut> {
        let target = match target {
            Target::Group(id) => ForwardTarget::Group { id },
            Target::Private(id) => ForwardTarget::Private { id },
        };
        self.api
            .execute(SendForwardMsg {
                target,
                messages: messages.into(),
                preview: ForwardPreview::default(),
            })
            .await
    }

    pub async fn send_group_forward(
        &self,
        group_id: i64,
        nodes: &[(i64, &str, Message)],
    ) -> Result<i64> {
        self.send_forward(Target::Group(group_id), forward_from_nodes(nodes))
            .await
    }

    pub async fn send_private_forward(
        &self,
        user_id: i64,
        nodes: &[(i64, &str, Message)],
    ) -> Result<i64> {
        self.send_forward(Target::Private(user_id), forward_from_nodes(nodes))
            .await
    }

    pub async fn recall_message(&self, message_id: i64) -> Result<()> {
        self.api.execute(DeleteMsg { message_id }).await
    }

    pub async fn get_message(&self, message_id: i64) -> Result<MessageInfo> {
        self.api.execute(GetMsg { message_id }).await
    }

    pub async fn get_forward(&self, id: impl Into<String>) -> Result<ForwardMessageInfo> {
        self.api.execute(GetForwardMsg { id: id.into() }).await
    }

    pub async fn get_forward_by_message_id(&self, message_id: i64) -> Result<ForwardMessageInfo> {
        self.api
            .execute(GetForwardMsgByMessageId { message_id })
            .await
    }

    pub async fn group_poke(&self, group_id: i64, user_id: i64) -> Result<()> {
        self.api.execute(GroupPoke { group_id, user_id }).await
    }

    pub async fn friend_poke(&self, user_id: i64, target_id: Option<i64>) -> Result<()> {
        self.api.execute(FriendPoke { user_id, target_id }).await
    }

    pub async fn get_login_info(&self) -> Result<LoginInfo> {
        self.api.execute(GetLoginInfo {}).await
    }

    pub async fn get_status(&self) -> Result<StatusInfo> {
        self.api.execute(GetStatus {}).await
    }

    pub async fn get_version_info(&self) -> Result<VersionInfo> {
        self.api.execute(GetVersionInfo {}).await
    }

    pub async fn can_send_image(&self) -> Result<CapabilityInfo> {
        self.api.execute(CanSendImage {}).await
    }

    pub async fn can_send_record(&self) -> Result<CapabilityInfo> {
        self.api.execute(CanSendRecord {}).await
    }

    pub async fn get_friend_list(&self) -> Result<Vec<FriendInfo>> {
        self.api.execute(GetFriendList { with_profile: None }).await
    }

    pub async fn get_friend_list_with_profile(
        &self,
        with_profile: bool,
    ) -> Result<Vec<FriendInfo>> {
        self.api
            .execute(GetFriendList {
                with_profile: Some(with_profile),
            })
            .await
    }

    pub async fn get_stranger_info(&self, user_id: i64, no_cache: bool) -> Result<StrangerInfo> {
        self.api
            .execute(GetStrangerInfo {
                user_id,
                no_cache: Some(no_cache),
            })
            .await
    }

    pub async fn get_group_list(&self) -> Result<Vec<GroupInfo>> {
        self.api.execute(GetGroupList { no_cache: None }).await
    }

    pub async fn get_group_share_link(
        &self,
        group_id: i64,
        need_short_url: Option<bool>,
    ) -> Result<FileUrl> {
        self.api
            .execute(GetGroupShareLink {
                group_id,
                need_short_url,
                src_id: None,
                additional_param: None,
            })
            .await
    }

    pub async fn get_group_list_cached(&self, no_cache: bool) -> Result<Vec<GroupInfo>> {
        self.api
            .execute(GetGroupList {
                no_cache: Some(no_cache),
            })
            .await
    }

    pub async fn get_group_info(&self, group_id: i64, no_cache: bool) -> Result<GroupInfo> {
        self.api.execute(GetGroupInfo { group_id, no_cache }).await
    }

    pub async fn get_group_member_list(&self, group_id: i64) -> Result<Vec<GroupMemberInfo>> {
        self.api
            .execute(GetGroupMemberList {
                group_id,
                no_cache: None,
            })
            .await
    }

    pub async fn get_group_member_list_cached(
        &self,
        group_id: i64,
        no_cache: bool,
    ) -> Result<Vec<GroupMemberInfo>> {
        self.api
            .execute(GetGroupMemberList {
                group_id,
                no_cache: Some(no_cache),
            })
            .await
    }

    pub async fn get_group_member_info(
        &self,
        group_id: i64,
        user_id: i64,
        no_cache: bool,
    ) -> Result<GroupMemberInfo> {
        self.api
            .execute(GetGroupMemberInfo {
                group_id,
                user_id,
                no_cache,
            })
            .await
    }

    pub async fn get_group_honor_info(
        &self,
        group_id: i64,
        honor_type: GroupHonorType,
    ) -> Result<GroupHonorInfo> {
        self.api
            .execute(GetGroupHonorInfo {
                group_id,
                honor_type: Some(honor_type),
            })
            .await
    }

    pub async fn kick_member(
        &self,
        group_id: i64,
        user_id: i64,
        reject_add_request: bool,
    ) -> Result<()> {
        self.api
            .execute(SetGroupKick {
                group_id,
                user_id,
                reject_add_request,
            })
            .await
    }

    pub async fn ban_member(&self, group_id: i64, user_id: i64, duration_secs: i64) -> Result<()> {
        self.api
            .execute(SetGroupBan {
                group_id,
                user_id,
                duration: duration_secs,
            })
            .await
    }

    pub async fn unban_member(&self, group_id: i64, user_id: i64) -> Result<()> {
        self.ban_member(group_id, user_id, 0).await
    }

    pub async fn set_whole_ban(&self, group_id: i64, enable: bool) -> Result<()> {
        self.api
            .execute(SetGroupWholeBan { group_id, enable })
            .await
    }

    pub async fn set_group_admin(&self, group_id: i64, user_id: i64, enable: bool) -> Result<()> {
        self.api
            .execute(SetGroupAdmin {
                group_id,
                user_id,
                enable,
            })
            .await
    }

    pub async fn ban_anonymous(
        &self,
        group_id: i64,
        anonymous_flag: impl Into<String>,
        duration_secs: i64,
    ) -> Result<()> {
        self.api
            .execute(SetGroupAnonymousBan {
                group_id,
                target: AnonymousBanTarget::Flag {
                    anonymous_flag: anonymous_flag.into(),
                },
                duration: duration_secs,
            })
            .await
    }

    pub async fn ban_anonymous_user(
        &self,
        group_id: i64,
        anonymous: Anonymous,
        duration_secs: i64,
    ) -> Result<()> {
        self.api
            .execute(SetGroupAnonymousBan {
                group_id,
                target: AnonymousBanTarget::User { anonymous },
                duration: duration_secs,
            })
            .await
    }

    pub async fn set_group_card(
        &self,
        group_id: i64,
        user_id: i64,
        card: impl Into<String>,
    ) -> Result<()> {
        self.api
            .execute(SetGroupCard {
                group_id,
                user_id,
                card: card.into(),
            })
            .await
    }

    pub async fn set_group_name(&self, group_id: i64, group_name: impl Into<String>) -> Result<()> {
        self.api
            .execute(SetGroupName {
                group_id,
                group_name: group_name.into(),
            })
            .await
    }

    pub async fn set_special_title(
        &self,
        group_id: i64,
        user_id: i64,
        title: impl Into<String>,
    ) -> Result<()> {
        self.api
            .execute(SetGroupSpecialTitle {
                group_id,
                user_id,
                special_title: title.into(),
                duration: None,
            })
            .await
    }

    pub async fn set_special_title_with_duration(
        &self,
        group_id: i64,
        user_id: i64,
        title: impl Into<String>,
        duration_secs: i64,
    ) -> Result<()> {
        self.api
            .execute(SetGroupSpecialTitle {
                group_id,
                user_id,
                special_title: title.into(),
                duration: Some(duration_secs),
            })
            .await
    }

    pub async fn group_sign(&self, group_id: i64) -> Result<()> {
        self.api.execute(SendGroupSign { group_id }).await
    }

    pub async fn leave_group(&self, group_id: i64, is_dismiss: Option<bool>) -> Result<()> {
        self.api
            .execute(SetGroupLeave {
                group_id,
                is_dismiss,
            })
            .await
    }

    pub async fn accept_friend_request(
        &self,
        flag: impl Into<String>,
        remark: Option<String>,
    ) -> Result<()> {
        self.api
            .execute(SetFriendAddRequest {
                flag: flag.into(),
                approve: true,
                remark,
            })
            .await
    }

    pub async fn reject_friend_request(&self, flag: impl Into<String>) -> Result<()> {
        self.api
            .execute(SetFriendAddRequest {
                flag: flag.into(),
                approve: false,
                remark: None,
            })
            .await
    }

    pub async fn accept_group_request(
        &self,
        flag: impl Into<String>,
        is_invite: bool,
    ) -> Result<()> {
        let sub_type = Some(if is_invite {
            GroupRequestType::Invite
        } else {
            GroupRequestType::Add
        });
        self.api
            .execute(SetGroupAddRequest {
                flag: flag.into(),
                sub_type,
                approve: true,
                reason: None,
            })
            .await
    }

    pub async fn reject_group_request(
        &self,
        flag: impl Into<String>,
        reason: Option<String>,
    ) -> Result<()> {
        self.api
            .execute(SetGroupAddRequest {
                flag: flag.into(),
                sub_type: Some(GroupRequestType::Add),
                approve: false,
                reason,
            })
            .await
    }

    pub async fn get_group_system_messages(
        &self,
        group_id: Option<i64>,
        only_pending: Option<bool>,
        count: Option<u32>,
    ) -> Result<Vec<GroupSystemMessage>> {
        self.api
            .execute(GetGroupSystemMsg {
                group_id,
                only_pending,
                count,
            })
            .await
    }

    pub async fn set_friend_remark(&self, user_id: i64, remark: impl Into<String>) -> Result<()> {
        self.api
            .execute(SetFriendRemark {
                user_id,
                remark: remark.into(),
            })
            .await
    }

    pub async fn delete_friend(&self, user_id: i64, block: Option<bool>) -> Result<()> {
        self.api
            .execute(DeleteFriend {
                user_id,
                options: DeleteFriendOptions { block },
            })
            .await
    }

    pub async fn send_like(&self, user_id: i64, times: i32) -> Result<()> {
        self.api.execute(SendLike { user_id, times }).await
    }

    pub async fn get_image(&self, file: impl Into<String>) -> Result<FileInfoLike> {
        self.api
            .execute(GetImage {
                file: MediaFile::file(file),
            })
            .await
    }

    pub async fn get_image_by_id(&self, file_id: impl Into<String>) -> Result<FileInfoLike> {
        self.api
            .execute(GetImage {
                file: MediaFile::id(file_id),
            })
            .await
    }

    pub async fn get_record(
        &self,
        file: impl Into<String>,
        out_format: impl Into<String>,
    ) -> Result<FileInfoLike> {
        self.api
            .execute(GetRecord {
                file: MediaFile::file(file),
                out_format: Some(out_format.into()),
            })
            .await
    }

    pub async fn get_record_by_id(
        &self,
        file_id: impl Into<String>,
        out_format: Option<String>,
    ) -> Result<FileInfoLike> {
        self.api
            .execute(GetRecord {
                file: MediaFile::id(file_id),
                out_format,
            })
            .await
    }

    pub async fn get_cookies(&self, domain: Option<String>) -> Result<CookiesInfo> {
        self.api.execute(GetCookies { domain }).await
    }

    pub async fn get_csrf_token(&self) -> Result<CsrfTokenInfo> {
        self.api.execute(GetCsrfToken {}).await
    }

    pub async fn get_credentials(&self, domain: Option<String>) -> Result<CredentialsInfo> {
        self.api.execute(GetCredentials { domain }).await
    }

    pub async fn set_essence(&self, message_id: i64, enable: bool) -> Result<()> {
        if enable {
            self.api.execute(SetEssenceMsg { message_id }).await
        } else {
            self.api.execute(DeleteEssenceMsg { message_id }).await
        }
    }

    pub async fn get_essence_list(&self, group_id: i64) -> Result<Vec<RawData>> {
        self.api.execute(GetEssenceMsgList { group_id }).await
    }

    pub async fn upload_group_file(
        &self,
        group_id: i64,
        file: impl Into<String>,
        name: impl Into<String>,
        folder: Option<String>,
    ) -> Result<FileUploadInfo> {
        self.api
            .execute(UploadGroupFile {
                group_id,
                file: file.into(),
                name: Some(name.into()),
                folder,
                folder_id: None,
                upload_file: None,
            })
            .await
    }

    pub async fn upload_private_file(
        &self,
        user_id: i64,
        file: impl Into<String>,
        name: Option<String>,
    ) -> Result<FileUploadInfo> {
        self.api
            .execute(UploadPrivateFile {
                user_id,
                file: file.into(),
                name,
                upload_file: None,
            })
            .await
    }

    pub async fn get_group_file_url(
        &self,
        group_id: i64,
        file_id: impl Into<String>,
        busid: Option<i64>,
    ) -> Result<FileUrl> {
        self.api
            .execute(GetGroupFileUrl {
                group_id,
                file_id: file_id.into(),
                busid,
            })
            .await
    }

    pub async fn get_private_file_url(
        &self,
        user_id: i64,
        file_id: impl Into<String>,
        file_hash: impl Into<String>,
    ) -> Result<FileUrl> {
        self.api
            .execute(GetPrivateFileUrl {
                user_id,
                file_id: file_id.into(),
                file_hash: file_hash.into(),
            })
            .await
    }

    pub async fn get_group_file_system_info(&self, group_id: i64) -> Result<GroupFileSystemInfo> {
        self.api.execute(GetGroupFileSystemInfo { group_id }).await
    }

    pub async fn get_group_root_files(&self, group_id: i64) -> Result<GroupFiles> {
        self.api.execute(GetGroupRootFiles { group_id }).await
    }

    pub async fn get_group_files_by_folder(
        &self,
        group_id: i64,
        folder_id: impl Into<String>,
    ) -> Result<GroupFiles> {
        self.api
            .execute(GetGroupFilesByFolder {
                group_id,
                folder: GroupFolderSelector {
                    folder_id: Some(folder_id.into()),
                    folder: None,
                },
            })
            .await
    }

    pub async fn get_group_files_by_legacy_folder(
        &self,
        group_id: i64,
        folder: impl Into<String>,
    ) -> Result<GroupFiles> {
        self.api
            .execute(GetGroupFilesByFolder {
                group_id,
                folder: GroupFolderSelector {
                    folder_id: None,
                    folder: Some(folder.into()),
                },
            })
            .await
    }

    pub async fn rename_group_file_folder(
        &self,
        group_id: i64,
        folder_id: impl Into<String>,
        new_name: impl Into<String>,
    ) -> Result<()> {
        self.api
            .execute(RenameGroupFileFolder {
                group_id,
                folder_id: folder_id.into(),
                rename: RenameFolderName {
                    new_folder_name: Some(new_name.into()),
                    name: None,
                },
            })
            .await
    }

    pub async fn get_group_msg_history(
        &self,
        group_id: i64,
        history: HistoryOptions,
    ) -> Result<MessageHistory> {
        self.api
            .execute(GetGroupMsgHistory { group_id, history })
            .await
    }

    pub async fn get_friend_msg_history(
        &self,
        user_id: i64,
        history: HistoryOptions,
    ) -> Result<MessageHistory> {
        self.api
            .execute(GetFriendMsgHistory { user_id, history })
            .await
    }

    pub async fn mark_message_as_read(
        &self,
        message_id: i64,
        target_id: Option<i64>,
    ) -> Result<()> {
        self.api
            .execute(MarkMsgAsRead {
                message_id,
                target_id,
            })
            .await
    }

    pub async fn download_file(
        &self,
        source: DownloadSource,
        name: Option<String>,
        headers: Option<DownloadHeaders>,
    ) -> Result<DownloadedFile> {
        self.api
            .execute(DownloadFile {
                source,
                name,
                headers,
            })
            .await
    }

    pub async fn clean_cache(&self) -> Result<()> {
        self.api.execute(CleanCache {}).await
    }

    pub async fn set_restart(&self, delay: Option<u64>) -> Result<()> {
        self.api.execute(SetRestart { delay }).await
    }

    pub async fn handle_quick_operation(
        &self,
        context: serde_json::Map<String, serde_json::Value>,
        operation: serde_json::Map<String, serde_json::Value>,
    ) -> Result<()> {
        self.api
            .execute(HandleQuickOperation { context, operation })
            .await
    }
}

fn forward_from_nodes(nodes: &[(i64, &str, Message)]) -> ForwardMessage {
    nodes.iter().fold(
        ForwardMessage::new(),
        |forward, (user_id, nickname, content)| forward.node_custom(*user_id, *nickname, content),
    )
}
