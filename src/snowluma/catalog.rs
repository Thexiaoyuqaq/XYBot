
pub const SDK_VERSION: &str = "2.4.2";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActionDescriptor {
    pub name: &'static str,
    pub streaming: bool,
}

macro_rules! define_catalog {
    ($($constant:ident => ($name:literal, $streaming:literal)),+ $(,)?) => {
        pub mod actions {
            $(pub const $constant: &str = $name;)+
        }

        pub const SNOWLUMA_ACTIONS: &[&str] = &[$(actions::$constant),+];

        pub static ACTION_CATALOG: &[ActionDescriptor] = &[
            $(ActionDescriptor { name: actions::$constant, streaming: $streaming }),+
        ];
    };
}

define_catalog! {
    DOT_GET_WORD_SLICES => (".get_word_slices", false),
    DOT_HANDLE_QUICK_OPERATION => (".handle_quick_operation", false),
    DOT_HANDLE_QUICK_OPERATION_ASYNC => (".handle_quick_operation_async", false),
    DOT_OCR_IMAGE => (".ocr_image", false),
    DOT_SEND_PACKET => (".send_packet", false),
    _DEL_GROUP_NOTICE => ("_del_group_notice", false),
    _GET_FRIEND_DRESS => ("_get_friend_dress", false),
    _GET_GROUP_NOTICE => ("_get_group_notice", false),
    _GET_MODEL_SHOW => ("_get_model_show", false),
    _MARK_ALL_AS_READ => ("_mark_all_as_read", false),
    _SEND_GROUP_NOTICE => ("_send_group_notice", false),
    _SET_MODEL_SHOW => ("_set_model_show", false),
    ADD_CUSTOM_FACE => ("add_custom_face", false),
    ADD_GROUP_TAG => ("add_group_tag", false),
    BOT_EXIT => ("bot_exit", false),
    CAN_SEND_IMAGE => ("can_send_image", false),
    CAN_SEND_RECORD => ("can_send_record", false),
    CANCEL_GROUP_ALBUM_MEDIA_LIKE => ("cancel_group_album_media_like", false),
    CANCEL_GROUP_TODO => ("cancel_group_todo", false),
    CHECK_URL_SAFELY => ("check_url_safely", false),
    CLEAN_CACHE => ("clean_cache", false),
    CLEAN_STREAM_TEMP_FILE => ("clean_stream_temp_file", false),
    CLICK_INLINE_KEYBOARD_BUTTON => ("click_inline_keyboard_button", false),
    COMMENT_QZONE => ("comment_qzone", false),
    COMMENT_QZONE_PUBLIC_FEED => ("comment_qzone_public_feed", false),
    COMPLETE_GROUP_TODO => ("complete_group_todo", false),
    CREATE_COLLECTION => ("create_collection", false),
    CREATE_FLASH_TASK => ("create_flash_task", false),
    CREATE_GROUP_FILE_FOLDER => ("create_group_file_folder", false),
    DEL_GROUP_ALBUM_MEDIA => ("del_group_album_media", false),
    DELETE_CUSTOM_FACE => ("delete_custom_face", false),
    DELETE_ESSENCE_MSG => ("delete_essence_msg", false),
    DELETE_FLASH_FILE => ("delete_flash_file", false),
    DELETE_FRIEND => ("delete_friend", false),
    DELETE_GROUP_FILE => ("delete_group_file", false),
    DELETE_GROUP_FILE_FOLDER => ("delete_group_file_folder", false),
    DELETE_GROUP_FOLDER => ("delete_group_folder", false),
    DELETE_GROUP_TAG => ("delete_group_tag", false),
    DELETE_MSG => ("delete_msg", false),
    DELETE_QZONE_MSG => ("delete_qzone_msg", false),
    DELETE_QZONE_PUBLIC_COMMENT => ("delete_qzone_public_comment", false),
    DELETE_QZONE_PUBLIC_REPLY => ("delete_qzone_public_reply", false),
    DO_GROUP_ALBUM_COMMENT => ("do_group_album_comment", false),
    DOWNLOAD_FILE => ("download_file", false),
    DOWNLOAD_FILE_IMAGE_STREAM => ("download_file_image_stream", true),
    DOWNLOAD_FILE_RECORD_STREAM => ("download_file_record_stream", true),
    DOWNLOAD_FILE_STREAM => ("download_file_stream", true),
    DOWNLOAD_FILESET => ("download_fileset", false),
    FETCH_CUSTOM_FACE => ("fetch_custom_face", false),
    FETCH_CUSTOM_FACE_DETAIL => ("fetch_custom_face_detail", false),
    FETCH_EMOJI_LIKE => ("fetch_emoji_like", false),
    FETCH_FACE_ENTITY => ("fetch_face_entity", false),
    FETCH_PTT_TEXT => ("fetch_ptt_text", false),
    FETCH_SUPER_FACE_ID => ("fetch_super_face_id", false),
    FETCH_SYS_FACES => ("fetch_sys_faces", false),
    FORWARD_FRIEND_SINGLE_MSG => ("forward_friend_single_msg", false),
    FORWARD_GROUP_SINGLE_MSG => ("forward_group_single_msg", false),
    FORWARD_QZONE_PUBLIC_FEED => ("forward_qzone_public_feed", false),
    FRIEND_POKE => ("friend_poke", false),
    GET_AI_CHARACTERS => ("get_ai_characters", false),
    GET_AI_RECORD => ("get_ai_record", false),
    GET_CLIENTKEY => ("get_clientkey", false),
    GET_COLLECTION_LIST => ("get_collection_list", false),
    GET_COOKIES => ("get_cookies", false),
    GET_CREDENTIALS => ("get_credentials", false),
    GET_CSRF_TOKEN => ("get_csrf_token", false),
    GET_DOUBT_FRIENDS_ADD_REQUEST => ("get_doubt_friends_add_request", false),
    GET_EMOJI_LIKES => ("get_emoji_likes", false),
    GET_ESSENCE_MSG_LIST => ("get_essence_msg_list", false),
    GET_FILE => ("get_file", false),
    GET_FILESET_ID => ("get_fileset_id", false),
    GET_FILESET_INFO => ("get_fileset_info", false),
    GET_FLASH_FILE_LIST => ("get_flash_file_list", false),
    GET_FLASH_FILE_URL => ("get_flash_file_url", false),
    GET_FORWARD_MSG => ("get_forward_msg", false),
    GET_FRIEND_LIST => ("get_friend_list", false),
    GET_FRIEND_MSG_HISTORY => ("get_friend_msg_history", false),
    GET_FRIENDS_WITH_CATEGORY => ("get_friends_with_category", false),
    GET_GROUP_ADMIN_PERMISSIONS => ("get_group_admin_permissions", false),
    GET_GROUP_ADMIN_SETTINGS => ("get_group_admin_settings", false),
    GET_GROUP_ALBUM_LIST => ("get_group_album_list", false),
    GET_GROUP_ALBUM_MEDIA_LIST => ("get_group_album_media_list", false),
    GET_GROUP_AT_ALL_REMAIN => ("get_group_at_all_remain", false),
    GET_GROUP_DETAIL_INFO => ("get_group_detail_info", false),
    GET_GROUP_FILE_SYSTEM_INFO => ("get_group_file_system_info", false),
    GET_GROUP_FILE_URL => ("get_group_file_url", false),
    GET_GROUP_FILES_BY_FOLDER => ("get_group_files_by_folder", false),
    GET_GROUP_HONOR_INFO => ("get_group_honor_info", false),
    GET_GROUP_IGNORE_ADD_REQUEST => ("get_group_ignore_add_request", false),
    GET_GROUP_IGNORED_NOTIFIES => ("get_group_ignored_notifies", false),
    GET_GROUP_INFO => ("get_group_info", false),
    GET_GROUP_INFO_EX => ("get_group_info_ex", false),
    GET_GROUP_LIST => ("get_group_list", false),
    GET_GROUP_MEMBER_INFO => ("get_group_member_info", false),
    GET_GROUP_MEMBER_LIST => ("get_group_member_list", false),
    GET_GROUP_MSG_HISTORY => ("get_group_msg_history", false),
    GET_GROUP_ROOT_FILES => ("get_group_root_files", false),
    GET_GROUP_SHARE_LINK => ("get_group_share_link", false),
    GET_GROUP_SHUT_LIST => ("get_group_shut_list", false),
    GET_GROUP_SIGNED_LIST => ("get_group_signed_list", false),
    GET_GROUP_SYSTEM_MSG => ("get_group_system_msg", false),
    GET_GROUP_TAGS => ("get_group_tags", false),
    GET_GROUP_TODO_LIST => ("get_group_todo_list", false),
    GET_IMAGE => ("get_image", false),
    GET_LOGIN_INFO => ("get_login_info", false),
    GET_MINI_APP_ARK => ("get_mini_app_ark", false),
    GET_MSG => ("get_msg", false),
    GET_MSG_EMOJI_LIKES => ("get_msg_emoji_likes", false),
    GET_ONLINE_CLIENTS => ("get_online_clients", false),
    GET_PRIVATE_FILE_URL => ("get_private_file_url", false),
    GET_PROFILE_LIKE => ("get_profile_like", false),
    GET_PTT_TEXT => ("get_ptt_text", false),
    GET_QUN_ALBUM_LIST => ("get_qun_album_list", false),
    GET_QZONE_FEED_DETAIL => ("get_qzone_feed_detail", false),
    GET_QZONE_FEEDS => ("get_qzone_feeds", false),
    GET_QZONE_HOME_FEEDS => ("get_qzone_home_feeds", false),
    GET_QZONE_MSG_DETAIL => ("get_qzone_msg_detail", false),
    GET_QZONE_MSG_LIST => ("get_qzone_msg_list", false),
    GET_QZONE_PROFILE => ("get_qzone_profile", false),
    GET_QZONE_PUBLIC_CAPABILITIES => ("get_qzone_public_capabilities", false),
    GET_QZONE_PUBLIC_COMMENTS => ("get_qzone_public_comments", false),
    GET_QZONE_PUBLIC_FEED_DETAIL => ("get_qzone_public_feed_detail", false),
    GET_QZONE_PUBLIC_FEEDS => ("get_qzone_public_feeds", false),
    GET_QZONE_PUBLIC_REPLIES => ("get_qzone_public_replies", false),
    GET_QZONE_SHARE_ARK => ("get_qzone_share_ark", false),
    GET_RECENT_CONTACT => ("get_recent_contact", false),
    GET_RECORD => ("get_record", false),
    GET_RECORD_TEXT => ("get_record_text", false),
    GET_RKEY => ("get_rkey", false),
    GET_RKEY_SERVER => ("get_rkey_server", false),
    GET_SHARE_LINK => ("get_share_link", false),
    GET_STATUS => ("get_status", false),
    GET_STRANGER_INFO => ("get_stranger_info", false),
    GET_UNIDIRECTIONAL_FRIEND_LIST => ("get_unidirectional_friend_list", false),
    GET_VERSION_INFO => ("get_version_info", false),
    GROUP_POKE => ("group_poke", false),
    LIKE_QZONE => ("like_qzone", false),
    LIST_FILESETS => ("list_filesets", false),
    MARK_GROUP_MSG_AS_READ => ("mark_group_msg_as_read", false),
    MARK_MSG_AS_READ => ("mark_msg_as_read", false),
    MARK_PRIVATE_MSG_AS_READ => ("mark_private_msg_as_read", false),
    MODIFY_CUSTOM_FACE => ("modify_custom_face", false),
    MOVE_CUSTOM_FACE_TO_FRONT => ("move_custom_face_to_front", false),
    MOVE_GROUP_FILE => ("move_group_file", false),
    NC_GET_PACKET_STATUS => ("nc_get_packet_status", false),
    NC_GET_RKEY => ("nc_get_rkey", false),
    NC_GET_USER_STATUS => ("nc_get_user_status", false),
    OCR_IMAGE => ("ocr_image", false),
    RENAME_FLASH_FILE => ("rename_flash_file", false),
    RENAME_GROUP_FILE => ("rename_group_file", false),
    RENAME_GROUP_FILE_FOLDER => ("rename_group_file_folder", false),
    REPLY_QZONE_PUBLIC_FEED => ("reply_qzone_public_feed", false),
    REQUEST_DECRYPT_KEY => ("request_decrypt_key", false),
    SEARCH_SYS_FACES => ("search_sys_faces", false),
    SEND_ARK_SHARE => ("send_ark_share", false),
    SEND_CUSTOM_FACE => ("send_custom_face", false),
    SEND_FLASH_MSG => ("send_flash_msg", false),
    SEND_FORWARD_MSG => ("send_forward_msg", false),
    SEND_GROUP_AI_RECORD => ("send_group_ai_record", false),
    SEND_GROUP_ARK_SHARE => ("send_group_ark_share", false),
    SEND_GROUP_FORWARD_MSG => ("send_group_forward_msg", false),
    SEND_GROUP_MSG => ("send_group_msg", false),
    SEND_GROUP_SIGN => ("send_group_sign", false),
    SEND_LIKE => ("send_like", false),
    SEND_MSG => ("send_msg", false),
    SEND_PACKET => ("send_packet", false),
    SEND_POKE => ("send_poke", false),
    SEND_PRIVATE_FORWARD_MSG => ("send_private_forward_msg", false),
    SEND_PRIVATE_MSG => ("send_private_msg", false),
    SEND_QZONE_MSG => ("send_qzone_msg", false),
    SEND_TUWEN_ARK => ("send_tuwen_ark", false),
    SET_DIY_ONLINE_STATUS => ("set_diy_online_status", false),
    SET_DOUBT_FRIENDS_ADD_REQUEST => ("set_doubt_friends_add_request", false),
    SET_ESSENCE_MSG => ("set_essence_msg", false),
    SET_FRIEND_ADD_REQUEST => ("set_friend_add_request", false),
    SET_FRIEND_REMARK => ("set_friend_remark", false),
    SET_FRIENDS_CATEGORY => ("set_friends_category", false),
    SET_GROUP_ADD_OPTION => ("set_group_add_option", false),
    SET_GROUP_ADD_REQUEST => ("set_group_add_request", false),
    SET_GROUP_ADMIN => ("set_group_admin", false),
    SET_GROUP_ADMIN_PERMISSIONS => ("set_group_admin_permissions", false),
    SET_GROUP_ADMIN_RECEIVE_VERIFY => ("set_group_admin_receive_verify", false),
    SET_GROUP_ALBUM_MEDIA_LIKE => ("set_group_album_media_like", false),
    SET_GROUP_ANONYMOUS => ("set_group_anonymous", false),
    SET_GROUP_ANONYMOUS_BAN => ("set_group_anonymous_ban", false),
    SET_GROUP_BAN => ("set_group_ban", false),
    SET_GROUP_CARD => ("set_group_card", false),
    SET_GROUP_KICK => ("set_group_kick", false),
    SET_GROUP_KICK_MEMBERS => ("set_group_kick_members", false),
    SET_GROUP_LEAVE => ("set_group_leave", false),
    SET_GROUP_MEMBER_INVITE_POLICY => ("set_group_member_invite_policy", false),
    SET_GROUP_MEMBER_PERMISSIONS => ("set_group_member_permissions", false),
    SET_GROUP_NAME => ("set_group_name", false),
    SET_GROUP_NEW_MEMBER_HISTORY_VISIBILITY => ("set_group_new_member_history_visibility", false),
    SET_GROUP_PORTRAIT => ("set_group_portrait", false),
    SET_GROUP_REACTION => ("set_group_reaction", false),
    SET_GROUP_REMARK => ("set_group_remark", false),
    SET_GROUP_ROBOT_ADD_OPTION => ("set_group_robot_add_option", false),
    SET_GROUP_SEARCH => ("set_group_search", false),
    SET_GROUP_SIGN => ("set_group_sign", false),
    SET_GROUP_SPECIAL_TITLE => ("set_group_special_title", false),
    SET_GROUP_TODO => ("set_group_todo", false),
    SET_GROUP_WHOLE_BAN => ("set_group_whole_ban", false),
    SET_INPUT_STATUS => ("set_input_status", false),
    SET_MSG_EMOJI_LIKE => ("set_msg_emoji_like", false),
    SET_ONLINE_STATUS => ("set_online_status", false),
    SET_QQ_AVATAR => ("set_qq_avatar", false),
    SET_QQ_PROFILE => ("set_qq_profile", false),
    SET_QZONE_BAN => ("set_qzone_ban", false),
    SET_QZONE_MSG_RIGHT => ("set_qzone_msg_right", false),
    SET_QZONE_PROFILE => ("set_qzone_profile", false),
    SET_QZONE_PUBLIC_COMMENT_LIKE => ("set_qzone_public_comment_like", false),
    SET_QZONE_PUBLIC_FOLLOW => ("set_qzone_public_follow", false),
    SET_QZONE_PUBLIC_LIKE => ("set_qzone_public_like", false),
    SET_QZONE_PUBLIC_UPVOTE => ("set_qzone_public_upvote", false),
    SET_RESTART => ("set_restart", false),
    SET_SELF_LONGNICK => ("set_self_longnick", false),
    SHARE_GROUP_EX => ("share_group_ex", false),
    SHARE_PEER => ("share_peer", false),
    TEST_DOWNLOAD_STREAM => ("test_download_stream", true),
    TRANS_GROUP_FILE => ("trans_group_file", false),
    TRANSLATE_EN2ZH => ("translate_en2zh", false),
    UNLIKE_QZONE => ("unlike_qzone", false),
    UPLOAD_FILE_STREAM => ("upload_file_stream", true),
    UPLOAD_FORWARD_MSG => ("upload_forward_msg", false),
    UPLOAD_FOWARD_MSG => ("upload_foward_msg", false),
    UPLOAD_GROUP_FILE => ("upload_group_file", false),
    UPLOAD_IMAGE_TO_QUN_ALBUM => ("upload_image_to_qun_album", false),
    UPLOAD_PRIVATE_FILE => ("upload_private_file", false),
    UPLOAD_VIDEO_TO_QUN_ALBUM => ("upload_video_to_qun_album", false),
}

