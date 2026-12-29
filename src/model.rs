use nim::{
    ConversationType, Friend, LastMessage, LocalConversation, Message, MessageAttachment,
    MessageType, Team,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Login,
    Conversations,
    Collections,
    Contacts,
    Me,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginField {
    AppKey,
    Account,
    Token,
    Mobile,
    SmsCode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginMode {
    Token,
    Sms,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainTab {
    Conversations,
    Collections,
    Contacts,
    Me,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactSection {
    None,
    Requests,
    Blacklist,
    Friends,
    Groups,
    Robots,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversationRow {
    pub avatar: Option<String>,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// Only generated placeholders may be translated, even if someone sends
    /// the exact same text as a file or recall marker.
    pub subtitle_is_label: bool,
    pub unread: u32,
    pub pinned: bool,
    pub muted: bool,
    pub kind: String,
    pub updated_at: u64,
    pub last_time: u64,
    pub team_departure: bool,
    pub last_message_id: Option<String>,
    pub outgoing_receipt: bool,
    pub last_mention: Option<String>,
    pub read_through: u64,
}

fn is_team_departure(last: &nim::LastMessage, owner: &str) -> bool {
    use nim::MessageNotificationType::*;
    if owner.is_empty() || last.message_type != Some(nim::MessageType::Notification) {
        return false;
    }
    let Some(nim::MessageAttachment::TeamNotification(note)) = &last.attachment else {
        return false;
    };
    match note.r#type {
        TeamKick | SuperTeamKick => note.target_ids.iter().any(|id| id == owner),
        TeamLeave | SuperTeamLeave => {
            last.message_refer
                .as_ref()
                .map(|r| r.sender_id.as_str())
                .or(last.sender_id.as_deref())
                == Some(owner)
        }
        TeamDismiss | SuperTeamDismiss => true,
        _ => false,
    }
}

impl ConversationRow {
    pub fn from_cloud(item: &nim::Conversation) -> Self {
        let mut row = Self::from_local(&LocalConversation {
            conversation_id: item.conversation_id.clone(),
            r#type: item.r#type,
            name: item.name.clone(),
            avatar: item.avatar.clone(),
            mute: item.mute,
            stick_top: item.stick_top,
            last_message: item.last_message.clone(),
            unread_count: item.unread_count,
            sort_order: item.sort_order,
            create_time: item.create_time,
            update_time: item.update_time,
            ..Default::default()
        });
        row.read_through = item.last_read_time;
        row
    }
    pub fn from_local(item: &LocalConversation) -> Self {
        let title = item
            .name
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| display_conversation_id(&item.conversation_id));
        let subtitle = item
            .last_message
            .as_ref()
            .map(last_message_preview)
            .unwrap_or_default();
        let last = item.last_message.as_ref();
        let reference = last.and_then(|m| m.message_refer.as_ref());
        let last_time = reference.map(|r| r.create_time).unwrap_or(0);
        let owner = item
            .conversation_id
            .split_once('|')
            .map(|(id, _)| id)
            .unwrap_or("");
        let normal = last.filter(|m| m.last_message_state != nim::LastMessageState::Revoked);
        let outgoing_receipt = item.r#type == ConversationType::P2P
            && last_time > 0
            && reference.is_some_and(|r| r.sender_id == owner)
            && normal.is_some_and(|m| {
                m.sending_state == Some(nim::MessageSendingState::Succeeded)
                    && !matches!(
                        m.message_type,
                        Some(MessageType::Notification | MessageType::Call)
                    )
            });
        let last_mention = reference
            .filter(|r| {
                item.unread_count > 0
                    && matches!(
                        item.r#type,
                        ConversationType::Team | ConversationType::SuperTeam
                    )
                    && !r.message_client_id.is_empty()
                    && r.sender_id != owner
                    && normal
                        .is_some_and(|m| mentions_account(m.server_extension.as_deref(), owner))
            })
            .map(|r| r.message_client_id.clone());
        Self {
            avatar: item.avatar.clone(),
            id: item.conversation_id.clone(),
            title,
            subtitle_is_label: matches!(subtitle, std::borrow::Cow::Borrowed(_)),
            subtitle: subtitle.into_owned(),
            unread: item.unread_count,
            pinned: item.stick_top,
            muted: item.mute,
            kind: conversation_kind(item.r#type),
            updated_at: item.update_time,
            last_time,
            last_message_id: reference
                .map(|r| r.message_client_id.clone())
                .filter(|s| !s.is_empty()),
            team_departure: matches!(
                item.r#type,
                ConversationType::Team | ConversationType::SuperTeam
            ) && normal.is_some_and(|m| is_team_departure(m, owner)),
            outgoing_receipt,
            last_mention,
            read_through: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ContactRow {
    pub activity_time: u64,
    pub request_status: Option<&'static str>,
    pub request_team: Option<String>,
    pub team_action: Option<nim::TeamJoinActionType>,
    pub nickname: Option<String>,
    pub team: Option<Team>,
    pub alias: String,
    pub avatar: Option<String>,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// Whether the SDK supplied a signature or note to preserve verbatim.
    pub has_note: bool,
    pub kind: String,
}

impl ContactRow {
    pub fn is_discussion(&self) -> bool {
        self.team.as_ref().is_some_and(|t| t.is_discussion)
    }
    pub fn from_friend(friend: &Friend) -> Self {
        let title = friend
            .alias
            .clone()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| friend.user_profile.name.clone())
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| friend.account_id.clone());
        Self {
            nickname: friend.user_profile.name.clone(),
            id: friend.account_id.clone(),
            title,
            has_note: friend
                .user_profile
                .sign
                .as_ref()
                .is_some_and(|v| !v.trim().is_empty()),
            subtitle: friend
                .user_profile
                .sign
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| format!("账号：{}", friend.account_id)),
            kind: "好友".to_owned(),
            avatar: friend.user_profile.avatar.clone(),
            alias: friend.alias.clone().unwrap_or_default(),
            ..Default::default()
        }
    }

    pub fn from_friend_request(request: &nim::FriendAddApplication, current_account: &str) -> Self {
        let incoming = request.recipient_account_id == current_account;
        let account_id = if incoming {
            request.applicant_account_id.clone()
        } else {
            request.recipient_account_id.clone()
        };
        let postscript = request
            .postscript
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "暂无附言".to_owned());
        Self {
            id: friend_request_key(request),
            activity_time: request.timestamp.max(request.update_timestamp),
            request_status: match request.status {
                nim::FriendAddApplicationStatus::Agreed
                | nim::FriendAddApplicationStatus::DirectAdd => Some("已同意"),
                nim::FriendAddApplicationStatus::Rejected => Some("已拒绝"),
                nim::FriendAddApplicationStatus::Expired => Some("已过期"),
                _ => None,
            },
            has_note: request
                .postscript
                .as_ref()
                .is_some_and(|v| !v.trim().is_empty()),
            title: account_id.clone(),
            subtitle: format!(
                "{}好友申请 · {}",
                if incoming { "收到" } else { "发出" },
                postscript
            ),
            kind: "好友申请".to_owned(),
            ..Default::default()
        }
    }

    pub fn from_ai_user(user: &nim::AIUser) -> Self {
        let title = user
            .name
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| user.account_id.clone());
        Self {
            id: user.account_id.clone(),
            title,
            has_note: user.sign.as_ref().is_some_and(|v| !v.trim().is_empty()),
            subtitle: user
                .sign
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "AI 机器人".to_owned()),
            kind: "机器人".to_owned(),
            ..Default::default()
        }
    }

    pub fn from_team(team: &Team) -> Self {
        // Older Electron clients represent discussions as normal teams.
        // Normalize the flag once for directory, search and permission checks.
        let mut team = team.clone();
        team.is_discussion |= team
            .server_extension
            .as_deref()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            .is_some_and(|ext| ext["im_ui_kit_group"] == true);
        let label = if team.is_discussion {
            "讨论组"
        } else {
            "群组"
        };
        let title = if team.name.trim().is_empty() {
            team.team_id.clone()
        } else {
            team.name.clone()
        };
        Self {
            id: team.team_id.clone(),
            activity_time: team.team_member_time.unwrap_or(team.create_time),
            title,
            subtitle: format!("{} 人 · {label}", team.member_count),
            kind: "群组".to_owned(),
            avatar: team.avatar.clone(),
            team: Some(team),
            ..Default::default()
        }
    }

    pub fn conversation_id(&self, account: &str) -> String {
        match self.team.as_ref().map(|t| t.team_type) {
            Some(nim::TeamType::Super) => super_team_conversation_id(account, &self.id),
            Some(_) => team_conversation_id(account, &self.id),
            None => p2p_conversation_id(account, &self.id),
        }
    }

    pub fn from_team_join_action(action: &nim::TeamJoinActionInfo) -> Self {
        use nim::TeamJoinActionType::*;
        let action_name = match action.action_type {
            Invitation | RejectInvitation | AcceptInvitation => "群邀请",
            Application | RejectApplication | AcceptApplication => "群申请",
            _ => "群操作",
        };
        let status = match action.action_type {
            RejectApplication | RejectInvitation => Some("已拒绝"),
            AcceptApplication | AcceptInvitation => Some("已同意"),
            _ => match action.action_status {
                nim::TeamJoinActionStatus::Agreed => Some("已同意"),
                nim::TeamJoinActionStatus::Rejected => Some("已拒绝"),
                nim::TeamJoinActionStatus::Expired => Some("已过期"),
                _ => None,
            },
        };
        Self {
            id: team_request_key(action),
            activity_time: action.timestamp.max(action.update_timestamp),
            request_team: Some(action.team_id.clone()),
            team_action: Some(action.action_type),
            request_status: status,
            has_note: action
                .postscript
                .as_ref()
                .is_some_and(|s| !s.trim().is_empty()),
            title: action.team_id.clone(),
            subtitle: format!(
                "{} · {} · {}",
                action_name,
                team_action_actor(action),
                action
                    .postscript
                    .clone()
                    .unwrap_or_else(|| "暂无附言".to_owned())
            ),
            kind: action_name.to_owned(),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentPreview {
    pub kind: String,
    pub name: String,
    pub path: String,
    pub url: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u32,
}

impl AttachmentPreview {
    pub fn detail(&self) -> String {
        let mut detail = self.kind.clone();
        if self.duration_ms > 0 {
            detail.push_str(&format!(" · {}秒", self.duration_ms.div_ceil(1000)));
        }
        if self.size >= 1024 * 1024 {
            detail.push_str(&format!(" · {:.1} MB", self.size as f64 / 1048576.));
        } else if self.size > 0 {
            detail.push_str(&format!(" · {:.1} KB", self.size as f64 / 1024.));
        }
        detail
    }
    pub fn from_message(message: &Message) -> Option<Self> {
        let attachment = message.attachment.as_ref()?;
        match attachment {
            MessageAttachment::Image(item) => Some(Self {
                kind: "图片".to_owned(),
                name: item.name.clone(),
                path: item.path.clone(),
                url: item.url.clone(),
                size: item.size,
                width: item.width,
                height: item.height,
                duration_ms: 0,
            }),
            MessageAttachment::Audio(item) => Some(Self {
                kind: "音频".to_owned(),
                name: item.name.clone(),
                path: item.path.clone(),
                url: item.url.clone(),
                size: item.size,
                width: 0,
                height: 0,
                duration_ms: item.duration,
            }),
            MessageAttachment::Video(item) => Some(Self {
                kind: "视频".to_owned(),
                name: item.name.clone(),
                path: item.path.clone(),
                url: item.url.clone(),
                size: item.size,
                width: item.width,
                height: item.height,
                duration_ms: item.duration,
            }),
            MessageAttachment::File(item) => Some(Self {
                kind: "文件".to_owned(),
                name: item.name.clone(),
                path: item.path.clone(),
                url: item.url.clone(),
                size: item.size,
                width: 0,
                height: 0,
                duration_ms: 0,
            }),
            _ => None,
        }
    }

    pub fn resource(&self) -> Option<&str> {
        if !self.path.trim().is_empty() {
            Some(self.path.as_str())
        } else if !self.url.trim().is_empty() {
            Some(self.url.as_str())
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChatMessage {
    pub id: String,
    pub sender: String,
    pub text: String,
    pub kind: String,
    pub is_self: bool,
    pub timestamp: u64,
    pub source: Message,
    pub attachment: Option<AttachmentPreview>,
    pub recalled: bool,
    pub pinned: bool,
    pub quick_comments: std::collections::HashSet<(String, u64)>,
    pub peer_read: bool,
    pub team_receipt: Option<nim::TeamMessageReadReceipt>,
    pub sending_state: String,
    pub upload_state: String,
}

impl ChatMessage {
    pub fn from_sdk(message: &Message) -> Self {
        Self::from_owned(message.clone())
    }

    pub(crate) fn from_owned(message: Message) -> Self {
        let kind = message_type_name(message.message_type);
        Self {
            id: message.message_client_id.clone(),
            sender: if message.sender_name.is_empty() {
                message.sender_id.clone()
            } else {
                message.sender_name.clone()
            },
            text: if message.is_deleted {
                "[消息已删除]".to_owned()
            } else if message.text.trim().is_empty() {
                format!("[{kind}消息]")
            } else {
                message.text.clone()
            },
            kind: kind.to_owned(),
            is_self: message.is_self,
            timestamp: message.create_time,
            attachment: AttachmentPreview::from_message(&message),
            recalled: message.is_deleted,
            pinned: false,
            quick_comments: Default::default(),
            peer_read: false,
            team_receipt: None,
            sending_state: message
                .sending_state
                .map(|state| match state {
                    nim::MessageSendingState::Sending => "发送中".to_owned(),
                    nim::MessageSendingState::Succeeded => "已发送".to_owned(),
                    nim::MessageSendingState::Failed => "发送失败".to_owned(),
                    _ => String::new(),
                })
                .unwrap_or_default(),
            upload_state: message
                .attachment_upload_state
                .map(|state| match state {
                    nim::MessageAttachmentUploadState::Uploading => "上传中".to_owned(),
                    nim::MessageAttachmentUploadState::Succeeded => "上传完成".to_owned(),
                    nim::MessageAttachmentUploadState::Failed => "上传失败".to_owned(),
                    _ => String::new(),
                })
                .unwrap_or_default(),
            source: message,
        }
    }
}

fn team_action_actor(action: &nim::TeamJoinActionInfo) -> &str {
    if action.operator_account_id.is_empty() {
        &action.from_account_id
    } else {
        &action.operator_account_id
    }
}
pub fn team_request_key(action: &nim::TeamJoinActionInfo) -> String {
    // Electron keeps the latest action per group, operator and action type.
    let actor = team_action_actor(action);
    format!(
        "team-request:{}:{}:{}:{}:{}",
        i32::from(action.team_type),
        action.team_id.len(),
        action.team_id,
        i32::from(action.action_type),
        actor
    )
}

// Legacy SDK deliveries also use Init for result notifications. They
// contribute to the unread badge but never accept a second decision.
pub fn incoming_team_delivery(action: &nim::TeamJoinActionInfo, me: &str) -> bool {
    use nim::TeamJoinActionType::*;
    if action.action_status != nim::TeamJoinActionStatus::Init
        || me.is_empty()
        || action.operator_account_id == me
    {
        return false;
    }
    match action.action_type {
        Application | Invitation => {
            action.from_account_id != me
                && (action.target_account_id.is_empty() || action.target_account_id == me)
        }
        // Decisions preserve the original applicant/inviter in from_account_id.
        RejectApplication | RejectInvitation | AcceptApplication | AcceptInvitation => {
            action.from_account_id == me
                || action.target_account_id == me
                || (action.from_account_id.is_empty() && action.target_account_id.is_empty())
        }
        _ => false,
    }
}

pub fn incoming_team_request(action: &nim::TeamJoinActionInfo, me: &str) -> bool {
    incoming_team_delivery(action, me)
        && matches!(
            action.action_type,
            nim::TeamJoinActionType::Invitation | nim::TeamJoinActionType::Application
        )
}

pub fn friend_request_key(request: &nim::FriendAddApplication) -> String {
    format!(
        "friend-request:{}:{}:{}",
        request.applicant_account_id.len(),
        request.applicant_account_id,
        request.recipient_account_id
    )
}

/// Build a V2 conversation ID from the current account, type, and target.
///
/// V2 conversation IDs are scoped to the logged-in account. The same P2P
/// relationship therefore has a different ID on each side of the conversation.
pub fn conversation_id(account: &str, kind: ConversationType, target_id: &str) -> String {
    format!("{account}|{}|{target_id}", i32::from(kind))
}

pub fn p2p_conversation_id(account: &str, target_id: &str) -> String {
    conversation_id(account, ConversationType::P2P, target_id)
}

pub fn team_conversation_id(account: &str, target_id: &str) -> String {
    conversation_id(account, ConversationType::Team, target_id)
}

pub fn super_team_conversation_id(account: &str, target_id: &str) -> String {
    conversation_id(account, ConversationType::SuperTeam, target_id)
}

/// Parse the V2 conversation type and target from an ID.
///
/// The account prefix is intentionally ignored here. Callers that need to
/// validate that the ID belongs to the current login should compare the first
/// segment with that account before using the result.
pub fn parse_conversation_id(id: &str) -> Option<(ConversationType, &str)> {
    let mut parts = id.splitn(3, '|');
    let account = parts.next()?;
    let type_id = parts.next()?;
    let target = parts.next()?;
    if account.is_empty() || target.is_empty() {
        return None;
    }
    let kind = match type_id {
        "1" => ConversationType::P2P,
        "2" => ConversationType::Team,
        "3" => ConversationType::SuperTeam,
        _ => return None,
    };
    Some((kind, target))
}

pub fn display_conversation_id(id: &str) -> String {
    if let Some((_, target_id)) = parse_conversation_id(id) {
        return target_id.to_owned();
    }
    id.strip_prefix("p2p-")
        .or_else(|| id.strip_prefix("team-"))
        .or_else(|| id.strip_prefix("superTeam-"))
        .or_else(|| id.strip_prefix("p2p|"))
        .or_else(|| id.strip_prefix("team|"))
        .or_else(|| id.strip_prefix("super_team|"))
        .unwrap_or(id)
        .to_owned()
}

pub fn message_type_name(kind: MessageType) -> &'static str {
    match kind {
        MessageType::Text => "文本",
        MessageType::Image => "图片",
        MessageType::Audio => "音频",
        MessageType::Video => "视频",
        MessageType::Location => "位置",
        MessageType::Notification => "通知",
        MessageType::File => "文件",
        MessageType::Tip => "提醒",
        MessageType::Robot => "机器人",
        MessageType::Call => "话单",
        MessageType::Custom => "自定义",
        _ => "其他",
    }
}

fn conversation_kind(kind: ConversationType) -> String {
    match kind {
        ConversationType::P2P => "单聊".to_owned(),
        ConversationType::Team | ConversationType::SuperTeam => "群聊".to_owned(),
        _ => "会话".to_owned(),
    }
}

pub(crate) fn mentions_account(extension: Option<&str>, account: &str) -> bool {
    extension
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .is_some_and(|v| {
            v["yxAitMsg"].as_object().is_some_and(|entries| {
                entries.contains_key(account) || entries.contains_key("ait_all")
            })
        })
}

fn last_message_preview(message: &LastMessage) -> std::borrow::Cow<'static, str> {
    use MessageType::*;
    if message.last_message_state == nim::LastMessageState::Revoked {
        return "撤回了一条消息".into();
    }
    if message.message_type == Some(Notification) {
        return "[通知消息]".into();
    }
    if message.sending_state == Some(nim::MessageSendingState::Failed) {
        return "[发送失败]".into();
    }
    let merged = |s: &str| {
        serde_json::from_str::<serde_json::Value>(s).is_ok_and(|value| value["type"] == 101)
    };
    match message.message_type {
        Some(Image) => "[图片消息]",
        Some(Audio) => "[音频消息]",
        Some(Video) => "[视频消息]",
        Some(File) => "[文件消息]",
        Some(Location) => "[地理位置消息]",
        Some(Robot) => "[机器消息]",
        Some(Call) => "[话单消息]",
        Some(Tip) => "[提示消息]",
        Some(Custom)
            if message.attachment.as_ref().is_some_and(|a| merged(a.raw()))
                || merged(&message.text) =>
        {
            "[聊天记录]"
        }
        Some(Custom) if message.text.is_empty() => "[自定义消息]",
        _ => return message.text.replace(['\r', '\n'], " ").into(),
    }
    .into()
}

fn display_date(timestamp_ms: u64, today: chrono::NaiveDate, detailed: bool) -> String {
    use chrono::Datelike;
    if timestamp_ms == 0 {
        return String::new();
    }
    let Some(time) = i64::try_from(timestamp_ms)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
    else {
        return String::new();
    };
    let time = time.with_timezone(&chrono::Local);
    let day = time.date_naive();
    let pattern = if day == today {
        if detailed { "%H:%M:%S" } else { "%H:%M" }
    } else if !detailed && Some(day) == today.pred_opt() {
        return "昨天".into();
    } else if day.year() == today.year() {
        if detailed { "%m-%d %H:%M:%S" } else { "%m-%d" }
    } else if detailed {
        "%Y-%m-%d %H:%M:%S"
    } else {
        "%Y-%m-%d"
    };
    time.format(pattern).to_string()
}
pub fn format_time(timestamp_ms: u64) -> String {
    display_date(timestamp_ms, chrono::Local::now().date_naive(), false)
}
pub fn message_time(timestamp_ms: u64) -> String {
    display_date(timestamp_ms, chrono::Local::now().date_naive(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_parses_v2_conversation_ids() {
        let p2p = p2p_conversation_id("alice", "bob");
        let team = team_conversation_id("alice", "team-42");
        let super_team = super_team_conversation_id("alice", "super-42");

        assert_eq!(p2p, "alice|1|bob");
        assert_eq!(team, "alice|2|team-42");
        assert_eq!(super_team, "alice|3|super-42");
        assert_eq!(
            parse_conversation_id(&p2p),
            Some((ConversationType::P2P, "bob"))
        );
        assert_eq!(
            parse_conversation_id(&team),
            Some((ConversationType::Team, "team-42"))
        );
        assert_eq!(
            parse_conversation_id(&super_team),
            Some((ConversationType::SuperTeam, "super-42"))
        );
    }

    #[test]
    fn displays_current_and_legacy_conversation_ids() {
        assert_eq!(display_conversation_id("alice|1|bob"), "bob");
        assert_eq!(display_conversation_id("alice|2|42"), "42");
        assert_eq!(display_conversation_id("alice|3|42"), "42");
        assert_eq!(display_conversation_id("p2p-alice"), "alice");
        assert_eq!(display_conversation_id("team-42"), "42");
        assert_eq!(display_conversation_id("superTeam-42"), "42");
        assert_eq!(display_conversation_id("p2p|alice"), "alice");
        assert_eq!(display_conversation_id("custom"), "custom");
    }

    #[test]
    fn formats_sdk_millisecond_timestamp_as_clock_time() {
        assert_eq!(format_time(0), "");
        use chrono::TimeZone;
        let local = chrono::Local
            .with_ymd_and_hms(2025, 6, 7, 13, 7, 0)
            .unwrap();
        let stamp = local.timestamp_millis() as u64;
        let day = local.date_naive();
        assert_eq!(display_date(stamp, day, false), "13:07");
        assert_eq!(display_date(stamp, day, true), "13:07:00");
        assert_eq!(display_date(stamp, day.succ_opt().unwrap(), false), "昨天");
        assert_eq!(
            display_date(stamp, day + chrono::Days::new(5), false),
            "06-07"
        );
        assert_eq!(
            display_date(stamp, day + chrono::Days::new(365), true),
            "2025-06-07 13:07:00"
        );
        assert_eq!(format_time(u64::MAX), "");
    }

    #[test]
    fn distinguishes_legacy_requests_and_super_teams() {
        let mut invitation = nim::TeamJoinActionInfo {
            team_id: "42".into(),
            operator_account_id: "bob".into(),
            ..Default::default()
        };
        let key = team_request_key(&invitation);
        assert!(incoming_team_request(&invitation, "alice"));
        assert!(!incoming_team_request(&invitation, "bob"));
        invitation.operator_account_id = "carol".into();
        assert_ne!(key, team_request_key(&invitation));
        let contact = ContactRow::from_team(&Team {
            team_id: "42".into(),
            team_type: nim::TeamType::Super,
            ..Default::default()
        });
        assert_eq!(contact.conversation_id("alice"), "alice|3|42");
    }
}
