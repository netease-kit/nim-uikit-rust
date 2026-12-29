use std::path::{Path, PathBuf};

use nim::{
    AsymmetricEncryptionAlgorithm, Client, FriendAddApplication, FriendAddApplicationQueryOption,
    FriendAddApplicationStatus, HandshakeType, InitOption, LinkOption, LoginOption,
    PrivateServerOption, RouteConfig, SymmetricEncryptionAlgorithm, TeamType,
};
use serde::{Deserialize, Serialize};

use crate::model::{ContactRow, ConversationRow};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SavedLogin {
    pub app_key: String,
    pub account: String,
    pub token: String,
    pub mobile: String,
}

impl SavedLogin {
    /// Use the submitted values throughout an asynchronous sign-in. A later
    /// edit of a GPUI field must never change the profile being persisted.
    pub async fn sign_in(&self, data_dir: PathBuf) -> Result<LoginResult, String> {
        login(
            self.app_key.clone(),
            self.account.clone(),
            self.token.clone(),
            data_dir,
        )
        .await
    }
}

const SAVED_LOGIN_FILE: &str = "login-profile.json";

pub fn load_saved_login(data_dir: &Path) -> Option<SavedLogin> {
    let path = data_dir.join(SAVED_LOGIN_FILE);
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedLogin>(&bytes).ok())
        .filter(|profile| {
            !profile.app_key.trim().is_empty()
                && !profile.account.trim().is_empty()
                && !profile.token.trim().is_empty()
        })
}

pub fn save_login(data_dir: &Path, profile: &SavedLogin) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|error| format!("创建登录缓存目录失败：{error}"))?;
    // NamedTempFile is private on creation (0600 on Unix), before writing any data.
    let file = tempfile::NamedTempFile::new_in(data_dir)
        .map_err(|error| format!("保存登录信息失败：{error}"))?;
    serde_json::to_writer(&file, profile).map_err(|error| format!("保存登录信息失败：{error}"))?;
    file.persist(data_dir.join(SAVED_LOGIN_FILE))
        .map_err(|error| format!("保存登录信息失败：{error}"))?;
    Ok(())
}

pub fn clear_saved_login(data_dir: &Path) {
    let path = data_dir.join(SAVED_LOGIN_FILE);
    let _ = std::fs::remove_file(path);
}

/// NIM selects the conversation service at initialization, once per login.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConversationMode {
    #[default]
    Local,
    Cloud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub conversations: ConversationMode,
    pub team_managers: bool,
    pub cloud_search: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            conversations: ConversationMode::Local,
            team_managers: true,
            cloud_search: false,
        }
    }
}

pub fn account_file(dir: &Path, app_key: &str, account: &str, prefix: &str) -> PathBuf {
    use md5::{Digest, Md5};
    let mut hash = Md5::new();
    hash.update(app_key.trim().as_bytes());
    hash.update([0]);
    hash.update(account.trim().as_bytes());
    dir.join(format!("{prefix}-{:x}.json", hash.finalize()))
}

impl Preferences {
    pub fn load(dir: &Path, app_key: &str, account: &str) -> Self {
        std::fs::read(account_file(dir, app_key, account, "preferences"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, dir: &Path, app_key: &str, account: &str) -> std::io::Result<()> {
        let file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&file, self)?;
        file.persist(account_file(dir, app_key, account, "preferences"))?;
        Ok(())
    }
}

#[derive(Default)]
pub struct LoginResult {
    pub account: String,
    pub preferences: Preferences,
    pub conversations: Vec<ConversationRow>,
    pub warning: Option<String>,
}

impl ConversationMode {
    pub async fn snapshot(self) -> nim::Result<Vec<ConversationRow>> {
        macro_rules! fetch {
            ($service:ident,$convert:ident) => {{
                let service = Client::$service()?;
                let mut rows = Vec::new();
                let mut offset = 0;
                loop {
                    let page = service.get_conversation_list(offset, 100).await?;
                    rows.extend(page.conversation_list.iter().map(ConversationRow::$convert));
                    if page.finished || page.offset == offset {
                        break;
                    }
                    offset = page.offset;
                }
                Ok(rows)
            }};
        }
        match self {
            Self::Local => fetch!(local_conversation_service, from_local),
            Self::Cloud => fetch!(conversation_service, from_cloud),
        }
    }
}

#[derive(Clone)]
pub struct SmsLoginResult {
    pub account: String,
    pub token: String,
}

#[derive(Debug, Deserialize)]
struct ApiEnvelope<T> {
    code: i64,
    #[serde(default)]
    data: Option<T>,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default, alias = "errMsg")]
    err_msg: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct SmsLoginData {
    #[serde(rename = "imAccid")]
    im_accid: String,
    #[serde(rename = "imToken")]
    im_token: String,
}

