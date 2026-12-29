mod actions;
mod recalls;
mod receipts;
mod references;
pub use composer::SendRequest;
use recalls::Recall;
pub use receipts::ReceiptState;
pub(super) use receipts::send_params;
mod topics;
use topics::{ChatKey, Scope};
pub use topics::{FirstState, TopicRow, TopicStore};
mod composer;
pub use composer::PickedFile;
mod mentions;
pub use mentions::{Mention, mentions};
mod paging;
mod search;
pub use search::SearchRequest;
mod selection;
use crate::model::ChatMessage;
pub use actions::MessageAction;
use composer::Composer;
use nim::{Client, Message};
pub use selection::Selection;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct MessageStore {
    selected: Option<String>,
    pub topics: TopicStore,
    scope: Scope,
    topic_paging: topics::TopicPaging,
    selection: Option<HashSet<String>>,
    rows: Vec<ChatMessage>,
    // Includes the recent tail hidden behind a search gap. UI lookups use visible_index.
    row_indices: HashMap<String, usize>,
    composer: Composer,
    pending_pick: Option<u64>,
    roster: Vec<nim::TeamMember>,
    roster_index: HashMap<String, usize>,
    roster_revision: u64,
    drafts: HashMap<ChatKey, Composer>,
    sending: HashMap<ChatKey, composer::PendingSend>,
    sequence: u64,
    revision: u64,
    deleted: HashSet<String>,
    recalled: HashSet<String>,
    recent_recalls: HashMap<(String, String), Recall>,
    // Cancelled uploads are local only. The file may own a temporary clipboard image.
    cancelled_files: HashMap<String, (ChatKey, Message, PickedFile)>,
    cleared_through: Option<u64>,
    peer_read_through: Option<u64>,
    interaction_revision: u64,
    receipts: receipts::Receipts,
    pending_interactions: HashSet<String>,
    pending_reactions: HashSet<(String, String, u32)>,
    search: search::Search,
    paging: paging::Paging,
}

