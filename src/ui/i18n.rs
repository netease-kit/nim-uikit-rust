//! Display strings only. SDK kinds, identifiers, user content and emoji codes
//! keep their original values. GPUI dispatch and painting use one UI thread.
use crate::store::Language;
use std::cell::Cell;

thread_local! {
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::Chinese) };
}

pub fn set(language: Language) {
    LANGUAGE.set(language);
}

pub fn english() -> bool {
    LANGUAGE.get() == Language::English
}

pub fn t(key: &str) -> &str {
    if !english() {
        return key;
    }
    match key {
        "邀请成员权限" => "Who can invite",
        "置顶消息权限" => "Who can pin messages",
        "入群审核" => "Approve join requests",
        "编辑管理员" => "Edit managers",
        "修改群管理员成功" => "Managers updated",
        "@所有人权限" => "Who can mention everyone",
        "群主和管理员" => "Owner and managers",
        "添加群成员" => "Add members",
        "修改群资料权限" => "Who can edit team info",
        "邀请需同意" => "Require invitation acceptance",
        "邀请已发送" => "Invitations sent",
        "逐条转发" => "Forward individually",
        "转发成功" => "Forwarded",
        "个人信息" => "My profile",
        "上传头像" => "Upload profile picture",
        "查找" => "Search",
        "查找失败" => "Search failed",
        "仅限邀请" => "Invite only",
        "处理中…" => "Working…",
        "入群申请已发送" => "Join request sent",
        "是否确认解散该群聊？" => "Disband this team?",
        "确认删除该好友？" => "Delete this friend?",
        "你确认要退出登录？" => "Log out?",
        "是否确认移出该群成员？" => "Remove this member?",
        "群名称不能为空" => "Team name cannot be empty",
        "是否确认退出该群聊？" => "Leave this team?",
        "移除群会话失败" => "Failed to remove the team conversation",
        "加入群组成功" => "Joined the team",
        "群组人数达到上限" => "The team is full",
        "加入群组失败" => "Failed to join the team",
        "提醒" => "Reminder",
        "我已经同意了你的申请，现在开始聊天吧~" => {
            "I have accepted your friend request, let's start chatting!"
        }
        "请先处理当前草稿" => "Finish your current draft first",
        "重新编辑" => "Edit again",
        "此消息已撤回" => "This message was recalled",
        "请先处理当前草稿或检查撤回时间" => {
            "Finish your draft or check the recall time"
        }
        "重新上传" => "Retry upload",
        "你撤回了一条消息" => "You recalled a message",
        "存在不可转发的消息体" => "Some messages cannot be forwarded",
        "逐条转发限制10条消息" => "Forward up to 10 messages individually",
        "没有更多数据了" => "No more results",
        "当前群设置为禁言" => "This team is muted",
        "搜索群成员" => "Search members",
        "请输入邮箱" => "Enter email",
        "全体成员" => "Everyone",
        "已过期" => "Expired",
        "昵称" => "Nickname",
        "个性签名" => "Signature",
        "已收藏" => "Saved",
        "成员或权限已变更，请重新选择" => {
            "Membership or permissions changed. Select again."
        }
        " 已参与" => " · You",
        "(在线)" => "(Online)",
        "(离线)" => "(Offline)",
        "AI 数字人" => "AI Assistant",
        "AI 机器人" => "AI Robot",
        "Rust + GPUI PC 端 UIKit" => "Rust + GPUI Desktop UIKit",
        "[图片消息]" => "[Image]",
        "[地理位置消息]" => "[Location]",
        "[提示消息]" => "[Tip]",
        "[有人@我]" => "[Mentioned]",
        "[机器消息]" => "[Robot]",
        "[消息已删除]" => "[Deleted]",
        "[消息已撤回]" => "[Recalled]",
        "[聊天记录]" => "[Chat history]",
        "[自定义消息]" => "[Custom message]",
        "[视频消息]" => "[Video]",
        "[话单消息]" => "[Call]",
        "[语音消息]" => "[Audio]",
        "[音频消息]" => "[Audio]",
        "批量删除限制50条消息" => "Select up to 50 messages to delete",
        "下载" => "Download",
        "下载图片" => "Download image",
        "个人资料" => "Profile",
        "个人资料已更新" => "Profile updated",
        "云" => "Cloud",
        "云端会话同步失败" => "Cloud conversation sync failed",
        "云端会话同步失败，请检查应用是否已开通云端会话" => {
            "Cloud conversation sync failed. Check if this feature is enabled for the app."
        }
        "仅用于体验云信产品功能，请勿轻信汇款、中奖等涉及钱款的信息，勿拨打陌生电话，谨防受骗。" => {
            "For test only. Beware of money transfer, lottery winnings & strange call scams."
        }
        "会话" => "Session",
        "会话分组" => "Conversation groups",
        "会话分组已创建" => "Conversation group created",
        "会话分组需要在设置中开启云端会话并重新登录" => {
            "Enable cloud conversations in Settings and sign in again to use groups."
        }
        "会话设置" => "Chat settings",
        "你已不在该群聊中" => "You are no longer in this team",
        "你已被禁言" => "You are muted",
        "你是讨论组创建者，退出将解散讨论组，所有成员都将离开。确认继续吗？" => {
            "Leaving as the creator will disband the discussion group for everyone. Continue?"
        }
        "使用 nim Rust SDK 登录云信 IM" => "Sign in to NIM using the Rust SDK",
        "保存" => "Save",
        "保存备注" => "Save alias",
        "保存备注失败" => "Failed to save alias",
        "保存成功" => "Saved",
        "保存机器人成功" => "Robot saved",
        "保存群资料" => "Save team info",
        "保存资料" => "Save profile",
        "保留本机记录" => "Save history locally",
        "停止生成" => "Stop generating",
        "免打扰" => "Mute",
        "全体成员可 @所有人" => "Everyone can @all",
        "全体成员可编辑群信息" => "Everyone can edit team info",
        "全体成员可邀请新成员" => "Everyone can invite members",
        "全员禁言中" => "All members are muted",
        "全部会话" => "All conversations",
        "全部成员已读" => "All Read",
        "全部成员未读" => "All Unread",
        "关闭" => "Close",
        "关闭本机记录" => "Disable local history",
        "关闭窗口" => "Close Window",
        "关闭行为" => "Close Behavior",
        "关闭设置" => "Close settings",
        "关闭非好友提示" => "Dismiss privacy reminder",
        "分组删除后，其中的会话不会被删除，确认继续吗？" => {
            "Conversations will remain after you delete this group. Continue?"
        }
        "分组已创建，部分会话未能加入" => {
            "Group created. Some conversations could not be added."
        }
        "切换后下次登录生效" => "Applies at next login",
        "创建" => "Create",
        "创建中…" => "Creating…",
        "创建机器人" => "Create Robot",
        "创建机器人成功" => "Robot created",
        "创建群组" => "Create Team",
        "创建讨论组" => "Create Discussion",
        "删除" => "Delete",
        "删除会话" => "Delete",
        "删除会话不会删除好友关系，确认继续吗？" => {
            "Deleting the conversation keeps your friendship. Continue?"
        }
        "删除分组" => "Delete group",
        "删除好友" => "Delete Friend",
        "删除子会话" => "Delete sub-session",
        "删除成功" => "Deleted",
        "删除收藏" => "Delete collection",
        "删除机器人" => "Delete Robot",
        "删除机器人成功" => "Robot deleted",
        "删除消息" => "Delete message",
        "刷新" => "Refresh",
        "刷新 Token" => "Refresh Token",
        "刷新 Token 成功" => "Token refreshed",
        "刷新后原 Token 将立即失效，是否继续？" => {
            "The current token will stop working immediately. Continue?"
        }
        "加入分组" => "Add to group",
        "加入群组" => "Join Team",
        "加入黑名单" => "Block",
        "加载中…" => "Loading…",
        "加载失败，点击重试" => "Load failed, click to retry",
        "加载更多" => "Load more",
        "单聊" => "Chat",
        "原图" => "Original",
        "去聊天" => "Go to Chat",
        "发消息" => "Chat",
        "发送" => "Send",
        "发送中…" => "Sending…",
        "发送失败" => "Send failed",
        "查看引用消息" => "View quoted message",
        "引用原消息" => "Reply to original message",
        "引用消息已删除或撤回" => "Quoted message deleted or recalled",
        "正在发送，请稍后再试" => "Sending, please try again later",
        "该消息无法重发" => "Cannot resend this message",
        "对方已将你拉黑，消息发送失败" => {
            "This person has blocked you. Message not sent"
        }
        "双方关系已解除，如需沟通，请申请" => {
            "Send a friend request to start chatting again"
        }
        "触发敏感词" => "Sensitive content detected",
        "网络异常，发送失败" => "Network error, sending failed",
        "发送已读回执" => "Send read receipt",
        "发送消息" => "Send Message",
        "发送给" => "Send to",
        "发送给 " => "Send to ",
        "取消" => "Cancel",
        "取消上传" => "Cancel upload",
        "取消中…" => "Canceling…",
        "取消免打扰" => "Unmute",
        "取消多选" => "Cancel selection",
        "取消收藏" => "Remove from collection",
        "取消标记" => "Unmark",
        "取消点赞" => "Unlike",
        "取消管理员" => "Remove manager",
        "取消置顶" => "Unpin Chat",
        "只有自己发送的文本消息可以编辑" => {
            "You can only edit your own text messages."
        }
        "合并转发" => "Merge Forward",
        "同意" => "Accept",
        "同意申请" => "Accept request",
        "回到底部" => "back to bottom",
        "回复" => "Reply",
        "回复失败" => "Reply failed",
        "固定账号登录" => "Fixed Account Login",
        "图片" => "Image",
        "图片加载失败" => "Image failed to load",
        "图片和视频" => "Photos and videos",
        "图片预览" => "Image preview",
        "备注" => "Alias",
        "备注已保存" => "Alias saved",
        "复制" => "Copy",
        "复制完整配置" => "Copy Full Config",
        "复制成功" => "Copied",
        "多选" => "Multi-select",
        "女" => "Female",
        "好友" => "Friend",
        "好友备注" => "Friend alias",
        "好友申请" => "Friend request",
        "好友申请已发送" => "Request Sent",
        "子会话" => "Sub-session",
        "子会话名称" => "Sub-session name",
        "定位消息" => "Jump to message",
        "将删除该数字人保存在本机的问答。当前登录期间仍可查看，确认关闭吗？" => {
            "Delete the local history for this assistant? It will remain visible until you sign out."
        }
        "小信 AI · 子会话" => "Xiaoxin AI · Sub-sessions",
        "已停止生成" => "Generation stopped",
        "已删除好友" => "Friend deleted",
        "已删除该数字人的本机记录" => "Local history deleted",
        "已加入黑名单" => "Blocked",
        "已发送已读回执" => "Read receipt sent",
        "已发送群邀请" => "Invitation sent",
        "已取消上传" => "Upload canceled",
        "已取消收藏" => "Removed from collection",
        "已同意" => "Accepted",
        "已拒绝" => "Rejected",
        "已更改，下次登录生效" => "Updated. Applies at next login",
        "已申请" => "Requested",
        "已移出成员" => "Member removed",
        "已移出黑名单" => "Unblocked",
        "已解散群聊" => "Team disbanded",
        "已读" => "Read",
        "已转让群主" => "Ownership transferred",
        "已连接" => "Connected",
        "已退出登录" => "Logged out",
        "已退出群组" => "Left team",
        "应用 ID（AppKey）" => "AppKey",
        "当前IM连接已断开，正在重连..." => {
            "The current IM connection has been disconnected and is reconnecting…"
        }
        "当前离线，暂无法新建会话" => "You are offline. Cannot create a session now",
        "当前系统无法解码此媒体，请下载后播放" => {
            "Download this file to play it with another app."
        }
        "当前网络不可用，请检查你当前网络设置。" => {
            "Network is unavailable, please check network settings."
        }
        "快捷评论" => "Quick comment",
        "性别" => "Gender",
        "您已被踢下线" => "Signed out remotely",
        "您已被踢下线，请重新登录" => "You were signed out. Please log in again.",
        "您收到了新消息" => "new message coming",
        "成员" => "Member",
        "我在群里的昵称" => "My nickname in the team",
        "我的" => "Me",
        "我的好友" => "My Friends",
        "我的收藏" => "My collection",
        "我的机器人" => "My Robots",
        "我的群昵称已更新" => "Team nickname updated",
        "我的群聊" => "My Teams",
        "手机" => "Phone",
        "手机号" => "Phone",
        "手机验证码" => "SMS login",
        "打开文件" => "Open file",
        "找不到该子会话" => "Sub-session not found",
        "拒绝" => "Reject",
        "拒绝申请" => "Reject request",
        "按群权限开放" => "Depends on team permissions",
        "搜索" => "Search",
        "搜索会话" => "Search conversations",
        "搜索好友" => "Search friends",
        "搜索子会话" => "Search sub-sessions",
        "搜索当前会话" => "Search this chat",
        "搜索聊天内容" => "Search chat content",
        "搜索聊天记录" => "Search Chat History",
        "搜索联系人" => "Search contacts",
        "撤回" => "Recall",
        "撤回后消息会对所有端显示为已撤回，确认继续吗？" => {
            "The message will appear as recalled on all devices. Continue?"
        }
        "已超过时间无法撤回" => "The time limit for recalling this message has passed",
        "播放失败，可下载后查看" => "Playback failed. Download to play.",
        "播放视频" => "Play video",
        "播放音频" => "Play audio",
        "收到新消息时显示系统通知" => "Show system alerts for new messages",
        "收藏" => "Collection",
        "收藏已删除或消息无法转发" => "Item deleted or forwarding unavailable",
        "收起分组" => "Collapse groups",
        "放大" => "Zoom in",
        "文件" => "File",
        "文本" => "Text",
        "新会话" => "New session",
        "新建" => "New",
        "新建子会话" => "New sub-session",
        "无效的保存路径" => "Invalid save path",
        "无法保存附件" => "Unable to save attachment",
        "无法创建临时文件" => "Unable to create a temporary file",
        "无法创建播放器" => "Unable to create player",
        "无法发送系统通知，请检查通知权限" => {
            "Could not send notification. Check notification permissions."
        }
        "无法打开该子会话" => "Unable to open sub-session",
        "无法播放此媒体" => "Playback unavailable",
        "无法读取数字人历史，保留原文件" => {
            "Could not read assistant history. The original file was retained."
        }
        "昨天" => "Yesterday",
        "是否开启云端会话" => "Enable Cloud Conversations",
        "是否开启云端搜索" => "Enable Cloud Search",
        "是否开启群管理员功能" => "Enable Team Managers",
        "是否确认删除该子会话？" => "Delete this sub-session?",
        "是否确认删除该机器人？" => "Delete this robot?",
        "是否确认删除选中的消息？" => {
            "Are you sure you want to delete the selected messages?"
        }
        "是否确认退出该讨论组？" => "Leave this discussion group?",
        "暂无" => "None",
        "暂无会话" => "No conversations",
        "暂无可预览资源" => "Preview unavailable",
        "暂无好友" => "No Friends",
        "暂无已读信息" => "No read receipts",
        "暂无搜索结果" => "No results found",
        "暂无收藏" => "No collection",
        "暂无收藏消息" => "No saved messages",
        "暂无机器人" => "No robots",
        "暂无消息，发送第一条消息吧" => "No messages yet. Send the first one.",
        "暂无群组" => "No teams",
        "暂无群资料" => "No team information",
        "暂无附言" => "No message",
        "暂无验证消息" => "No Verification Messages",
        "暂无黑名单" => "No Blocked Contacts",
        "暂无黑名单联系人" => "No blocked contacts",
        "暂未支持" => "Unavailable",
        "更多" => "More",
        "更多操作" => "More actions",
        "最多选择 200 位好友" => "Select up to 200 friends",
        "最小化到任务栏" => "Minimize to taskbar",
        "最小化到程序坞" => "Minimize to Dock",
        "最近会话" => "Recent",
        "未找到好友" => "No friends found",
        "未找到相关子会话" => "No matching sub-sessions",
        "未找到相关消息" => "No matching messages",
        "未找到群成员" => "No members found",
        "未知" => "Unknown",
        "未读" => "Unread",
        "本机记录设置失败" => "Failed to change local history settings",
        "本次问答未能保存到本机" => "Could not save this conversation locally",
        "机器人" => "Robot",
        "机器人名片" => "Robot profile",
        "机器人名称" => "Robot Name",
        "机器人头像" => "Robot Avatar",
        "机器人数量已达上限" => "Robot limit reached",
        "机器人昵称" => "Robot name",
        "机器人配置串" => "Robot Config",
        "查找聊天记录" => "Search chat history",
        "查看名片" => "View profile",
        "查看已读详情" => "View read receipts",
        "查看消息" => "View message",
        "查看配置串" => "View Config",
        "查看附件" => "View attachment",
        "标为已读" => "Mark as read",
        "标记" => "Mark",
        "桌面在线时手机推送" => "Mobile push while desktop is online",
        "桌面消息通知" => "Desktop Notifications",
        "桌面通知偏好未能保存" => "Could not save desktop notification preferences",
        "欢迎使用云信" => "Welcome to Netease NIM",
        "正在下载附件…" => "Downloading…",
        "正在准备视频…" => "Preparing video…",
        "正在加载…" => "Loading…",
        "正在发送验证码…" => "Sending code…",
        "正在同步子会话…" => "Syncing sub-session…",
        "正在同步或不可用" => "Syncing or unavailable",
        "正在回复…" => "Replying…",
        "正在搜索…" => "Searching…",
        "正在确认通知权限" => "Checking permissions",
        "正在连接云信…" => "Connecting to NIM…",
        "正在验证短信验证码…" => "Verifying code…",
        "消息" => "Message",
        "消息与隐私设置" => "Messages and privacy",
        "消息已删除或撤回" => "Message deleted or recalled",
        "消息已失效" => "Message unavailable",
        "消息已收藏" => "Saved to collection",
        "消息操作" => "Message actions",
        "消息输入" => "Message input",
        "添加" => "Add",
        "添加好友" => "Add Friend",
        "添加好友账号" => "Friend account",
        "添加聊天成员" => "Add Chat Member",
        "清空" => "Clear",
        "清空搜索" => "Clear search",
        "点击右上角创建机器人" => "Create a robot from the top-right entry",
        "点赞" => "Like",
        "用户名片" => "Profile",
        "申请加入" => "Apply to Join Team",
        "男" => "Male",
        "留言" => "Add a comment",
        "登录" => "Log in",
        "登录中…" => "Logging in…",
        "登录令牌" => "Token",
        "登录失败" => "Login failed",
        "确定" => "OK",
        "确定删除该收藏吗？" => "Delete this saved message?",
        "确定要删除该好友吗？" => "Delete this friend?",
        "确认删除这条消息吗？" => "Delete this message?",
        "确认取消以下成员的管理员身份？" => "Remove this member as manager?",
        "确认将以下成员移出群聊？" => "Remove this member from the team?",
        "确认将以下成员设为管理员？" => "Make this member a manager?",
        "确认将群主转让给以下成员？转让后你将留在群内。" => {
            "Transfer ownership to this member? You will remain in the team."
        }
        "确认将该好友加入黑名单吗？" => "Block this friend?",
        "确认将该好友移出黑名单吗？" => "Unblock this friend?",
        "确认操作" => "Confirm action",
        "确认更新群设置？" => "Update team settings?",
        "确认继续吗？" => "Continue?",
        "确认解散该群聊？解散后所有成员都将离开，此操作无法撤销。" => {
            "Disband this team? All members will be removed. This cannot be undone."
        }
        "移出" => "Remove",
        "移出分组" => "Remove from group",
        "移出成员" => "Remove member",
        "移出群成员" => "Remove team member",
        "移出黑名单" => "Unblock",
        "移除附件" => "Remove attachment",
        "等待对方验证" => "Pending verification",
        "等待登录" => "Waiting for login",
        "签名" => "Signature",
        "管理员" => "Manager",
        "管理管理员" => "Manage team admins",
        "编辑" => "Edit",
        "撤销" => "Undo",
        "重做" => "Redo",
        "剪切" => "Cut",
        "粘贴" => "Paste",
        "全选" => "Select All",
        "关于" => "About",
        "显示窗口" => "Show Window",
        "版本" => "Version",
        "云信 IM UIKit" => "NIM IM UIKit",
        "应用描述" => "Description",
        "网易云信 Rune IMUIKit" => "NetEase NIM Rune IMUIKit",
        "开发团队" => "Developer",
        "联系我们" => "Contact",
        "官方网站" => "Website",
        "编辑消息" => "Edit message",
        "缩小" => "Zoom out",
        "置顶" => "Pin Chat",
        "群" => "Team",
        "群 ID" => "Team ID",
        "群主" => "Team Owner",
        "群免打扰" => "Team Mute",
        "群公告" => "Announcement",
        "群名称" => "Team Name",
        "群头像" => "Team Avatar",
        "群成员" => "Team Members",
        "群成员或权限已变更，请重新选择" => {
            "Members or permissions changed. Select again."
        }
        "群成员账号" => "Member account",
        "群操作" => "Team action",
        "群申请" => "Join request",
        "群禁言" => "Mute team",
        "群禁言中" => "This team is muted",
        "群简介" => "Team description",
        "群管理" => "Team Manager",
        "群组" => "Team",
        "群聊" => "Team Chat",
        "群设置已更新" => "Team settings updated",
        "群资料" => "Team Info",
        "群资料已更新" => "Team info updated",
        "群邀请" => "Team invitation",
        "聊天记录" => "Chat History",
        "聊天记录最多展开3层" => "Open up to three levels of chat history",
        "获取机器人列表失败，点击重试" => "Could not load robots. Click to retry.",
        "获取验证码" => "Get code",
        "表情" => "Emoji",
        "视频" => "Video",
        "视频播放" => "Video Play",
        "解散群聊" => "Disband team",
        "解散讨论组" => "Disband discussion group",
        "讨论组" => "Discussion Group",
        "讨论组免打扰" => "Discussion Group Mute",
        "讨论组成员" => "Discussion members",
        "记住我的选择" => "Remember my choice",
        "记住登录信息" => "Remember login",
        "设为管理员" => "Make manager",
        "设置" => "Settings",
        "设置保存失败" => "Failed to save settings",
        "设置备注" => "Set alias",
        "设置管理员" => "Assign manager",
        "该消息不属于子会话" => "This message is outside the sub-session",
        "该消息无法回复" => "Cannot reply to this message",
        "该消息没有可下载的附件" => "No downloadable attachment",
        "该消息没有可预览的附件" => "No attachment to preview",
        "请先完成第一条消息的发送" => "Wait for the first message to send",
        "请先结束编辑，再选择附件" => "Finish editing before adding an attachment",
        "请先选择消息" => "Select messages first",
        "请在 macOS 系统设置的「通知」中允许 NIM IM UIKit 发送通知" => {
            "Allow NIM IM UIKit to send notifications in System Settings on macOS."
        }
        "请填写 App Key" => "Enter App Key",
        "请填写 App Key、账号和 Token" => "Enter App Key, account and token",
        "请填写手机号和短信验证码" => "Enter your phone number and verification code",
        "请设置 NIM_SMS_API_BASE_URL 后使用手机号登录" => {
            "Set NIM_SMS_API_BASE_URL for SMS login"
        }
        "请输入个性签名" => "Enter signature",
        "请输入会话分组名称" => "Enter conversation group name",
        "请输入分组名称" => "Enter group name",
        "请输入备注" => "Enter alias",
        "请输入子会话名称" => "Enter sub-session name",
        "请输入应用 ID（AppKey）" => "Enter appKey",
        "请输入成员账号" => "Enter member account",
        "请输入手机号" => "Please enter mobile number",
        "请输入昵称" => "Please enter nickname",
        "请输入机器人名称" => "Please enter robot name",
        "请输入正确的手机号" => "Enter a valid phone number",
        "请输入登录令牌" => "Enter token",
        "请输入群组 ID" => "Enter team ID",
        "请输入群公告" => "Enter team announcement",
        "请输入群名称" => "Enter Team Name",
        "请输入群昵称" => "Enter your team nickname",
        "请输入群简介" => "Enter team description",
        "请输入账号" => "Enter account",
        "请输入问题" => "Ask a question",
        "请输入验证码" => "Enter verification code",
        "请选择 1 至 200 位好友" => "Select 1 to 200 friends",
        "请选择图片" => "Choose an image",
        "请选择或新建一个子会话" => "Select or create a sub-session",
        "请配置短信接口地址，或设置 NIM_SMS_API_BASE_URL" => {
            "Configure the SMS endpoint or set NIM_SMS_API_BASE_URL"
        }
        "调整会话列表宽度" => "Resize conversation list",
        "账号" => "Account",
        "账号 Token" => "Account token",
        "账号登录支持 NIM_APP_KEY、NIM_ACCOUNT、NIM_TOKEN 环境变量预填。短信登录支持 NIM_APP_KEY、NIM_SMS_API_BASE_URL 和 NIM_MOBILE。" => {
            "Account login uses NIM_APP_KEY, NIM_ACCOUNT and NIM_TOKEN. SMS login uses NIM_APP_KEY, NIM_SMS_API_BASE_URL and NIM_MOBILE."
        }
        "转发" => "Forward",
        "转发搜索" => "Search recipients",
        "转发留言" => "Add a comment",
        "转让" => "Transfer",
        "转让群主" => "Transfer Owner",
        "输入关键字搜索历史记录" => "Enter keywords to search history",
        "输入应用 ID（AppKey）、账号和登录令牌" => {
            "Enter the appKey, account, and token to log in."
        }
        "输入消息，按 Enter 发送…" => "Type a message and press Enter to send…",
        "返回" => "Back",
        "还没有会话，开始第一个吧" => "No sessions yet. Start the first one",
        "连接失败" => "Connection failed",
        "退出后会清除本地登录缓存，确认继续吗？" => {
            "Logging out clears your saved login. Continue?"
        }
        "退出后将无法继续查看群消息，确认继续吗？" => {
            "You will lose access to team messages. Continue?"
        }
        "退出应用" => "Quit application",
        "退出登录" => "Log out",
        "退出群组" => "Leave team",
        "退出群聊" => "Leave chat",
        "退出讨论组" => "Leave Discussion Group",
        "选择一个会话" => "Select a conversation",
        "选择关闭方式" => "Choose close action",
        "选择图片" => "Choose image",
        "选择好友" => "Select Friend",
        "选择文件" => "Choose file",
        "选择机器人头像" => "Choose robot avatar",
        "选择消息" => "Select message",
        "选择视频" => "Choose video",
        "选择转让成员" => "Select member to transfer",
        "选择音频" => "Choose audio",
        "通知" => "Notification",
        "通讯录" => "Contacts",
        "邀请" => "Invite",
        "邀请成员" => "Invite members",
        "邮箱" => "Email",
        "配置串包含敏感信息，请妥善保管。" => {
            "The config contains sensitive information. Keep it safe."
        }
        "重发" => "Resend",
        "重命名" => "Rename",
        "重新加载" => "Reload",
        "问答将保存在本机" => "History will be saved locally",
        "附件地址不可用，请重新下载" => "Attachment unavailable. Download it again.",
        "附件已保存" => "Attachment saved",
        "附件还没有可用的资源地址" => "No attachment URL available",
        "音频" => "Audio",
        "预览附件" => "Preview attachment",
        "验证消息" => "Requests",
        "验证码发送失败" => "Unable to send code",
        "验证码已发送" => "Verification code sent",
        "验证码由用户中心服务发送" => "Codes are sent by the account service",
        "黑名单" => "Blocked Contacts",
        "默认（每次询问）" => "Ask every time",
        "收到好友申请" => "Friend request received",
        "发出好友申请" => "Friend request sent",
        "正在编辑消息" => "Editing message",
        "不能添加自己为好友" => "You cannot add yourself",
        "查无此账号" => "Account not found",
        "搜索失败" => "Search failed",
        "创建 SDK 数据目录失败" => "Could not create the SDK data directory",
        "初始化 NIM SDK 失败" => "NIM initialization failed",
        "获取登录服务失败" => "Login service unavailable",
        "当前账号已被封禁" => "The current account has been banned",
        "云端会话同步失败，可在设置中切换回本地会话" => {
            "Cloud sync failed. You can switch to local sessions in Settings"
        }
        "获取本地会话列表失败" => "Could not load local conversations",
        "获取短信验证码失败" => "Could not request verification code",
        "解析短信验证码响应失败" => "Invalid verification code response",
        "短信验证码登录失败" => "SMS login failed",
        "解析短信登录响应失败" => "Invalid SMS login response",
        "短信登录响应缺少 IM 登录凭据" => "SMS login returned no IM credentials",
        "请先配置 NIM_SMS_API_BASE_URL" => "Set NIM_SMS_API_BASE_URL first",
        "NIM_SMS_API_BASE_URL 必须使用 http:// 或 https://" => {
            "NIM_SMS_API_BASE_URL requires http:// or https://"
        }
        "请先选择会话" => "Select a conversation first",
        "请选择消息" => "Select a message",
        "部分消息已删除或撤回，请重新选择" => {
            "Some messages were deleted or recalled. Select again."
        }
        "会话已切换，请重新选择消息" => "Conversation changed. Select messages again.",
        "发送失败的消息不能合并转发" => "Failed messages cannot be forwarded",
        "合并转发层级不能超过3层" => "Only three nested levels are allowed",
        "合并转发限制100条消息" => "Select up to 100 messages",
        "合并转发文件过大" => "Chat history is too large",
        "会话不存在" => "Conversation not found",
        "会话类型无效" => "Invalid conversation type",
        "请填写机器人名称" => "Enter a robot name",
        "机器人配置不可用" => "Robot configuration unavailable",
        "请输入 1 至 15 个字符的机器人名称" => {
            "Robot names must contain 1 to 15 characters"
        }
        "获取配置失败" => "Could not load configuration",
        "更新机器人失败" => "Could not update robot",
        "创建机器人失败" => "Could not create robot",
        "上传头像失败" => "Avatar upload failed",
        "无法读取头像路径" => "Could not read the avatar path",
        "本地附件已不存在" => "Local attachment is missing",
        "媒体超过 256 MB，请下载后播放" => "Download media over 256 MB before playing",
        "无法创建媒体临时文件" => "Could not create a temporary media file",
        "上传已取消" => "Upload canceled",
        "创建子会话失败" => "Could not create sub-session",
        "[文件消息]" => "[File]",
        "[通知消息]" => "[Notification]",
        "[发送失败]" => "[Failed]",
        "[位置消息]" => "[Location]",
        "[提醒消息]" => "[Tip]",
        "[其他消息]" => "[Other]",
        "[机器人消息]" => "[Robot]",
        "[文本消息]" => "[Text]",
        "撤回了一条消息" => "Recalled a message",
        "没有更多了" => "No more messages",
        "所有人" => "All",
        "粘贴文件失败" => "Failed to paste file",
        "文件/视频大小最大支持100Mb" => "Upload limit 100 MB",
        "正在准备附件…" => "Preparing attachment…",
        "请选择单个文件" => "Choose a single file",
        "文件不存在，请重新选择" => "File unavailable. Choose another file.",
        "隐藏" => "Hide",
        "显示" => "Show",
        "注册/登录" => "Register / Log in",
        "验证码登录" => "SMS login",
        "请输入正确验证码" => "Enter a valid code",
        "未注册的手机号验证码通过后将自动注册" => {
            "New numbers are registered after verification."
        }
        _ => key,
    }
}

