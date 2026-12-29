use super::*;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
fn split_command_arguments(input: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for character in input.chars() {
        if escaped {
            current.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        } else if character.is_whitespace() && !quoted {
            if !current.is_empty() {
                arguments.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if escaped {
        current.push('\\');
    }
    if !current.is_empty() {
        arguments.push(current);
    }
    arguments
}

fn create_message_from_draft(draft: &str) -> Result<Message, String> {
    let mut parts = draft.splitn(2, char::is_whitespace);
    let command = parts.next().unwrap_or_default();
    let rest = parts.next().unwrap_or_default().trim();
    match command {
        "/text" => Message::text(rest).map_err(|error| format!("创建文本消息失败：{error}")),
        "/file" => {
            let args = split_command_arguments(rest);
            let rest = if rest.starts_with('"') {
                args.first().map_or("", String::as_str)
            } else {
                rest
            };
            if rest.is_empty() {
                return Err("文件消息格式：/file 文件路径".to_owned());
            }
            Message::file(rest, "", "").map_err(|error| format!("创建文件消息失败：{error}"))
        }
        "/image" => {
            let fields = split_command_arguments(rest);
            let Some(path) = fields.first() else {
                return Err("图片消息格式：/image 文件路径 [宽] [高]".to_owned());
            };
            let width = fields
                .get(1)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            let height = fields
                .get(2)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            Message::image(path, "", "", width, height)
                .map_err(|error| format!("创建图片消息失败：{error}"))
        }
        "/audio" => {
            let fields = split_command_arguments(rest);
            let Some(path) = fields.first() else {
                return Err("音频消息格式：/audio 文件路径 [时长毫秒]".to_owned());
            };
            let duration = fields
                .get(1)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            Message::audio(path, "", "", duration)
                .map_err(|error| format!("创建音频消息失败：{error}"))
        }
        "/video" => {
            let fields = split_command_arguments(rest);
            let Some(path) = fields.first() else {
                return Err("视频消息格式：/video 文件路径 [时长毫秒] [宽] [高]".to_owned());
            };
            let duration = fields
                .get(1)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            let width = fields
                .get(2)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            let height = fields
                .get(3)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            Message::video(path, "", "", duration, width, height)
                .map_err(|error| format!("创建视频消息失败：{error}"))
        }
        "/location" => {
            let fields = rest.splitn(3, char::is_whitespace).collect::<Vec<_>>();
            if fields.len() < 3 {
                return Err("位置消息格式：/location 纬度 经度 地址".to_owned());
            }
            let latitude = fields[0]
                .parse::<f64>()
                .map_err(|_| "位置消息的纬度格式不正确".to_owned())?;
            let longitude = fields[1]
                .parse::<f64>()
                .map_err(|_| "位置消息的经度格式不正确".to_owned())?;
            Message::location(latitude, longitude, fields[2])
                .map_err(|error| format!("创建位置消息失败：{error}"))
        }
        "/custom" => {
            if rest.is_empty() {
                return Err("自定义消息格式：/custom JSON 或文本".to_owned());
            }
            Message::custom(rest, "").map_err(|error| format!("创建自定义消息失败：{error}"))
        }
        _ => Message::text(draft).map_err(|error| format!("创建文本消息失败：{error}")),
    }
}

/// Native file picks stay separate from the text draft. No local path is
/// inserted into editable text or transmitted as message content.
#[derive(Clone)]
pub struct PickedFile {
    // The private clipboard snapshot stays alive through draft switches and retries.
    temporary: Option<Arc<tempfile::TempDir>>,
    kind: &'static str,
    path: std::path::PathBuf,
    size: (u32, u32),
    duration: u32,
}

impl PickedFile {
    pub fn local(
        kind: &'static str,
        path: std::path::PathBuf,
        size: (u32, u32),
        duration: u32,
    ) -> Self {
        Self {
            kind,
            path,
            size,
            duration,
            temporary: None,
        }
    }
    pub fn with_snapshot(mut self, dir: tempfile::TempDir) -> Self {
        debug_assert_eq!(self.path.parent(), Some(dir.path()));
        self.temporary = Some(Arc::new(dir));
        self
    }
    fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("附件")
    }
    fn message(&self) -> Result<Message, String> {
        let path = self.path.to_str().ok_or("无法解析附件路径")?;
        if !self.path.is_file() {
            return Err("文件不存在，请重新选择".into());
        }
        let name = self.name();
        match self.kind {
            "image" => Message::image(path, name, "nim_default_im", self.size.0, self.size.1),
            "audio" => Message::audio(path, name, "nim_default_im", self.duration),
            "video" => Message::video(
                path,
                name,
                "nim_default_im",
                self.duration,
                self.size.0,
                self.size.1,
            ),
            _ => Message::file(path, name, "nim_default_im"),
        }
        .map_err(|e| format!("创建附件消息失败：{e}"))
    }
}

#[derive(Default)]
pub(super) struct Composer {
    file: Option<PickedFile>,
    pub(super) text: String,
    mentions: Vec<Mention>,
    mode: Option<Mode>,
}

enum Mode {
    DeferredReply(Box<nim::MessageRefer>),
    Reply(Box<Message>, String),
    Edit(Box<Message>, String, Vec<Mention>),
}

impl Composer {
    pub(super) fn temporary_file(&self) -> Option<PickedFile> {
        self.file
            .as_ref()
            .filter(|f| f.temporary.is_some())
            .cloned()
    }
    pub(super) fn empty(&self) -> bool {
        self.text.is_empty() && self.mode.is_none() && self.file.is_none()
    }

    pub(super) fn cancel(&mut self) {
        if let Some(Mode::Edit(_, previous, marks)) = self.mode.take() {
            self.text = previous;
            self.mentions = marks;
        }
    }

    fn reference(&self) -> Option<(&str, u64)> {
        match self.mode.as_ref()? {
            Mode::DeferredReply(r) => Some((&r.message_client_id, r.create_time)),
            Mode::Reply(m, _) | Mode::Edit(m, ..) => Some((&m.message_client_id, m.create_time)),
        }
    }
    pub(super) fn clear_through(&mut self, time: u64) {
        if self.reference().is_some_and(|(_, at)| at <= time) {
            self.cancel();
        }
    }
    pub(super) fn invalidate(&mut self, id: &str) {
        if self.reference().is_some_and(|(key, _)| key == id) {
            self.cancel();
        }
    }
}

pub(super) struct PendingSend {
    sequence: u64,
    retry_id: Option<String>,
    uploaded: Option<u32>,
    upload: Arc<Upload>,
    started: std::time::Instant,
}

#[derive(Default)]
struct Upload {
    message: OnceLock<Message>,
    error_code: AtomicU32,
    requested: AtomicBool,
    cancelled: AtomicBool,
}

pub struct CancelUpload {
    conversation: ChatKey,
    sequence: u64,
    upload: Arc<Upload>,
}

impl CancelUpload {
    pub async fn execute(&self) -> nim::Result<()> {
        if let Some(message) = self.upload.message.get() {
            Client::message_service()?
                .cancel_message_attachment_upload(message)
                .await?;
        }
        self.upload.cancelled.store(true, Ordering::Release);
        Ok(())
    }
}

pub struct UploadProgress {
    conversation: ChatKey,
    sequence: u64,
    percent: u32,
}

pub struct SendRequest {
    // Ordinary retries keep the original client ID and never consume the draft.
    resend: Option<Box<Message>>,
    topic: Option<nim::Topic>,
    first: Option<Box<Message>>,
    first_title: Option<String>,
    conversation: ChatKey,
    sequence: u64,
    composer: Composer,
    upload: Arc<Upload>,
}

impl SendRequest {
    pub fn cancelled(&self) -> bool {
        self.upload.cancelled.load(Ordering::Acquire)
    }

    pub fn editing(&self) -> bool {
        matches!(self.composer.mode, Some(Mode::Edit(..)))
    }

    fn attachment(&self) -> bool {
        self.composer.file.is_some()
            || self
                .first
                .as_ref()
                .or(self.resend.as_ref())
                .is_some_and(|m| {
                    matches!(
                        m.message_type,
                        nim::MessageType::File
                            | nim::MessageType::Image
                            | nim::MessageType::Audio
                            | nim::MessageType::Video
                    )
                })
            || (!self.editing()
                && matches!(
                    self.composer.text.split_whitespace().next(),
                    Some("/file" | "/image" | "/video" | "/audio")
                ))
    }

    /// Coalesce progress updates without blocking the SDK callback thread.
    pub fn progress(
        &self,
    ) -> Option<(
        nim::ProgressCallback,
        async_channel::Receiver<UploadProgress>,
    )> {
        if !self.attachment() {
            return None;
        }
        let (tx, rx) = async_channel::bounded(1);
        let conversation = self.conversation.clone();
        let sequence = self.sequence;
        let callback = Box::new(move |percent: u32| {
            let _ = tx.force_send(UploadProgress {
                conversation: conversation.clone(),
                sequence,
                percent: percent.min(100),
            });
        });
        Some((callback, rx))
    }

    pub async fn execute(
        &self,
        progress: Option<nim::ProgressCallback>,
    ) -> Result<Message, String> {
        if self.upload.requested.load(Ordering::Acquire) {
            self.upload.cancelled.store(true, Ordering::Release);
            return Err("上传已取消".into());
        }
        let service = Client::message_service().map_err(|e| e.to_string())?;
        // For a reply older than the in-memory window, recover its exact parent
        // before retrying. Never silently send the contents as an unrelated text.
        let resolved;
        let mode = if let Some(Mode::DeferredReply(reference)) = &self.composer.mode {
            let parent = MessageStore::resolve_reference(reference)
                .await?
                .ok_or("引用消息已删除或撤回")?;
            resolved = Some(Mode::Reply(Box::new(parent), String::new()));
            &resolved
        } else {
            &self.composer.mode
        };
        let text = self.composer.text.trim();
        let previous = match &self.composer.mode {
            Some(Mode::Edit(m, ..)) => m.server_extension.as_deref(),
            _ => None,
        };
        let (extension, push) =
            mentions::encode(&self.composer.mentions, &self.composer.text, previous);
        match mode {
            Some(Mode::Edit(original, ..)) => service
                .modify_message(
                    original,
                    &nim::ModifyMessageParams {
                        text: Some(text.to_owned()),
                        server_extension: extension,
                        ..Default::default()
                    },
                )
                .await
                .map(|result| result.message),
            mode => {
                let mut message = if let Some(original) = &self.resend {
                    let mut retry = original.as_ref().clone();
                    retry.message_status.error_code = 0;
                    retry.sending_state = None;
                    retry
                } else if let Some(first) = &self.first {
                    *first.clone()
                } else {
                    match &self.composer.file {
                        Some(file) => file.message()?,
                        None => create_message_from_draft(text)?,
                    }
                };
                let mut params = super::send_params();
                if self.resend.is_some() {
                    params.push_config = message.push_config.clone();
                } else if message.message_type == nim::MessageType::Text
                    && message.text == text
                    && extension.is_some()
                {
                    message.server_extension = extension;
                    params.push_config = push;
                }
                // Use the exact client ID for cancellation, callbacks and retry.
                message.push_config = params.push_config.clone();
                let _ = self.upload.message.set(message.clone());
                if self.attachment() && self.upload.requested.load(Ordering::Acquire) {
                    self.upload.cancelled.store(true, Ordering::Release);
                    return Err("上传已取消".into());
                }
                if self.first.is_some() || self.topic.is_some() {
                    let service = Client::topic_service().map_err(|e| e.to_string())?;
                    if let (Some(topic), Some(Mode::Reply(parent, _))) = (&self.topic, mode) {
                        service
                            .reply_topic_message(&message, parent, topic, &params, progress)
                            .await
                    } else {
                        let params = nim::SendTopicMessageParams {
                            create_topic_params: self.first_title.as_ref().map(|name| {
                                nim::CreateTopicParams {
                                    topic_name: Some(name.clone()),
                                    ..Default::default()
                                }
                            }),
                            send_message_params: params,
                        };
                        service
                            .send_topic_message(
                                &message,
                                &self.conversation.chat,
                                self.topic.as_ref(),
                                &params,
                                progress,
                            )
                            .await
                    }
                } else if let Some(Mode::Reply(parent, _)) = mode {
                    service
                        .reply_message(&message, parent, &params, progress)
                        .await
                } else {
                    service
                        .send_message(&message, &self.conversation.chat, &params, progress)
                        .await
                }
                .map(|result| result.message)
            }
        }
        .map_err(|e| {
            self.upload.error_code.store(e.code, Ordering::Release);
            if self.upload.requested.load(Ordering::Acquire)
                && e.code == nim::ErrorCode::Cancelled as u32
            {
                self.upload.cancelled.store(true, Ordering::Release);
            }
            e.to_string()
        })
        .and_then(|message| {
            let code = message.message_status.error_code;
            if !matches!(code, 0 | 200)
                || message.sending_state == Some(nim::MessageSendingState::Failed)
            {
                self.upload.error_code.store(code, Ordering::Release);
                Err(format!("发送失败 ({code})"))
            } else {
                Ok(message)
            }
        })
    }
}

impl MessageStore {
    pub fn draft(&self) -> &str {
        &self.composer.text
    }

    pub fn set_draft(&mut self, text: String) -> bool {
        if self.composer.text == text {
            return false;
        }
        mentions::rebase(&mut self.composer.mentions, &self.composer.text, &text);
        self.composer.text = text;
        true
    }

    pub fn mark_mention(&mut self, account: String, range: std::ops::Range<usize>) {
        if !account.is_empty()
            && self
                .composer
                .text
                .get(range.clone())
                .is_some_and(|s| s.starts_with('@') && s.len() > 1)
        {
            self.composer.mentions.push(Mention { account, range });
        }
    }
    pub(super) fn mention_author(&mut self, account: String, name: &str) {
        if self.composer.mentions.iter().any(|m| m.account == account) {
            return;
        }
        let token = format!("@{name}");
        // Electron appends the author to the existing draft. Preserve every
        // existing range even when the first character of both tokens is '@'.
        let start = self.composer.text.len();
        self.composer.text.push_str(&token);
        self.composer.text.push(' ');
        self.mark_mention(account, start..start + token.len());
    }

    pub fn mention_before(&self, caret: usize) -> Option<std::ops::Range<usize>> {
        let draft = self.draft();
        self.composer.mentions.iter().find_map(|m| {
            let end = m.range.end;
            if matches!(&self.composer.mode, Some(Mode::Reply(parent, _)) if parent.sender_id == m.account && m.range.start == 0) {
                return None;
            }
            (caret == end || (caret == end + 1 && draft.get(end..caret) == Some(" ")))
                .then_some(m.range.start..caret)
        })
    }

    pub fn reedit_recalled(&mut self, id: &str) -> bool {
        if !self.composer.empty() {
            return false;
        }
        let Some(source) = self.reedit_source(id) else {
            return false;
        };
        let parent = source
            .thread_reply
            .as_ref()
            .filter(|r| self.reference_available(r))
            .cloned();
        let text = source.text.clone();
        self.composer.mentions = mentions(source);
        self.composer.text = text;
        if let Some(r) = parent
            && !self.reply(&r.message_client_id)
        {
            self.composer.mode = Some(Mode::DeferredReply(Box::new(r)));
        }
        true
    }

    pub fn discard_all_mention(&mut self) {
        self.composer.mentions.retain(|m| m.account != "ait_all");
    }
    pub fn composer_label(&self) -> &str {
        match &self.composer.mode {
            Some(Mode::Edit(..)) => "正在编辑消息",
            Some(Mode::Reply(_, label)) => label,
            Some(Mode::DeferredReply(_)) => "引用原消息",
            None => "",
        }
    }

    pub fn edit(&mut self, id: &str) -> bool {
        if self.composer.file.is_some() {
            return false;
        }
        let Some(m) = self.rows.iter().find(|m| {
            m.id == id
                && m.is_self
                && !m.recalled
                && m.kind == "文本"
                && m.send_failure().is_none()
                && m.source.sending_state != Some(nim::MessageSendingState::Sending)
        }) else {
            return false;
        };
        self.composer.cancel();
        let previous = std::mem::replace(&mut self.composer.text, m.source.text.clone());
        let marks = std::mem::replace(&mut self.composer.mentions, mentions(&m.source));
        self.composer.mode = Some(Mode::Edit(Box::new(m.source.clone()), previous, marks));
        true
    }

    pub fn reply(&mut self, id: &str) -> bool {
        let Some(m) = self.get(id).filter(|m| {
            !m.recalled
                && m.send_failure().is_none()
                && m.source.sending_state != Some(nim::MessageSendingState::Sending)
        }) else {
            return false;
        };
        let mode = Mode::Reply(
            Box::new(m.source.clone()),
            format!("回复 {}：{}", m.sender, m.text),
        );
        self.composer.cancel();
        self.composer.mode = Some(mode);
        true
    }

    pub fn cancel_composition(&mut self) {
        self.composer.cancel();
    }

    pub fn pick_attachment(
        &mut self,
        kind: &'static str,
        path: std::path::PathBuf,
        size: (u32, u32),
    ) -> bool {
        self.pick_media(kind, path, size, 0)
    }
    pub fn pick_media(
        &mut self,
        kind: &'static str,
        path: std::path::PathBuf,
        size: (u32, u32),
        duration: u32,
    ) -> bool {
        let Some(ticket) = self.begin_pick() else {
            return false;
        };
        self.finish_pick(ticket, Some(PickedFile::local(kind, path, size, duration)))
    }

    pub fn begin_pick(&mut self) -> Option<u64> {
        if self.selected.is_none()
            || self.selecting()
            || matches!(self.scope, Scope::First(_) | Scope::Index)
            || matches!(self.composer.mode, Some(Mode::Edit(..)))
        {
            return None;
        }
        self.sequence += 1;
        self.pending_pick = Some(self.sequence);
        self.pending_pick
    }
    pub fn picking(&self) -> bool {
        self.pending_pick.is_some()
    }
    /// Ignore a worker that finished after a new pick, Esc or navigation.
    pub fn finish_pick(&mut self, ticket: u64, file: Option<PickedFile>) -> bool {
        if self.pending_pick != Some(ticket) {
            return false;
        }
        self.pending_pick = None;
        if self.selecting() || matches!(self.composer.mode, Some(Mode::Edit(..))) {
            return false;
        }
        if let Some(file) = file {
            self.composer.file = Some(file);
        }
        true
    }
    pub fn picked_image(&self) -> Option<&std::path::Path> {
        self.composer
            .file
            .as_ref()
            .filter(|f| f.kind == "image")
            .map(|f| f.path.as_path())
    }
    pub fn picked_filename(&self) -> Option<&str> {
        self.composer.file.as_ref().map(PickedFile::name)
    }
    pub fn unpick_attachment(&mut self) {
        self.pending_pick = None;
        self.composer.file = None;
    }

    pub fn can_send(&self) -> bool {
        !self.selecting()
            && !self.picking()
            && (self.composer.file.is_some() || !self.draft().trim().is_empty())
            && !matches!(self.scope, Scope::First(_) | Scope::Index)
            && self
                .key()
                .is_some_and(|key| !self.sending.contains_key(&key))
    }

    pub fn begin_send(&mut self) -> Option<SendRequest> {
        self.prepare_send(false).ok().flatten()
    }
    pub fn prepare_send(&mut self, retry: bool) -> Result<Option<SendRequest>, String> {
        self.prepare_send_in(retry, crate::store::Language::default())
    }
    pub fn prepare_send_in(
        &mut self,
        retry: bool,
        language: crate::store::Language,
    ) -> Result<Option<SendRequest>, String> {
        if !retry && !self.can_send() {
            return Ok(None);
        }
        let first = if retry {
            let Some(message) = self.retry_message() else {
                return Ok(None);
            };
            Some(Box::new(message))
        } else if self.scope == Scope::New {
            let message = match &self.composer.file {
                Some(file) => file.message()?,
                None => create_message_from_draft(self.draft().trim())?,
            };
            Some(Box::new(
                self.stage_first(message, language)
                    .ok_or("创建子会话失败")?,
            ))
        } else {
            None
        };
        let Some(conversation) = self.key() else {
            return Ok(None);
        };
        let topic = if let Scope::Real(_) = conversation.scope {
            Some(self.current_topic().ok_or("子会话已移除")?.topic.clone())
        } else {
            None
        };
        self.sequence += 1;
        let mut composer = if retry {
            Composer {
                file: self.current_topic().and_then(|r| r.first_file.clone()),
                ..Default::default()
            }
        } else {
            std::mem::take(&mut self.composer)
        };
        if composer.file.is_some() {
            self.composer.text = std::mem::take(&mut composer.text);
            self.composer.mentions = std::mem::take(&mut composer.mentions);
        }
        let request = SendRequest {
            resend: None,
            first_title: first
                .as_ref()
                .and_then(|_| self.current_topic())
                .map(|r| r.topic.topic_name.clone()),
            topic,
            first,
            conversation,
            sequence: self.sequence,
            composer,
            upload: Arc::default(),
        };
        self.register_send(&request);
        Ok(Some(request))
    }

    pub fn retry_pending(&self, id: &str) -> bool {
        self.key()
            .and_then(|k| self.sending.get(&k))
            .and_then(|p| p.retry_id.as_deref())
            == Some(id)
    }

    pub fn prepare_resend(&mut self, id: &str) -> Result<SendRequest, &'static str> {
        let conversation = self.key().ok_or("会话不存在")?;
        if self.sending.contains_key(&conversation) || self.selecting() {
            return Err("正在发送，请稍后再试");
        }
        let row = self
            .get(id)
            .filter(|r| r.retryable())
            .ok_or("该消息无法重发")?;
        if conversation.scope != Scope::Linear || self.cancelled_file(id) {
            return Err("该消息无法重发");
        }
        let mut composer = Composer::default();
        if let Some(r) = &row.source.thread_reply {
            if !self.reference_available(r) {
                return Err("引用消息已删除或撤回");
            }
            composer.mode = Some(match self.get(&r.message_client_id) {
                Some(parent) => Mode::Reply(Box::new(parent.source.clone()), String::new()),
                None => Mode::DeferredReply(Box::new(r.clone())),
            });
        }
        let original = Box::new(row.source.clone());
        self.sequence += 1;
        let request = SendRequest {
            resend: Some(original),
            first: None,
            first_title: None,
            topic: None,
            conversation,
            sequence: self.sequence,
            composer,
            upload: Arc::default(),
        };
        self.register_send(&request);
        Ok(request)
    }

    fn register_send(&mut self, request: &SendRequest) {
        self.sending.insert(
            request.conversation.clone(),
            PendingSend {
                retry_id: request.resend.as_ref().map(|m| m.message_client_id.clone()),
                sequence: self.sequence,
                uploaded: request.attachment().then_some(0),
                upload: request.upload.clone(),
                started: std::time::Instant::now(),
            },
        );
    }

    pub fn cancelling_upload(&self) -> bool {
        self.key()
            .and_then(|id| self.sending.get(&id))
            .is_some_and(|p| p.upload.requested.load(Ordering::Acquire))
    }
    pub fn cancel_upload(&self) -> Option<CancelUpload> {
        let conversation = self.key()?;
        let pending = self.sending.get(&conversation)?;
        if pending.uploaded? >= 100 || pending.upload.requested.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(CancelUpload {
            conversation,
            sequence: pending.sequence,
            upload: pending.upload.clone(),
        })
    }
    pub fn cancel_failed(&self, request: CancelUpload) -> bool {
        if self
            .sending
            .get(&request.conversation)
            .is_none_or(|p| p.sequence != request.sequence)
        {
            return false;
        }
        request.upload.requested.store(false, Ordering::Release);
        self.key().as_ref() == Some(&request.conversation)
    }
    pub fn upload_speed(&self) -> Option<String> {
        let pending = self.sending.get(&self.key()?)?;
        let message = pending.upload.message.get()?;
        let size = crate::model::AttachmentPreview::from_message(message)?.size;
        let elapsed = pending.started.elapsed().as_secs_f64();
        let progress = pending.uploaded?;
        if size == 0 || elapsed < 0.2 || progress == 0 {
            return None;
        }
        let speed = size as f64 * f64::from(progress) / 100. / elapsed;
        Some(if speed >= 1048576. {
            format!("{:.1} MB/s", speed / 1048576.)
        } else {
            format!("{:.1} KB/s", speed / 1024.)
        })
    }
    pub fn upload_percent(&self) -> Option<u32> {
        self.sending.get(&self.key()?)?.uploaded
    }
    pub fn update_progress(&mut self, update: UploadProgress) -> bool {
        let Some(active) = self.sending.get_mut(&update.conversation) else {
            return false;
        };
        if active.sequence != update.sequence || active.uploaded.is_none_or(|p| p >= update.percent)
        {
            return false;
        }
        active.uploaded = Some(update.percent);
        self.key().as_ref() == Some(&update.conversation)
    }

    /// A deleted chat invalidates its pending sends. A new draft written while
    /// waiting always wins over a failed request, including after navigation.
    pub fn cancelled_file(&self, id: &str) -> bool {
        self.cancelled_files
            .get(id)
            .is_some_and(|(k, _, _)| self.key().as_ref() == Some(k))
    }
    pub fn restore_upload(&mut self, id: &str) -> bool {
        if !self.cancelled_file(id)
            || self.composer.file.is_some()
            || self.composer.mode.is_some()
            || self.picking()
            || self.selecting()
        {
            return false;
        }
        let (key, _, file) = self.cancelled_files.remove(id).unwrap();
        self.delete(&key.chat, id);
        self.composer.file = Some(file);
        true
    }
    pub fn finish_send(&mut self, request: SendRequest, sent: Option<Message>) -> bool {
        // The topic-added callback may already have replaced a first-message key.
        let Some(id) = self
            .sending
            .iter()
            .find(|(_, s)| s.sequence == request.sequence)
            .map(|(k, _)| k.clone())
        else {
            return false;
        };
        self.sending.remove(&id);
        let current = self.key().as_ref() == Some(&id);
        if request.first.is_some() {
            let cancelled = request.cancelled() && sent.is_none();
            if cancelled && current && request.composer.file.is_some() {
                let mut draft = std::mem::take(&mut self.composer);
                draft.file = request.composer.file;
                self.first_result(&id, None, true);
                self.new_topic();
                self.composer = draft;
                return true;
            }
            self.first_result(&id, sent.as_ref(), cancelled);
            if let Some(message) = sent {
                self.apply_messages(vec![message]);
            }
            return current;
        }
        if sent.is_none()
            && request.cancelled()
            && id.scope == Scope::Linear
            && let Some(file) = request.composer.file.as_ref()
        {
            let mut message = request.upload.message.get().cloned().unwrap_or_default();
            if message.message_client_id.is_empty() {
                message.message_client_id = uuid::Uuid::new_v4().to_string();
            }
            message.conversation_id = id.chat.clone();
            message.conversation_type = crate::model::parse_conversation_id(&id.chat)
                .map(|(kind, _)| kind)
                .unwrap_or_default();
            message.sender_id = id.chat.split('|').next().unwrap_or_default().to_string();
            message.is_self = true;
            message.message_type = match file.kind {
                "image" => nim::MessageType::Image,
                "video" => nim::MessageType::Video,
                "audio" => nim::MessageType::Audio,
                _ => nim::MessageType::File,
            };
            message.text = file.name().to_string();
            message.create_time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            message.sending_state = Some(nim::MessageSendingState::Failed);
            message.attachment_upload_state = Some(nim::MessageAttachmentUploadState::Failed);
            self.cancelled_files.insert(
                message.message_client_id.clone(),
                (id, message.clone(), file.clone()),
            );
            if current {
                self.apply_messages(vec![message]);
            }
            return current;
        }
        let code = request.upload.error_code.load(Ordering::Acquire);
        if let Some(previous) = &request.resend {
            if let Some(sent) = sent {
                if previous.message_client_id != sent.message_client_id {
                    self.delete(&id.chat, &previous.message_client_id);
                }
                self.apply_messages(vec![sent]);
            } else if current
                && code != 0
                && self.get(&previous.message_client_id).is_some_and(|m| {
                    !m.recalled
                        && m.source.sending_state != Some(nim::MessageSendingState::Succeeded)
                })
            {
                let mut failed = previous.as_ref().clone();
                failed.message_status.error_code = code;
                failed.sending_state = Some(nim::MessageSendingState::Failed);
                self.apply_messages(vec![failed]);
            }
            return current;
        }
        if code != 0
            && sent.is_none()
            && !request.cancelled()
            && id.scope == Scope::Linear
            && let Some(original) = request.upload.message.get()
            && original.message_type == nim::MessageType::Text
            && !original.message_client_id.is_empty()
        {
            let mut failed = original.clone();
            failed.sending_state = Some(nim::MessageSendingState::Failed);
            failed.message_status.error_code = code;
            failed.conversation_id = id.chat.clone();
            failed.conversation_type = crate::model::parse_conversation_id(&id.chat)
                .map(|(kind, _)| kind)
                .unwrap_or_default();
            failed.sender_id = id.chat.split('|').next().unwrap_or_default().to_string();
            failed.is_self = true;
            if failed.create_time == 0 {
                failed.create_time = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
            }
            match &request.composer.mode {
                Some(Mode::Reply(parent, _)) => {
                    failed.thread_reply = Some(super::actions::message_refer(parent))
                }
                Some(Mode::DeferredReply(r)) => failed.thread_reply = Some((**r).clone()),
                _ => {}
            }
            if current
                && !self.get(&failed.message_client_id).is_some_and(|r| {
                    r.source.sending_state == Some(nim::MessageSendingState::Succeeded)
                })
            {
                self.apply_messages(vec![failed]);
            }
            if current {
                return true;
            }
        }
        let mut composer = request.composer;
        if let Some(file) = composer.file.take() {
            if let Some(sent) = sent {
                self.apply_messages(vec![sent]);
            } else {
                let draft = if current {
                    &mut self.composer
                } else {
                    self.drafts.entry(id).or_default()
                };
                if draft.file.is_none() && !matches!(draft.mode, Some(Mode::Edit(..))) {
                    draft.file = Some(file);
                    if draft.mode.is_none() {
                        draft.mode = composer.mode;
                    }
                }
            }
            return current;
        }
        if let Some(sent) = sent {
            self.apply_messages(vec![sent]);
            composer.text.clear();
            composer.mentions.clear();
            composer.cancel();
        }
        if current {
            if self.composer.empty() {
                self.composer = composer;
            }
        } else if !composer.empty() {
            self.drafts.entry(id).or_insert(composer);
        }
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recalled_replies_restore_their_own_utf16_mentions_and_parent() {
        let mut s = MessageStore::default();
        let chat = "me|2|g";
        s.select(chat.into());
        let parent = Message {
            conversation_id: chat.into(),
            message_client_id: "p".into(),
            sender_id: "peer".into(),
            text: "问题".into(),
            message_type: nim::MessageType::Text,
            ..Default::default()
        };
        s.apply_messages(vec![parent.clone()]);
        for (id, name) in [("1", "甲"), ("2", "乙")] {
            let draft = format!("🙂 @{name} 答复");
            let (ext, _) = mentions::encode(
                &[Mention {
                    account: id.into(),
                    range: "🙂 ".len().."🙂 @甲".len(),
                }],
                &draft,
                None,
            );
            s.apply_messages(vec![Message {
                conversation_id: chat.into(),
                message_client_id: id.into(),
                is_self: true,
                sender_id: "me".into(),
                text: draft,
                message_type: nim::MessageType::Text,
                server_extension: ext,
                thread_reply: Some(super::super::actions::message_refer(&parent)),
                ..Default::default()
            }]);
            s.mark_message_recalled(chat, id);
        }
        for (id, name) in [("2", "乙"), ("1", "甲")] {
            assert!(s.reedit_recalled(id));
            assert_eq!(s.draft(), format!("🙂 @{name} 答复"));
            assert_eq!(s.composer.mentions.len(), 1);
            assert_eq!(s.composer.mentions[0].account, id);
            assert!(s.composer_label().contains("问题"));
            s.cancel_composition();
            s.set_draft(String::new());
        }
    }

    #[test]
    fn revisiting_a_recalled_reply_does_not_drop_an_unloaded_parent() {
        let mut s = MessageStore::default();
        s.select("a".into());
        s.apply_messages(vec![Message {
            conversation_id: "a".into(),
            message_client_id: "r".into(),
            is_self: true,
            text: "答复".into(),
            message_type: nim::MessageType::Text,
            thread_reply: Some(nim::MessageRefer {
                conversation_id: "a".into(),
                message_client_id: "parent".into(),
                ..Default::default()
            }),
            ..Default::default()
        }]);
        s.mark_message_recalled("a", "r");
        s.select("b".into());
        s.select("a".into());
        assert!(s.reedit_recalled("r"));
        assert!(
            matches!(&s.composer.mode,Some(Mode::DeferredReply(r)) if r.message_client_id=="parent")
        );
        s.delete("a", "parent");
        assert!(s.composer_label().is_empty());
        assert_eq!(s.draft(), "答复");
    }

    #[test]
    fn resend_preserves_reply_mentions_and_separate_draft() {
        use nim::MessageSendingState::{Failed, Succeeded};
        let mut s = MessageStore::default();
        s.select("me|2|group".into());
        let parent = Message {
            conversation_id: "me|2|group".into(),
            sender_id: "a".into(),
            message_client_id: "parent".into(),
            message_server_id: "42".into(),
            message_type: nim::MessageType::Text,
            text: "问题".into(),
            create_time: 1,
            ..Default::default()
        };
        s.apply_messages(vec![parent.clone()]);
        assert!(s.reply("parent"));
        s.set_draft("@甲 答复".into());
        s.mark_mention("a".into(), 0.."@甲".len());
        let request = s.begin_send().unwrap();
        let (server_extension, push_config) =
            mentions::encode(&request.composer.mentions, &request.composer.text, None);
        let _ = request.upload.message.set(Message {
            text: request.composer.text.clone(),
            server_extension,
            push_config,
            create_time: 2,
            message_client_id: "reply".into(),
            message_type: nim::MessageType::Text,
            ..Default::default()
        });
        request.upload.error_code.store(102426, Ordering::Release);
        s.set_draft("还没写完".into());
        assert!(s.finish_send(request, None));
        assert_eq!(
            s.get("reply").unwrap().send_failure(),
            Some("对方已将你拉黑，消息发送失败")
        );
        let retry = s.prepare_resend("reply").unwrap();
        assert!(s.retry_pending("reply") && s.prepare_resend("reply").is_err());
        assert!(!s.edit("reply") && !s.reply("reply"));
        let mut sent = *retry.resend.clone().unwrap();
        assert_eq!(sent.sending_state, Some(Failed));
        assert_eq!(
            sent.thread_reply.as_ref().unwrap().message_client_id,
            "parent"
        );
        assert_eq!(sent.push_config.force_push_account_ids, ["a"]);
        assert_eq!(mentions(&sent)[0].account, "a");
        assert!(matches!(&retry.composer.mode,Some(Mode::Reply(m,_)) if m.text=="问题"));
        retry.upload.error_code.store(108306, Ordering::Release);
        s.finish_send(retry, None);
        assert_eq!(s.get("reply").unwrap().send_failure(), Some("群禁言"));
        let retry = s.prepare_resend("reply").unwrap();
        let stale = sent.clone();
        sent.sending_state = Some(Succeeded);
        sent.message_status.error_code = 0;
        assert!(s.finish_send(retry, Some(sent)));
        s.apply_messages(vec![stale]);
        assert_eq!(s.rows().len(), 2);
        assert!(!s.get("reply").unwrap().retryable() && !s.retry_pending("reply"));
        assert_eq!(s.draft(), "还没写完");
    }

    #[test]
    fn failed_reply_never_falls_back_to_an_unrelated_text() {
        let mut s = MessageStore::default();
        s.select("a".into());
        let parent = Message {
            conversation_id: "a".into(),
            message_client_id: "p".into(),
            message_server_id: "9".into(),
            ..Default::default()
        };
        let mut m = Message {
            is_self: true,
            conversation_id: "a".into(),
            message_client_id: "r".into(),
            message_type: nim::MessageType::Text,
            sending_state: Some(nim::MessageSendingState::Failed),
            thread_reply: Some(super::super::actions::message_refer(&parent)),
            ..Default::default()
        };
        s.apply_messages(vec![parent]);
        for (code, reason) in [
            (195002, "触发敏感词"),
            (104404, "双方关系已解除，如需沟通，请申请"),
            (408, "网络异常，发送失败"),
        ] {
            m.message_status.error_code = code;
            s.apply_messages(vec![m.clone()]);
            let row = s.get("r").unwrap();
            assert_eq!(row.send_failure(), Some(reason));
            assert_eq!(row.retryable(), code != 195002);
            assert!(!row.shows_receipt());
        }
        let r = m.thread_reply.as_ref().unwrap();
        let mut wrong = r.clone();
        wrong.conversation_id = "b".into();
        assert!(!s.reference_available(&wrong));
        let mut wrong = r.clone();
        wrong.message_server_id = "8".into();
        assert!(!s.reference_available(&wrong));
        assert!(s.reference_available(r));
        s.mark_message_recalled("a", "p");
        assert!(s.prepare_resend("r").is_err());
        s.delete("a", "p");
        assert!(!s.reference_available(r));
    }

    #[test]
    fn cancellation_before_dispatch_and_stale_callbacks_are_scoped() {
        let mut s = MessageStore::default();
        s.select("a".into());
        s.set_draft("草稿".into());
        s.pick_attachment("image", "/tmp/retry.png".into(), (40, 20));
        let send = s.begin_send().unwrap();
        let cancel = s.cancel_upload().unwrap();
        assert!(s.cancel_upload().is_none() && s.cancelling_upload());
        s.select("b".into());
        assert!(s.cancel_upload().is_none() && !s.cancelling_upload());
        futures_executor::block_on(cancel.execute()).unwrap();
        assert!(futures_executor::block_on(send.execute(None)).is_err() && send.cancelled());
        assert!(!s.finish_send(send, None));
        s.select("a".into());
        assert!(s.picked_filename().is_none());
        let failed = s.rows().first().unwrap();
        assert_eq!(failed.sending_state, "发送失败");
        let id = failed.id.clone();
        assert!(s.restore_upload(&id));
        assert!(s.rows().is_empty());
        assert_eq!(s.picked_filename(), Some("retry.png"));
        assert_eq!(s.draft(), "草稿");
        let retry = s.begin_send().unwrap();
        let stale = s.cancel_upload().unwrap();
        assert!(s.finish_send(retry, None));
        let next = s.begin_send().unwrap();
        let new = s.cancel_upload().unwrap();
        assert!(!s.cancel_failed(stale) && s.cancelling_upload());
        assert!(s.cancel_failed(new) && !s.cancelling_upload());
        let (progress, rx) = next.progress().unwrap();
        progress(100);
        s.update_progress(rx.try_recv().unwrap());
        assert!(s.cancel_upload().is_none());
    }

    #[test]
    fn uploads_follow_their_chat_and_do_not_touch_drafts() {
        let mut store = MessageStore::default();
        store.select("a".into());
        store.set_draft("保留文字".into());
        assert!(store.pick_attachment("image", "/tmp/private path/图片 1.png".into(), (240, 320)));
        let request = store.begin_send().unwrap();
        assert_eq!(store.draft(), "保留文字");
        assert_eq!(store.upload_percent(), Some(0));
        let (update, rx) = request.progress().unwrap();
        update(15);
        update(63);
        assert!(store.update_progress(rx.try_recv().unwrap()));
        assert_eq!(store.upload_percent(), Some(63));
        update(50);
        assert!(!store.update_progress(rx.try_recv().unwrap()));
        store.select("b".into());
        update(80);
        assert!(!store.update_progress(rx.try_recv().unwrap()));
        assert_eq!(store.upload_percent(), None);
        store.select("a".into());
        assert_eq!(store.upload_percent(), Some(80));
        store.finish_send(request, None);
        assert_eq!(store.picked_filename(), Some("图片 1.png"));
        let retry = store.begin_send().unwrap();
        update(100);
        assert!(!store.update_progress(rx.try_recv().unwrap()));
        assert_eq!(store.upload_percent(), Some(0));
        store.finish_send(
            retry,
            Some(Message {
                conversation_id: "a".into(),
                ..Default::default()
            }),
        );
        assert_eq!(store.draft(), "保留文字");
        assert!(store.upload_percent().is_none() && store.picked_filename().is_none());
        assert!(store.begin_send().unwrap().progress().is_none());
    }
}