impl MessageStore {
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }
    pub fn rows(&self) -> &[ChatMessage] {
        self.paging.visible(&self.rows)
    }
    pub fn get(&self, id: &str) -> Option<&ChatMessage> {
        self.row_indices.get(id).map(|&i| &self.rows[i])
    }

    pub fn visible_index(&self, id: &str) -> Option<usize> {
        self.row_indices
            .get(id)
            .copied()
            .filter(|&i| i < self.rows().len())
    }

    fn clear_rows(&mut self) {
        self.rows.clear();
        self.row_indices.clear();
    }

    fn refresh_indices(&mut self, start: usize) {
        for (index, row) in self.rows.iter().enumerate().skip(start) {
            *self.row_indices.get_mut(&row.id).expect("indexed message") = index;
        }
    }

    fn drain_prefix(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        for removed in self.rows.drain(..count) {
            self.row_indices.remove(&removed.id);
        }
        self.refresh_indices(0);
    }

    /// Chronological deliveries only touch the tail. Sort at most once for an
    /// out-of-order SDK batch, keeping duplicate IDs discoverable during the batch.
    fn append_row(&mut self, row: ChatMessage) -> bool {
        let out_of_order = self
            .rows
            .last()
            .is_some_and(|prev| (prev.timestamp, &prev.id) > (row.timestamp, &row.id));
        self.row_indices.insert(row.id.clone(), self.rows.len());
        self.rows.push(row);
        out_of_order
    }
    pub fn select(&mut self, id: String) {
        self.select_scope(id, Scope::Linear)
    }
    fn select_scope(&mut self, id: String, scope: Scope) {
        self.close_receipt_detail();
        self.topic_paging = Default::default();
        self.pending_pick = None;
        self.revision += 1;
        self.pending_interactions.clear();
        self.return_to_recent();
        self.paging = Default::default();
        if self.selected.as_ref() != Some(&id) || self.scope != scope {
            if let Some(previous) = self.key()
                && self.scope != Scope::New
                && !self.composer.empty()
            {
                self.drafts
                    .insert(previous, std::mem::take(&mut self.composer));
            }
            self.scope = scope.clone();
            self.composer = self
                .drafts
                .remove(&ChatKey {
                    chat: id.clone(),
                    scope,
                })
                .unwrap_or_default();
            self.end_selection();
            self.selected = Some(id);
            self.roster.clear();
            self.roster_index.clear();
            self.clear_rows();
            self.deleted.clear();
            self.recalled.clear();
            self.peer_read_through = None;
            self.cleared_through = None;
            self.expire_recalls();
            let mut restored = Vec::new();
            for ((chat, id), recall) in &self.recent_recalls {
                if self.selected() == Some(chat.as_str()) && self.in_scope(&recall.placeholder) {
                    self.recalled.insert(id.clone());
                    restored.push(recall.placeholder.clone());
                }
            }
            let cancelled = self
                .cancelled_files
                .values()
                .filter(|(k, _, _)| {
                    self.selected() == Some(k.chat.as_str()) && self.scope == k.scope
                })
                .map(|(_, m, _)| m.clone())
                .chain(restored)
                .collect();
            self.apply_messages(cancelled);
        }
        self.clear_search();
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn accept_history(&mut self, revision: u64, messages: Vec<Message>) -> bool {
        if revision != self.revision {
            return false;
        }
        // Ignore older copies of messages already delivered by the event stream.
        let mut reorder = false;
        for message in messages {
            if self.accepts(&message) && !self.row_indices.contains_key(&message.message_client_id)
            {
                let row = self.make_row(message);
                if !row.recalled {
                    self.pending_interactions.insert(row.id.clone());
                }
                reorder |= self.append_row(row);
            }
        }
        if reorder {
            self.sort_rows();
        }
        true
    }
    pub fn delete(&mut self, chat: &str, id: &str) {
        self.cancelled_files
            .retain(|key, (k, _, _)| k.chat != chat || key != id);
        self.recent_recalls.remove(&(chat.into(), id.into()));
        self.search.remove(chat, id);
        self.topics.invalidate(chat, id, false);
        for (_, draft) in self.drafts.iter_mut().filter(|(k, _)| k.chat == chat) {
            draft.invalidate(id);
        }
        if self.selected() != Some(chat) {
            return;
        }
        if let Some(ids) = &mut self.selection {
            ids.remove(id);
        }
        self.composer.invalidate(id);
        self.deleted.insert(id.to_owned());
        if let Some(index) = self.row_indices.remove(id) {
            self.rows.remove(index);
            self.refresh_indices(index);
        }
        if self.has_newer() && self.rows().is_empty() {
            self.return_to_recent();
        }
    }
    pub fn delete_conversations(&mut self, ids: &[String]) -> bool {
        if self.selected.as_ref().is_some_and(|id| ids.contains(id)) {
            self.close_receipt_detail();
        }
        self.topics.remove_parents(ids);
        self.drafts.retain(|id, _| !ids.contains(&id.chat));
        self.cancelled_files
            .retain(|_, (k, _, _)| !ids.contains(&k.chat));
        self.recent_recalls
            .retain(|(chat, _), _| !ids.contains(chat));
        self.sending.retain(|id, _| !ids.contains(&id.chat));
        self.search.delete_conversations(ids);
        if self.selected.as_ref().is_some_and(|id| ids.contains(id)) {
            self.end_selection();
            self.selected = None;
            self.scope = Scope::Linear;
            self.topic_paging = Default::default();
            self.roster.clear();
            self.roster_index.clear();
            self.paging = Default::default();
            self.pending_interactions.clear();
            self.clear_rows();
            self.composer = Composer::default();
            self.pending_pick = None;
            self.revision += 1;
            self.clear_search();
            true
        } else {
            false
        }
    }
    pub(super) fn is_new_incoming(&self, message: &Message) -> bool {
        self.accepts(message)
            && !self.recalled.contains(&message.message_client_id)
            && self.get(&message.message_client_id).is_none()
    }

    fn accepts(&self, message: &Message) -> bool {
        self.selected.as_ref() == Some(&message.conversation_id)
            && self.in_scope(message)
            && !self.deleted.contains(&message.message_client_id)
            && !self
                .cleared_through
                .is_some_and(|time| message.create_time <= time)
    }

    fn make_row(&self, message: Message) -> ChatMessage {
        let mut row = ChatMessage::from_owned(message);
        if self.recalled.contains(&row.id) {
            row.source = recalls::placeholder(&row.source);
            row.recalled = true;
            row.attachment = None;
            row.text = "[消息已撤回]".into();
        }
        row.peer_read = row.is_self
            && self
                .peer_read_through
                .is_some_and(|time| row.timestamp <= time);
        row
    }

    fn sort_rows(&mut self) {
        self.rows
            .sort_unstable_by(|a, b| (a.timestamp, &a.id).cmp(&(b.timestamp, &b.id)));
        self.refresh_indices(0);
    }

    /// Report only newly inserted incoming messages for the selected chat.
    /// Duplicate deliveries and tombstones must not trigger a new-message hint.
    pub fn apply_messages(&mut self, messages: Vec<Message>) -> bool {
        let mut reorder = false;
        let mut incoming = false;
        for message in messages {
            self.topics.observe(&message);
            if !self.accepts(&message) {
                continue;
            }
            let mut row = self.make_row(message);
            if let Some(&index) = self.row_indices.get(&row.id) {
                let existing = &mut self.rows[index];
                // A delayed send event must not downgrade a confirmed delivery.
                if existing.source.sending_state == Some(nim::MessageSendingState::Succeeded)
                    && existing.send_failure().is_none()
                    && (row.source.sending_state == Some(nim::MessageSendingState::Sending)
                        || row.send_failure().is_some())
                {
                    continue;
                }
                reorder |= row.timestamp != existing.timestamp;
                row.pinned = existing.pinned;
                row.quick_comments = std::mem::take(&mut existing.quick_comments);
                row.peer_read |= existing.peer_read;
                row.team_receipt = existing.team_receipt.take();
                row.source.message_status.read_receipt_sent |=
                    existing.source.message_status.read_receipt_sent;
                *existing = row;
            } else {
                incoming |= !row.is_self && !row.recalled;
                reorder |= self.append_row(row);
            }
        }
        if reorder {
            self.sort_rows();
        }
        incoming
    }

    pub fn mark_peer_read(&mut self, time: u64) {
        self.peer_read_through = Some(self.peer_read_through.unwrap_or(0).max(time));
        for row in &mut self.rows {
            if row.is_self && row.timestamp <= time {
                row.peer_read = true;
            }
        }
    }

    pub fn clear_through(&mut self, chat: &str, time: u64) {
        self.search.clear_through(chat, time);
        self.recent_recalls
            .retain(|(c, _), r| c != chat || r.placeholder.create_time > time);
        self.cancelled_files
            .retain(|_, (k, m, _)| k.chat != chat || m.create_time > time);
        for (_, draft) in self.drafts.iter_mut().filter(|(k, _)| k.chat == chat) {
            draft.clear_through(time);
        }
        if self.selected() != Some(chat) {
            return;
        }
        self.composer.clear_through(time);
        self.cleared_through = Some(self.cleared_through.unwrap_or(0).max(time));
        self.drain_prefix(self.rows.partition_point(|m| m.timestamp <= time));
        if self.has_newer() && self.rows().is_empty() {
            self.return_to_recent();
        }
        if let Some(ids) = &mut self.selection {
            ids.retain(|id| self.row_indices.contains_key(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(id: &str) -> Message {
        Message {
            conversation_id: "a".into(),
            message_client_id: id.into(),
            is_self: true,
            create_time: 42,
            message_type: nim::MessageType::Text,
            text: "原文".into(),
            ..Default::default()
        }
    }

    #[test]
    fn recall_is_scoped_to_the_author_chat_and_time_window() {
        let mut s = MessageStore::default();
        s.select("a".into());
        s.apply_messages(vec![Message {
            text: "可恢复".into(),
            ..sample("mine")
        }]);
        s.mark_message_recalled("a", "mine");
        s.select("b".into());
        assert!(!s.can_reedit("mine"));
        s.select("a".into());
        s.set_draft("草稿".into());
        assert!(!s.reedit_recalled("mine"));
        assert_eq!(s.draft(), "草稿");
        s.set_draft(String::new());
        assert!(s.reedit_recalled("mine"));
        assert_eq!(s.draft(), "可恢复");
        s.recent_recalls.values_mut().next().unwrap().at -= std::time::Duration::from_secs(121);
        s.expire_recalls();
        assert!(!s.can_reedit("mine"));
        assert!(s.recent_recalls.values().all(|r| r.editable.is_none()));
        s.select("b".into());
        s.select("a".into());
        let row = s.get("mine").unwrap();
        assert!(row.recalled && row.source.text.is_empty() && !s.can_reedit("mine"));
    }
    #[test]
    fn message_indices_survive_reordering_replay_deletion_and_chat_switches() {
        let mut m = MessageStore::default();
        m.select("a".into());
        let row = |id, create_time| Message {
            create_time,
            ..sample(id)
        };
        m.accept_history(m.revision(), vec![row("2", 2), row("1", 1), row("2", 10)]);
        assert_eq!(m.visible_index("1"), Some(0));
        assert_eq!(m.get("2").unwrap().timestamp, 2);
        m.apply_messages(vec![row("4", 4), row("3", 3), row("1", 5), row("4", 4)]);
        assert_eq!(m.rows().len(), 4);
        assert_eq!(m.visible_index("1"), Some(3));
        m.delete("a", "3");
        assert_eq!(m.visible_index("4"), Some(1));
        m.clear_through("a", 2);
        assert!(m.get("2").is_none() && m.get("3").is_none());
        assert_eq!(m.get("4").unwrap().timestamp, 4);
        assert_eq!(m.visible_index("1"), Some(1));
        m.select("b".into());
        assert!(m.row_indices.is_empty());
        m.select("a".into());
        m.accept_history(m.revision(), vec![row("2", 2)]);
        assert_eq!(m.visible_index("2"), Some(0));
        m.delete_conversations(&["a".into()]);
        assert!(m.get("2").is_none());
    }

    #[test]
    fn concurrent_sends_are_scoped_and_failures_do_not_overwrite_new_text() {
        let mut m = MessageStore::default();
        m.select("a".into());
        m.apply_messages(vec![sample("1")]);
        m.set_draft("原草稿".into());
        assert!(m.edit("1"));
        m.set_draft("编辑".into());
        let a = m.begin_send().unwrap();
        assert!(m.begin_send().is_none());
        m.select("b".into());
        m.set_draft("另一个会话".into());
        let b = m.begin_send().unwrap();
        m.set_draft("新草稿".into());
        assert!(!m.finish_send(a, None));
        assert!(m.finish_send(b, None));
        assert_eq!(m.draft(), "新草稿");
        m.select("a".into());
        assert_eq!(m.draft(), "编辑");
        m.cancel_composition();
        assert_eq!(m.draft(), "原草稿");
        let stale = m.begin_send().unwrap();
        m.delete_conversations(&["a".into()]);
        m.select("a".into());
        m.set_draft("重新打开".into());
        let latest = m.begin_send().unwrap();
        assert!(!m.finish_send(stale, None));
        assert!(m.finish_send(latest, None));
        assert_eq!(m.draft(), "重新打开");
    }

    #[test]
    fn live_changes_win_over_history_and_edits_preserve_reactions() {
        let mut m = MessageStore::default();
        m.select("a".into());
        m.mark_peer_read(42);
        m.mark_message_recalled("a", "1");
        m.delete("a", "2");
        m.accept_history(m.revision(), vec![sample("1"), sample("2"), sample("3")]);
        assert!(m.get("1").unwrap().recalled);
        assert!(m.get("2").is_none());
        m.set_comment("a", "3", "bob".into(), 0, true);
        m.set_comment("a", "3", "me".into(), 0, true);
        m.set_comment("a", "3", "me".into(), 0, false);
        m.set_pin("a", "3", true);
        m.set_pin("b", "3", false);
        m.apply_messages(vec![
            sample("2"),
            Message {
                text: "编辑".into(),
                ..sample("3")
            },
        ]);
        let row = m.get("3").unwrap();
        assert!(row.peer_read && row.pinned);
        assert_eq!(row.quick_comments, HashSet::from([("bob".into(), 0)]));
        assert_eq!(m.rows.len(), 2);
    }

    #[test]
    fn deleted_or_recalled_messages_do_not_reappear_in_global_search() {
        let mut m = MessageStore::default();
        let query = m.begin_search("原文", true).unwrap();
        m.delete("a", "1");
        m.mark_message_recalled("a", "2");
        m.clear_through("b", 42);
        m.finish_search(
            query,
            Ok((
                vec![
                    sample("1"),
                    sample("2"),
                    sample("3"),
                    Message {
                        conversation_id: "b".into(),
                        ..sample("4")
                    },
                ],
                String::new(),
            )),
        );
        assert_eq!(m.search_results().len(), 1);
        assert_eq!(m.search_results()[0].id, "3");
    }

    #[test]
    fn latest_search_wins_across_chat_and_global_search() {
        let mut m = MessageStore::default();
        m.select("a".into());
        let old = m.begin_search("a", false).unwrap();
        let current = m.begin_search("a", true).unwrap();
        m.finish_search(current, Ok((vec![sample("2")], String::new())));
        m.finish_search(old, Ok((vec![sample("1")], String::new())));
        assert_eq!(m.search_results()[0].id, "2");
        let stale = m.begin_search("a", false).unwrap();
        m.clear_search();
        m.finish_search(stale, Ok((vec![sample("1")], String::new())));
        assert!(m.search_results().is_empty() && m.search_status().is_none());
    }
}