pub fn preview(row: &crate::model::ConversationRow) -> &str {
    if row.subtitle_is_label {
        t(&row.subtitle)
    } else {
        &row.subtitle
    }
}

pub fn contact_subtitle(row: &crate::model::ContactRow) -> String {
    let en = english();
    let title = &row.title;
    let description = match row.kind.as_str() {
        "好友申请" if !row.title.is_empty() && row.subtitle.starts_with("收到") => {
            Some(if en {
                format!("{title} sent you a friend request")
            } else {
                format!("{title} 添加您为好友")
            })
        }
        "群邀请" | "群申请" => {
            let who = row.subtitle.split(" · ").nth(1).unwrap_or("");
            use nim::TeamJoinActionType::*;
            let notification = match row.team_action {
                Some(RejectApplication) => Some(("已拒绝群申请", "rejected your request to join")),
                Some(RejectInvitation) => {
                    Some(("拒绝了群邀请", "declined your invitation to join"))
                }
                Some(AcceptApplication) => Some(("已同意群申请", "approved your request to join")),
                Some(AcceptInvitation) => {
                    Some(("接受了群邀请", "accepted your invitation to join"))
                }
                _ => None,
            };
            if let Some((zh, english)) = notification {
                return format!("{who} {} {title}", if en { english } else { zh });
            }
            Some(match (en, row.kind.as_str()) {
                (true, "群邀请") => format!("{who} invited you to join {title}"),
                (true, _) => format!("{who} requested to join {title}"),
                (false, "群邀请") => format!("{who} 邀请您加入群聊 {title}"),
                _ => format!("{who} 申请加入群聊 {title}"),
            })
        }
        _ => None,
    };
    if let Some(mut s) = description {
        if row.has_note
            && let Some(note) = row
                .subtitle
                .splitn(if row.request_team.is_some() { 3 } else { 2 }, " · ")
                .last()
        {
            s.push_str(" · ");
            s.push_str(note);
        }
        if let Some(status) = row.request_status {
            s.push_str(" · ");
            s.push_str(t(status));
        }
        return s;
    }
    if english() {
        match row.kind.as_str() {
            "群组" if let Some(team) = &row.team => {
                let label = if team.is_discussion {
                    t("讨论组")
                } else {
                    t("群组")
                };
                return format!("{} members · {label}", team.member_count);
            }
            "好友" if !row.has_note => return format!("Account: {}", row.id),
            "机器人" | "黑名单" if !row.has_note => return t(&row.subtitle).to_owned(),
            "好友申请" | "群邀请" | "群申请" | "群操作" => {
                // Keep the original account and postscript, even if they contain
                // the same separator or text as a built-in label.
                if let Some((action, details)) = row.subtitle.split_once(" · ") {
                    let details = if row.has_note {
                        details.to_owned()
                    } else if let Some(operator) = details.strip_suffix(" · 暂无附言") {
                        format!("{operator} · No message")
                    } else {
                        "No message".into()
                    };
                    return format!("{} · {details}", t(action));
                }
            }
            _ => {}
        }
    }
    row.subtitle.clone()
}