pub async fn send_login_sms_code(
    app_key: String,
    base_url: String,
    mobile: String,
) -> Result<(), String> {
    let base_url = normalize_base_url(&base_url)?;
    let url = format!("{base_url}/userCenter/v1/auth/sendLoginSmsCode");
    let response = ureq::post(url)
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .max_redirects(0)
        .build()
        .header("Content-Type", "application/json")
        .header("appKey", app_key)
        .header("parentScope", "2")
        .header("scope", "7")
        .send_json(serde_json::json!({ "mobile": mobile }))
        .map_err(|error| format!("获取短信验证码失败：{error}"))?;
    let envelope: ApiEnvelope<serde_json::Value> = response
        .into_body()
        .read_json()
        .map_err(|error| format!("解析短信验证码响应失败：{error}"))?;
    if envelope.code == 200 {
        Ok(())
    } else {
        Err(api_error(&envelope, "获取短信验证码失败"))
    }
}

pub async fn login_register_by_sms_code(
    app_key: String,
    base_url: String,
    mobile: String,
    sms_code: String,
) -> Result<SmsLoginResult, String> {
    let base_url = normalize_base_url(&base_url)?;
    let url = format!("{base_url}/userCenter/v1/auth/loginRegisterByCode");
    let response = ureq::post(url)
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .max_redirects(0)
        .build()
        .header("Content-Type", "application/json")
        .header("appKey", app_key)
        .header("parentScope", "2")
        .header("scope", "7")
        .send_json(serde_json::json!({
            "mobile": mobile,
            "smsCode": sms_code,
        }))
        .map_err(|error| format!("短信验证码登录失败：{error}"))?;
    let envelope: ApiEnvelope<SmsLoginData> = response
        .into_body()
        .read_json()
        .map_err(|error| format!("解析短信登录响应失败：{error}"))?;
    if envelope.code != 200 {
        return Err(api_error(&envelope, "短信验证码登录失败"));
    }
    let data = envelope
        .data
        .ok_or_else(|| "短信登录响应缺少 IM 登录凭据".to_owned())?;
    if data.im_accid.trim().is_empty() || data.im_token.trim().is_empty() {
        return Err("短信登录响应缺少 IM 登录凭据".into());
    }
    Ok(SmsLoginResult {
        account: data.im_accid.trim().into(),
        token: data.im_token.trim().into(),
    })
}

fn normalize_base_url(base_url: &str) -> Result<String, String> {
    let base_url = base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        Err("请先配置 NIM_SMS_API_BASE_URL".to_owned())
    } else if !(base_url.starts_with("https://") || base_url.starts_with("http://")) {
        Err("NIM_SMS_API_BASE_URL 必须使用 http:// 或 https://".to_owned())
    } else {
        Ok(base_url.to_owned())
    }
}

fn api_error<T>(envelope: &ApiEnvelope<T>, fallback: &str) -> String {
    envelope
        .err_msg
        .as_deref()
        .or(envelope.msg.as_deref())
        .filter(|message| !message.trim().is_empty())
        .map_or_else(
            || fallback.to_owned(),
            |message| format!("{fallback}：{message}"),
        )
}