pub const SNOWLUMA_STREAM_ACTIONS: &[&str] = &[
    actions::DOWNLOAD_FILE_IMAGE_STREAM,
    actions::DOWNLOAD_FILE_RECORD_STREAM,
    actions::DOWNLOAD_FILE_STREAM,
    actions::TEST_DOWNLOAD_STREAM,
    actions::UPLOAD_FILE_STREAM,
];

pub fn action_descriptor(action: &str) -> Option<&'static ActionDescriptor> {
    ACTION_CATALOG
        .binary_search_by(|descriptor| descriptor.name.cmp(action))
        .ok()
        .map(|index| &ACTION_CATALOG[index])
}

pub fn is_snowluma_action(action: &str) -> bool {
    action_descriptor(action).is_some()
}

pub fn is_snowluma_stream_action(action: &str) -> bool {
    action_descriptor(action).is_some_and(|descriptor| descriptor.streaming)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_unique_and_round_trip() {
        assert_eq!(SNOWLUMA_ACTIONS.len(), ACTION_CATALOG.len());
        assert!(SNOWLUMA_ACTIONS.windows(2).all(|pair| pair[0] < pair[1]));
        for (&name, descriptor) in SNOWLUMA_ACTIONS.iter().zip(ACTION_CATALOG) {
            assert_eq!(name, descriptor.name);
            assert_eq!(action_descriptor(name), Some(descriptor));
            assert!(is_snowluma_action(name));
        }
    }

    #[test]
    fn lookup_keeps_case_and_prefixes() {
        assert_eq!(action_descriptor(""), None);
        for &name in SNOWLUMA_ACTIONS {
            let uppercase = name.to_ascii_uppercase();
            let unprefixed = name.trim_start_matches(&['.', '_'][..]);
            for variant in [uppercase.as_str(), unprefixed] {
                assert_eq!(
                    action_descriptor(variant).map(|descriptor| descriptor.name),
                    SNOWLUMA_ACTIONS.contains(&variant).then_some(variant),
                );
            }
        }
    }

    #[test]
    fn stream_flags_match_the_stream_names() {
        let streaming: Vec<_> = ACTION_CATALOG
            .iter()
            .filter(|descriptor| descriptor.streaming)
            .map(|descriptor| descriptor.name)
            .collect();
        assert_eq!(streaming.as_slice(), SNOWLUMA_STREAM_ACTIONS);
        for &name in SNOWLUMA_ACTIONS {
            assert_eq!(
                is_snowluma_stream_action(name),
                SNOWLUMA_STREAM_ACTIONS.contains(&name),
            );
        }
        assert!(!is_snowluma_stream_action(""));
    }
}
