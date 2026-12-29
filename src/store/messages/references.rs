use super::*;
use nim::{MessageRefer, MessageSendingState as State, MessageType};

impl crate::store::RootStore {
    pub fn message_sender<'a>(&'a self, m: &'a ChatMessage) -> &'a String {
        let sender = &m.source.sender_id;
        let friend = self.directory.friend(sender);
        let alias = friend.map(|f| &f.alias).filter(|n| !n.trim().is_empty());
        let nickname = (self.messages.selected() == Some(&m.source.conversation_id)
            && m.source.conversation_type != nim::ConversationType::P2P)
            .then(|| self.messages.roster_member(sender))
            .flatten()
            .and_then(|member| member.team_nick.as_ref())
            .filter(|n| !n.trim().is_empty());
        alias
            .or(nickname)
            .or_else(|| {
                m.is_self
                    .then(|| &self.settings.profile().name)
                    .filter(|n| !n.trim().is_empty())
            })
            .or_else(|| friend.map(|f| &f.title))
            .or_else(|| {
                self.directory
                    .profile(sender)?
                    .name
                    .as_ref()
                    .filter(|n| !n.trim().is_empty())
            })
            .unwrap_or(&m.sender)
    }
}

impl ChatMessage {
    pub fn send_failure(&self) -> Option<&'static str> {
        if !self.is_self || self.recalled || self.source.sending_state == Some(State::Sending) {
            return None;
        }
        let code = self.source.message_status.error_code;
        if matches!(code, 0 | 200) && self.source.sending_state != Some(State::Failed) {
            return None;
        }
        Some(match code {
            102426 => "对方已将你拉黑，消息发送失败",
            104404 => "双方关系已解除，如需沟通，请申请",
            108306 => "群禁言",
            195002 => "触发敏感词",
            _ => "网络异常，发送失败",
        })
    }
    pub fn retryable(&self) -> bool {
        self.send_failure().is_some()
            && !self.id.is_empty()
            && self.source.message_status.error_code != 195002
            && !matches!(
                self.source.message_type,
                MessageType::Notification | MessageType::Call
            )
    }
}
fn matches_reference(m: &Message, r: &MessageRefer) -> bool {
    !m.is_deleted
        && m.conversation_id == r.conversation_id
        && m.message_client_id == r.message_client_id
        && (r.message_server_id.is_empty() || m.message_server_id == r.message_server_id)
}

impl MessageStore {
    pub fn reference_available(&self, r: &MessageRefer) -> bool {
        !r.message_client_id.is_empty()
            && self.selected() == Some(&r.conversation_id)
            && !self.deleted.contains(&r.message_client_id)
            && !self.recalled.contains(&r.message_client_id)
            && !self
                .cleared_through
                .is_some_and(|t| r.create_time != 0 && r.create_time <= t)
            && self
                .get(&r.message_client_id)
                .is_none_or(|m| !m.recalled && matches_reference(&m.source, r))
    }

    pub async fn resolve_reference(r: &MessageRefer) -> Result<Option<Message>, String> {
        let list = Client::message_service()
            .map_err(|e| e.to_string())?
            .get_message_list_by_refers(std::slice::from_ref(r))
            .await
            .map_err(|e| e.to_string())?;
        Ok(list.into_iter().find(|m| matches_reference(m, r)))
    }
}