pub async fn login(
    app_key: String,
    account: String,
    token: String,
    data_dir: PathBuf,
) -> Result<LoginResult, String> {
    std::fs::create_dir_all(&data_dir)
        .map_err(|error| format!("创建 SDK 数据目录失败：{error}"))?;

    let preferences = Preferences::load(&data_dir, &app_key, &account);
    let cloud = preferences.conversations == ConversationMode::Cloud;
    let private_server_option = configured_private_server();
    let handshake_type = match std::env::var("NIM_HANDSHAKE_TYPE").ok().as_deref() {
        Some("rsa-rc4") => HandshakeType::RsaRc4Only,
        _ => HandshakeType::Default,
    };
    Client::init(InitOption {
        app_key,
        app_data_path: data_dir.to_string_lossy().into_owned(),
        private_server_option,
        basic_option: nim::BasicOption {
            enable_cloud_conversation: cloud,
            enable_conversation_incremental_sync_notify: cloud,
            ..Default::default()
        },
        link_option: LinkOption {
            handshake_type,
            asymmetric_encryption_algorithm: AsymmetricEncryptionAlgorithm::Rsa,
            symmetric_encryption_algorithm: SymmetricEncryptionAlgorithm::Rc4,
            ..Default::default()
        },
        ..Default::default()
    })
    .map_err(|error| format!("初始化 NIM SDK 失败：{error}"))?;

    let login_service = Client::login_service().map_err(|error| {
        let _ = Client::uninit();
        format!("获取登录服务失败：{error}")
    })?;
    let login_option = LoginOption {
        retry_count: 3,
        timeout: 60_000,
        // Match the Web test page. The Rust SDK default is true, while the
        // Web UIKit explicitly uses false for this login option.
        force_mode: false,
        route_config: RouteConfig {
            route_environment: std::env::var("NIM_ROUTE_ENVIRONMENT")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            ..Default::default()
        },
        ..Default::default()
    };
    if let Err(error) = login_service.login(&account, &token, login_option).await {
        let _ = Client::uninit();
        if error.code == nim::ErrorCode::AccountBanned as u32 {
            return Err("当前账号已被封禁".into());
        }
        return Err(format!("登录失败：{error}"));
    }

    // Login already succeeded. A list failure must still let the user reach
    // settings to switch back if the application lacks cloud entitlement.
    let (conversations, warning) = match preferences.conversations.snapshot().await {
        Ok(rows) => (rows, None),
        Err(e) if cloud => (
            vec![],
            Some(format!("云端会话同步失败，可在设置中切换回本地会话：{e}")),
        ),
        Err(e) => {
            let _ = Client::uninit();
            return Err(format!("获取本地会话列表失败：{e}"));
        }
    };
    Ok(LoginResult {
        account,
        preferences,
        conversations,
        warning,
    })
}

#[derive(Default)]
pub struct ContactsSnapshot {
    pub rows: Vec<ContactRow>,
    pub friend_requests: Vec<FriendAddApplication>,
    pub team_requests: Vec<nim::TeamJoinActionInfo>,
    pub warning: Option<String>,
    pub unavailable: Vec<&'static str>,
}

