use super::*;
use nim::{MessageSendingState, MessageType};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    conversation: String,
    ids: Vec<String>,
    revision: u64,
}

impl Selection {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn resolve<'a>(&self, store: &'a MessageStore) -> Result<Vec<&'a ChatMessage>, String> {
        if store.revision != self.revision || store.selected() != Some(&self.conversation) {
            return Err("会话已切换，请重新选择消息".into());
        }
        self.ids
            .iter()
            .map(|id| {
                store
                    .get(id)
                    .filter(|row| row.selectable())
                    .ok_or_else(|| "部分消息已删除或撤回，请重新选择".to_owned())
            })
            .collect()
    }
    pub fn deletion(&self, store: &MessageStore) -> Result<Vec<Message>, String> {
        if self.len() > 50 {
            return Err("批量删除限制50条消息".into());
        }
        Ok(self
            .resolve(store)?
            .into_iter()
            .map(|m| m.source.clone())
            .collect())
    }
    pub async fn delete(messages: Vec<Message>) -> nim::Result<()> {
        Client::message_service()?
            .delete_messages(&messages, None, false)
            .await
    }
    pub fn complete_deletion(self, store: &mut MessageStore) {
        if self.revision == store.revision {
            store.end_selection();
        }
        for id in self.ids {
            store.delete(&self.conversation, &id);
        }
    }
}
impl ChatMessage {
    pub fn selectable(&self) -> bool {
        !self.recalled
            && !self.id.is_empty()
            && self.source.message_type != MessageType::Notification
            && self.source.sending_state != Some(MessageSendingState::Sending)
    }
}
impl MessageStore {
    pub fn selecting(&self) -> bool {
        self.selection.is_some()
    }
    pub fn checked(&self, id: &str) -> bool {
        self.selection.as_ref().is_some_and(|ids| ids.contains(id))
    }
    pub fn begin_selection(&mut self, id: &str) {
        if self.get(id).is_some_and(ChatMessage::selectable) {
            self.selection = Some(HashSet::from([id.to_owned()]));
        }
    }
    pub fn toggle_selected(&mut self, id: &str) {
        if !self.get(id).is_some_and(ChatMessage::selectable) {
            return;
        }
        if let Some(ids) = &mut self.selection
            && !ids.remove(id)
        {
            ids.insert(id.into());
        }
    }
    pub fn end_selection(&mut self) {
        self.selection = None;
    }
    pub fn selection(&self) -> Result<Selection, String> {
        let ids: Vec<_> = self
            .rows
            .iter()
            .filter(|row| row.selectable() && self.checked(&row.id))
            .map(|row| row.id.clone())
            .collect();
        if ids.is_empty() {
            return Err("请选择消息".into());
        }
        Ok(Selection {
            ids,
            conversation: self.selected.clone().ok_or("请先选择会话")?,
            revision: self.revision,
        })
    }
}