pub fn composer(label: &str) -> String {
    if english()
        && let Some(body) = label.strip_prefix("回复 ")
    {
        return format!("Reply to {body}");
    }
    t(label).to_owned()
}

/// Translate known SDK wrapper errors without modifying the underlying detail.
pub fn diagnostic(message: &str) -> String {
    if english()
        && let Some((key, detail)) = message.split_once('：')
    {
        let title = t(key);
        if title != key {
            return format!("{title}: {detail}");
        }
    }
    t(message).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ContactRow, ConversationRow};
    use nim::{LastMessage, LocalConversation, MessageType};

    #[test]
    fn only_generated_labels_are_translated() {
        set(Language::English);
        let row = |kind| {
            ConversationRow::from_local(&LocalConversation {
                last_message: Some(LastMessage {
                    message_type: Some(kind),
                    text: "[图片消息]".into(),
                    ..Default::default()
                }),
                ..Default::default()
            })
        };
        assert_eq!(preview(&row(MessageType::Image)), "[Image]");
        assert_eq!(preview(&row(MessageType::Text)), "[图片消息]");
        let mut f = nim::Friend {
            account_id: "发送".into(),
            ..Default::default()
        };
        f.user_profile.sign = Some("群组".into());
        assert_eq!(contact_subtitle(&ContactRow::from_friend(&f)), "群组");
        f.user_profile.sign = None;
        assert_eq!(
            contact_subtitle(&ContactRow::from_friend(&f)),
            "Account: 发送"
        );
        let request = nim::FriendAddApplication {
            recipient_account_id: "me".into(),
            postscript: Some("发送 · 暂无附言".into()),
            ..Default::default()
        };
        assert_eq!(
            contact_subtitle(&ContactRow::from_friend_request(&request, "me")),
            "Friend request received · 发送 · 暂无附言"
        );
        assert_eq!(diagnostic("登录失败：SDK 302"), "Login failed: SDK 302");
        set(Language::Chinese);
    }
}