pub async fn load_contacts(account: &str) -> ContactsSnapshot {
    let mut unavailable = Vec::new();
    let mut team_requests = Vec::new();
    let mut contacts = Vec::new();
    let mut friend_requests = Vec::new();
    let mut warnings = Vec::new();

    match Client::friend_service() {
        Ok(service) => match service.get_friend_list().await {
            Ok(friends) => contacts.extend(friends.iter().map(ContactRow::from_friend)),
            Err(error) => {
                unavailable.extend(["好友"]);
                warnings.push(format!("好友列表同步失败：{error}"));
            }
        },
        Err(error) => {
            unavailable.extend(["好友"]);
            warnings.push(format!("好友服务不可用：{error}"));
        }
    }

    match Client::friend_service() {
        Ok(service) => {
            let mut option = FriendAddApplicationQueryOption {
                status: vec![
                    FriendAddApplicationStatus::Init,
                    FriendAddApplicationStatus::Agreed,
                    FriendAddApplicationStatus::Rejected,
                    FriendAddApplicationStatus::Expired,
                ],
                ..Default::default()
            };
            loop {
                match service.get_add_application_list(&option).await {
                    Ok(result) => {
                        friend_requests.extend(result.infos);
                        if result.finished || option.offset == result.offset {
                            break;
                        }
                        option.offset = result.offset;
                    }
                    Err(error) => {
                        {
                            unavailable.extend(["好友申请"]);
                            warnings.push(format!("好友申请同步失败：{error}"));
                        };
                        break;
                    }
                }
            }
        }
        Err(error) => {
            unavailable.extend(["好友申请"]);
            warnings.push(format!("好友申请服务不可用：{error}"));
        }
    }

    match Client::ai_service() {
        Ok(service) => match service.get_ai_user_list().await {
            Ok(users) => contacts.extend(
                users
                    .iter()
                    .filter_map(|user| user.as_ref())
                    .map(ContactRow::from_ai_user),
            ),
            Err(error) => {
                unavailable.extend(["机器人"]);
                warnings.push(format!("机器人列表同步失败：{error}"));
            }
        },
        Err(error) => {
            unavailable.extend(["机器人"]);
            warnings.push(format!("AI 服务不可用：{error}"));
        }
    }

    match Client::team_service() {
        Ok(service) => {
            match service
                .get_joined_team_list(&[TeamType::Normal, TeamType::Super])
                .await
            {
                Ok(teams) => contacts.extend(teams.iter().map(ContactRow::from_team)),
                Err(error) => {
                    unavailable.extend(["群组"]);
                    warnings.push(format!("群组列表同步失败：{error}"));
                }
            }
            let mut option = nim::TeamJoinActionInfoQueryOption {
                status: vec![
                    nim::TeamJoinActionStatus::Init,
                    nim::TeamJoinActionStatus::Agreed,
                    nim::TeamJoinActionStatus::Rejected,
                    nim::TeamJoinActionStatus::Expired,
                ],
                ..Default::default()
            };
            loop {
                match service.get_team_join_action_info_list(&option).await {
                    Ok(page) => {
                        team_requests.extend(page.infos);
                        if page.finished || option.offset == page.offset {
                            break;
                        }
                        option.offset = page.offset;
                    }
                    Err(error) => {
                        {
                            unavailable.extend(["群申请", "群邀请"]);
                            warnings.push(format!("群验证消息同步失败：{error}"));
                        };
                        break;
                    }
                }
            }
        }
        Err(error) => {
            unavailable.extend(["群组", "群申请", "群邀请"]);
            warnings.push(format!("群组服务不可用：{error}"));
        }
    }

    // Page boundaries and repeat applications can contain several server IDs
    // for one row. Keep the newest actionable SDK object and its exact server ID.
    let mut seen = std::collections::HashSet::new();
    friend_requests.sort_by_key(|r| {
        std::cmp::Reverse((
            r.timestamp.max(r.update_timestamp),
            r.status != FriendAddApplicationStatus::Init,
            r.read,
        ))
    });
    friend_requests.retain(|r| seen.insert(crate::model::friend_request_key(r)));
    team_requests.sort_by_key(|r| {
        std::cmp::Reverse((
            r.timestamp.max(r.update_timestamp),
            r.action_status != nim::TeamJoinActionStatus::Init,
            r.read,
        ))
    });
    team_requests.retain(|r| seen.insert(crate::model::team_request_key(r)));
    contacts.extend(
        friend_requests
            .iter()
            .map(|request| ContactRow::from_friend_request(request, account)),
    );
    let warning = (!warnings.is_empty()).then(|| warnings.join("；"));
    contacts.extend(team_requests.iter().map(ContactRow::from_team_join_action));
    ContactsSnapshot {
        rows: contacts,
        friend_requests,
        team_requests,
        warning,
        unavailable,
    }
}

fn configured_private_server() -> Option<PrivateServerOption> {
    let lbs_addresses = std::env::var("NIM_LBS_URLS")
        .ok()
        .into_iter()
        .flat_map(|value| {
            value
                .split([',', ';', ' ', '\n', '\t'])
                .filter(|item| !item.trim().is_empty())
                .map(normalize_native_lbs_address)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let default_link_address = std::env::var("NIM_LINK_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && !is_web_link_address(value))
        .unwrap_or_default();
    let asymmetric_encryption_key_a = std::env::var("NIM_ASYMMETRIC_KEY_A")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_default();
    let asymmetric_encryption_key_b = std::env::var("NIM_ASYMMETRIC_KEY_B")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_default();
    let asymmetric_encryption_key_version = std::env::var("NIM_ASYMMETRIC_KEY_VERSION")
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or_default();
    if lbs_addresses.is_empty()
        && default_link_address.is_empty()
        && asymmetric_encryption_key_a.is_empty()
        && asymmetric_encryption_key_b.is_empty()
    {
        return None;
    }
    Some(PrivateServerOption {
        lbs_addresses,
        default_link_address,
        asymmetric_encryption_key_a,
        asymmetric_encryption_key_b,
        asymmetric_encryption_key_version,
        ..Default::default()
    })
}

fn normalize_native_lbs_address(value: &str) -> String {
    value
        .trim()
        .replace("/lbs/webconf.jsp", "/lbs/conf.jsp")
        .replace("/lbs/webconf", "/lbs/conf")
}

fn is_web_link_address(value: &str) -> bool {
    value.split(':').next().is_some_and(|host| {
        host.eq_ignore_ascii_case("weblink")
            || host.starts_with("weblink-")
            || host.starts_with("weblink.")
    })
}

pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("NIM_DATA_DIR") {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            return path;
        }
        if let Some(home) = home_dir() {
            return home.join(path);
        }
        return path;
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = home_dir() {
        return home.join("Library/Application Support/NIM IM UIKit");
    }

    #[cfg(target_os = "windows")]
    if let Some(path) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(path).join("NIM IM UIKit");
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    if let Some(path) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(path).join("nim-im-kit-rune-ui");
    }

    if let Some(home) = home_dir() {
        return home.join(".local/share/nim-im-kit-rune-ui");
    }

    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("nim-data")
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

pub fn logout() {
    if let Ok(service) = Client::login_service() {
        let _ = futures_executor::block_on(service.logout());
    }
    let _ = Client::uninit();
}

/// Search the server, not just the local profile cache: a new contact may
/// never have appeared in this account's conversations.
pub async fn find_user(account: &str) -> nim::Result<Option<nim::User>> {
    let users = Client::user_service()?
        .get_user_list_from_cloud(&[account.to_owned()])
        .await?;
    Ok(users
        .into_iter()
        .find(|user| user.account_id.eq_ignore_ascii_case(account)))
}

pub async fn request_friend(account: &str) -> nim::Result<()> {
    Client::friend_service()?
        .add_friend(
            account,
            &nim::FriendAddParams {
                add_mode: nim::FriendAddMode::Apply,
                postscript: Some("来自 Rune UIKit 的好友申请".into()),
            },
        )
        .await
}

pub async fn create_group(
    name: String,
    avatar: Option<String>,
    members: &[String],
) -> nim::Result<nim::CreateTeamResult> {
    create_team(name, avatar, members, false).await
}

fn team_params(name: String, avatar: Option<String>, discussion: bool) -> nim::CreateTeamParams {
    let mut params = nim::CreateTeamParams {
        name,
        avatar,
        agree_mode: nim::TeamAgreeMode::NoAuth,
        join_mode: nim::TeamJoinMode::Free,
        ..Default::default()
    };
    if discussion {
        params.invite_mode = nim::TeamInviteMode::All;
        params.update_info_mode = nim::TeamUpdateInfoMode::All;
        params.update_extension_mode = nim::TeamUpdateExtensionMode::All;
        params.server_extension = Some(serde_json::json!({"im_ui_kit_group":true}).to_string());
    }
    params
}

pub async fn create_team(
    name: String,
    avatar: Option<String>,
    members: &[String],
    discussion: bool,
) -> nim::Result<nim::CreateTeamResult> {
    Client::team_service()?
        .create_team(
            &team_params(name, avatar, discussion),
            members,
            "",
            &nim::AntispamConfig::default(),
        )
        .await
}

pub async fn group_members(team_id: &str, kind: TeamType) -> nim::Result<Vec<nim::TeamMember>> {
    let service = Client::team_service()?;
    let mut option = nim::TeamMemberQueryOption::default();
    let mut members = Vec::new();
    loop {
        let page = service.get_team_member_list(team_id, kind, &option).await?;
        members.extend(page.member_list);
        if page.finished || page.next_token.is_empty() || page.next_token == option.next_token {
            break;
        }
        option.next_token = page.next_token;
    }
    Ok(members)
}

/// Private test deployments may redirect downloads from their LBS host to
/// one configured bucket. Normal clients only use the SDK storage allowlist.
struct TestStorage {
    gateway: String,
    bucket: String,
}

impl TestStorage {
    fn configured() -> Option<Self> {
        if std::env::var("NIM_NATIVE_TEST").as_deref() != Ok("1") {
            return None;
        }
        Self::new(
            &std::env::var("NIM_LBS_URLS").ok()?,
            &std::env::var("NIM_TEST_NOS_GATEWAY").ok()?,
            &std::env::var("NIM_TEST_NOS_BUCKET").ok()?,
        )
    }

    fn new(lbs: &str, gateway: &str, bucket: &str) -> Option<Self> {
        let gateway = gateway.trim().to_ascii_lowercase();
        let bucket = bucket.trim().to_ascii_lowercase();
        if [&gateway, &bucket].iter().any(|name| {
            name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        }) || gateway == bucket
        {
            return None;
        }
        let prefix = format!("https://{gateway}/lbs/");
        lbs.split([',', ';', ' ', '\n', '\t'])
            .any(|s| s.starts_with(&prefix))
            .then_some(Self { gateway, bucket })
    }
}

pub fn is_nos_url(url: &str) -> bool {
    validate_nos(url, false, TestStorage::configured().as_ref()).is_ok()
}

fn validate_nos(
    url: &str,
    gateway_redirect: bool,
    storage: Option<&TestStorage>,
) -> Result<bool, String> {
    let uri = url
        .parse::<ureq::http::Uri>()
        .map_err(|_| "无效的资源地址")?;
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    let trusted = [
        "nosdn.127.net",
        "nos.127.net",
        "nos.netease.com",
        "nosdn.netease.im",
        "chatnos.com",
        "nos-eastchina1.126.net",
        "nos-eastchina1.127.net",
        "nosdn.126.net",
    ]
    .iter()
    .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
    let gateway = storage.is_some_and(|s| host == s.gateway);
    let redirected = gateway_redirect && storage.is_some_and(|s| host == s.bucket);
    if uri.scheme_str() != Some("https")
        || !(trusted || gateway || redirected)
        || uri.port_u16().is_some_and(|port| port != 443)
        || uri.authority().is_some_and(|a| a.as_str().contains('@'))
    {
        return Err("资源地址不属于已配置的云信存储域名".into());
    }
    Ok(gateway)
}

/// Validate every hop. Some private deployments return a gateway URL that
/// redirects to the storage CDN. Never expose object keys, queries or paths.
pub fn download_nos(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    stream_nos(
        url,
        limit,
        std::time::Duration::from_secs(15),
        &mut bytes,
        |_| true,
    )?;
    Ok(bytes)
}

/// Stream attachments without retaining an entire video in memory. The
/// caller owns the temporary file and drops it if the operation is cancelled.
pub fn stream_nos(
    url: &str,
    limit: u64,
    timeout: std::time::Duration,
    dest: &mut impl std::io::Write,
    progress: impl Fn(u64) -> bool,
) -> Result<(), String> {
    use std::io::Read;
    let mut address = url.to_owned();
    let deadline = std::time::Instant::now() + timeout;
    let storage = TestStorage::configured();
    let mut from_gateway = false;
    for _ in 0..=3 {
        let gateway = validate_nos(&address, from_gateway, storage.as_ref())?;
        let timeout = deadline
            .checked_duration_since(std::time::Instant::now())
            .ok_or("资源下载超时")?;
        let mut response = ureq::get(&address)
            .config()
            .max_redirects(0)
            .timeout_global(Some(timeout))
            .build()
            .call()
            .map_err(|_| "无法下载文件")?;
        if response.status().is_redirection() {
            address = response
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or("资源跳转地址无效")?
                .to_owned();
            from_gateway = gateway;
            // The test gateway advertises HTTP for its OSS bucket. Always
            // upgrade this specific redirect before the next validation.
            if gateway
                && storage
                    .as_ref()
                    .is_some_and(|s| address.starts_with(&format!("http://{}/", s.bucket)))
            {
                address.replace_range(..4, "https");
            }
            continue;
        }
        if !response.status().is_success() {
            return Err("资源下载失败".into());
        }
        let mut reader = response.body_mut().with_config().limit(limit).reader();
        let mut buffer = [0_u8; 32768];
        let mut received = 0;
        loop {
            if !progress(received) {
                return Err("已取消下载".into());
            }
            let n = reader.read(&mut buffer).map_err(|_| "文件过大或读取失败")?;
            if n == 0 {
                return Ok(());
            }
            dest.write_all(&buffer[..n]).map_err(|_| "无法写入附件")?;
            received += n as u64;
        }
    }
    Err("资源跳转次数过多".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn saved_login_replaces_the_whole_private_profile() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["alice", "bob"] {
            let profile = super::SavedLogin {
                account: name.into(),
                app_key: "fixture".into(),
                token: format!("test-{name}"),
                ..Default::default()
            };
            super::save_login(dir.path(), &profile).unwrap();
            let reloaded = super::load_saved_login(dir.path()).unwrap();
            assert_eq!(reloaded.account, name);
            assert!(reloaded.token == profile.token);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let meta = dir.path().join(super::SAVED_LOGIN_FILE).metadata().unwrap();
                assert_eq!(meta.permissions().mode() & 0o077, 0);
            }
        }
        super::clear_saved_login(dir.path());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn discussion_creation_and_directory_use_the_same_electron_flag() {
        for discussion in [false, true] {
            let params = super::team_params("组".into(), None, discussion);
            assert_eq!(params.team_type, nim::TeamType::Normal);
            if discussion {
                assert_eq!(params.invite_mode, nim::TeamInviteMode::All);
                assert_eq!(params.update_info_mode, nim::TeamUpdateInfoMode::All);
                assert_eq!(
                    params.update_extension_mode,
                    nim::TeamUpdateExtensionMode::All
                );
            } else {
                assert!(params.server_extension.is_none());
            }
            let row = crate::model::ContactRow::from_team(&nim::Team {
                server_extension: params.server_extension,
                ..Default::default()
            });
            assert_eq!(row.is_discussion(), discussion);
        }
    }
    use super::{is_web_link_address, normalize_native_lbs_address};

    #[test]
    fn converts_web_lbs_endpoint_to_native_endpoint() {
        assert_eq!(
            normalize_native_lbs_address("https://native.example.com/lbs/webconf.jsp"),
            "https://native.example.com/lbs/conf.jsp"
        );
        assert_eq!(
            normalize_native_lbs_address("https://example.org/lbs/webconf?x=1"),
            "https://example.org/lbs/conf?x=1"
        );
    }

    #[test]
    fn storage_redirects_require_matching_https_hosts() {
        assert!(super::validate_nos("https://img.nosdn.127.net/file.png", false, None).is_ok());
        for url in [
            "https://127.0.0.1/p",
            "https://example.com/p",
            "file:///tmp/file.png",
            "http://img.nosdn.127.net/p",
            "https://img.nosdn.127.net:8080/p",
            "https://badnosdn.127.net/p",
            "https://alice@img.nosdn.127.net/p",
        ] {
            assert!(super::validate_nos(url, true, None).is_err());
        }
    }

    #[test]
    fn private_storage_is_limited_to_a_matching_profile_and_gateway_redirect() {
        use super::{TestStorage, validate_nos};
        let gateway = "gateway.example.com";
        let bucket = "bucket.example.com";
        assert!(TestStorage::new("https://example.org/lbs/conf", gateway, bucket).is_none());
        let lbs = "https://gateway.example.com/lbs/conf";
        assert!(TestStorage::new(lbs, gateway, "").is_none());
        let profile = TestStorage::new(lbs, gateway, bucket);
        let source = "https://gateway.example.com/file";
        let target = "https://bucket.example.com/photo";
        assert!(validate_nos(source, false, None).is_err());
        assert!(validate_nos(target, true, None).is_err());
        assert_eq!(validate_nos(source, false, profile.as_ref()), Ok(true));
        assert!(validate_nos(target, false, profile.as_ref()).is_err());
        assert_eq!(validate_nos(target, true, profile.as_ref()), Ok(false));
        assert!(validate_nos("http://bucket.example.com/photo", true, profile.as_ref()).is_err());
    }

    #[test]
    fn identifies_websocket_link_addresses() {
        assert!(is_web_link_address("weblink-sample.example.org:443"));
        assert!(is_web_link_address("weblink.example.org:443"));
        assert!(!is_web_link_address("192.0.2.1:9092"));
    }
}
