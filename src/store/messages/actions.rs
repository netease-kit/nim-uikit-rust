use super::*;
pub(super) fn message_refer(message: &Message) -> nim::MessageRefer {
    nim::MessageRefer {
        sender_id: message.sender_id.clone(),
        receiver_id: message.receiver_id.clone(),
        message_client_id: message.message_client_id.clone(),
        message_server_id: message.message_server_id.clone(),
        conversation_type: message.conversation_type,
        conversation_id: message.conversation_id.clone(),
        create_time: message.create_time,
    }
}

#[derive(Clone, Copy)]
pub enum MessageAction {
    Pin(bool),
    React { index: u32, add: bool },
    Read,
    Delete,
    Revoke,
}

pub struct ActionRequest {
    source: Message,
    action: MessageAction,
    operator: String,
}

impl ActionRequest {
    pub async fn execute(&self) -> nim::Result<()> {
        let service = Client::message_service()?;
        let source = &self.source;
        match self.action {
            MessageAction::Pin(true) => service.pin_message(source, None).await,
            MessageAction::Pin(false) => service.unpin_message(&message_refer(source), None).await,
            MessageAction::React { index, add: true } => {
                service
                    .add_quick_comment(
                        source,
                        u64::from(index),
                        None,
                        &nim::MessageQuickCommentPushConfig {
                            need_push: false,
                            need_badge: false,
                            ..Default::default()
                        },
                    )
                    .await
            }
            MessageAction::React { index, add: false } => {
                service
                    .remove_quick_comment(&message_refer(source), index, None)
                    .await
            }
            MessageAction::Read => match source.conversation_type {
                nim::ConversationType::Team | nim::ConversationType::SuperTeam => {
                    service
                        .send_team_message_receipts(std::slice::from_ref(source))
                        .await
                }
                _ => service.send_p2p_message_receipt(source).await,
            },
            MessageAction::Revoke => service.revoke_message(source, &Default::default()).await,
            MessageAction::Delete => service.delete_message(source, None, false).await,
        }
    }
}

pub struct InteractionRequest {
    chat: String,
    revision: u64,
    version: u64,
    sources: Vec<Message>,
}

pub struct Interactions {
    pinned: Option<HashSet<String>>,
    comments: HashMap<String, HashSet<(String, u64)>>,
    read: HashSet<String>,
    team: Vec<nim::TeamMessageReadReceipt>,
}

impl InteractionRequest {
    pub fn is_current(&self, store: &MessageStore) -> bool {
        self.revision == store.revision
    }
    pub async fn load(&self) -> nim::Result<Interactions> {
        let service = Client::message_service()?;
        // A failed reaction query shouldn't erase pins or prevent read receipts.
        let pinned = service
            .get_pinned_message_list(&self.chat)
            .await
            .ok()
            .map(|pins| {
                pins.into_iter()
                    .map(|p| p.message_refer.message_client_id)
                    .collect()
            });
        // Only a successful batch can clear existing comments. A missing key in
        // a successful response means the corresponding message has no reactions.
        let mut comments = HashMap::new();
        for batch in self.sources.chunks(50) {
            if let Ok(mut found) = service.get_quick_comment_list(batch).await {
                for message in batch {
                    let id = &message.message_client_id;
                    let reactions = found
                        .remove(id)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|c| (c.operator_id, c.index))
                        .collect();
                    comments.insert(id.clone(), reactions);
                }
            }
        }
        let mut team = Vec::new();
        let mine: Vec<_> = self
            .sources
            .iter()
            .filter(|m| {
                m.is_self
                    && m.conversation_type == nim::ConversationType::Team
                    && m.message_config.read_receipt_enabled
            })
            .cloned()
            .collect();
        for batch in mine.chunks(50) {
            if let Ok(found) = service.get_team_message_receipts(batch).await {
                team.extend(found)
            }
        }
        let read = self
            .sources
            .iter()
            .filter(|m| {
                m.is_self
                    && m.conversation_type == nim::ConversationType::P2P
                    && service.is_peer_read(m).unwrap_or(false)
            })
            .map(|m| m.message_client_id.clone())
            .collect();
        Ok(Interactions {
            pinned,
            comments,
            read,
            team,
        })
    }
}

#[derive(Default)]
pub struct Reaction {
    pub count: usize,
    pub mine: bool,
}

impl ChatMessage {
    pub fn reactions(&self, account: &str) -> std::collections::BTreeMap<u64, Reaction> {
        let mut summaries = std::collections::BTreeMap::<u64, Reaction>::new();
        for (who, index) in &self.quick_comments {
            let summary = summaries.entry(*index).or_default();
            summary.count += 1;
            summary.mine |= who == account;
        }
        summaries
    }
}

impl MessageStore {
    pub fn interactions(&mut self) -> Option<InteractionRequest> {
        let pending = std::mem::take(&mut self.pending_interactions);
        let sources: Vec<_> = self
            .rows
            .iter()
            .filter(|row| !row.recalled && pending.contains(&row.id))
            .map(|row| row.source.clone())
            .collect();
        if sources.is_empty() {
            return None;
        }
        Some(InteractionRequest {
            chat: self.selected.clone()?,
            revision: self.revision,
            version: self.interaction_revision,
            sources,
        })
    }

    pub fn accept_interactions(
        &mut self,
        request: InteractionRequest,
        mut snapshot: Interactions,
    ) -> bool {
        if request.revision != self.revision {
            return false;
        }
        for receipt in snapshot.team {
            self.update_team_receipt(receipt);
        }
        let current = request.version == self.interaction_revision;
        for source in request.sources {
            if !current || !snapshot.comments.contains_key(&source.message_client_id) {
                self.pending_interactions.insert(source.message_client_id);
            }
        }
        for message in &mut self.rows {
            message.peer_read |= snapshot.read.contains(&message.id);
            if !current || message.recalled {
                continue;
            }
            if let Some(pins) = &snapshot.pinned {
                message.pinned = pins.contains(&message.id);
            }
            if let Some(comments) = snapshot.comments.remove(&message.id) {
                message.quick_comments = comments;
            }
        }
        current
    }

    pub fn reacting(&self, id: &str, index: u32) -> bool {
        self.pending_reactions.iter().any(|(chat, target, emoji)| {
            self.selected() == Some(chat.as_str()) && target == id && *emoji == index
        })
    }

    pub fn action(
        &mut self,
        id: &str,
        action: MessageAction,
        operator: &str,
    ) -> Option<ActionRequest> {
        let row = self.get(id)?;
        if self.retry_pending(id)
            || ((row.recalled
                || row.send_failure().is_some()
                || row.source.sending_state == Some(nim::MessageSendingState::Sending))
                && !matches!(action, MessageAction::Delete))
            || (!row.is_self && matches!(action, MessageAction::Revoke))
            || (row.is_self && matches!(action, MessageAction::Read))
        {
            return None;
        }
        let source = row.source.clone();
        if let MessageAction::React { index, .. } = action
            && (!row.selectable()
                || source.sending_state == Some(nim::MessageSendingState::Failed)
                || !self.pending_reactions.insert((
                    source.conversation_id.clone(),
                    id.into(),
                    index,
                )))
        {
            return None;
        }
        Some(ActionRequest {
            source,
            action,
            operator: operator.into(),
        })
    }

    pub fn finish_action(&mut self, request: ActionRequest, success: bool) {
        let id = &request.source.message_client_id;
        let chat = &request.source.conversation_id;
        if let MessageAction::React { index, .. } = request.action {
            self.pending_reactions
                .remove(&(chat.clone(), id.clone(), index));
        }
        if !success {
            return;
        }
        match request.action {
            MessageAction::Pin(on) => self.set_pin(chat, id, on),
            MessageAction::React { index, add } => {
                self.set_comment(chat, id, request.operator, u64::from(index), add)
            }
            MessageAction::Read => {
                if self.selected() == Some(chat)
                    && let Some(m) = self.rows.iter_mut().find(|m| &m.id == id)
                {
                    m.source.message_status.read_receipt_sent = true;
                }
            }
            MessageAction::Delete => self.delete(chat, id),
            MessageAction::Revoke => self.confirm_recall(request.source),
        }
    }

    pub fn set_pin(&mut self, chat: &str, id: &str, on: bool) {
        if self.selected() != Some(chat) {
            return;
        }
        self.interaction_revision += 1;
        if let Some(m) = self.rows.iter_mut().find(|m| m.id == id) {
            m.pinned = on;
        }
    }

    pub fn set_comment(&mut self, chat: &str, id: &str, operator: String, index: u64, on: bool) {
        if self.selected() != Some(chat) {
            return;
        }
        self.interaction_revision += 1;
        if let Some(m) = self.rows.iter_mut().find(|m| m.id == id) {
            if on {
                m.quick_comments.insert((operator, index));
            } else {
                m.quick_comments.remove(&(operator, index));
            }
        }
    }
}

impl MessageStore {
    pub async fn download(
        attachment: nim::MessageAttachment,
        id: String,
        path: String,
    ) -> nim::Result<String> {
        Client::storage_service()?
            .download_attachment(
                &nim::DownloadMessageAttachmentParams {
                    attachment: Some(attachment),
                    r#type: nim::DownloadAttachmentType::Source,
                    message_client_id: Some(id),
                    save_as: Some(path),
                    ..Default::default()
                },
                None,
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reactions_deduplicate_events_and_unlock_after_errors() {
        let mut store = MessageStore::default();
        store.select("a".into());
        store.apply_messages(vec![Message {
            conversation_id: "a".into(),
            message_client_id: "1".into(),
            message_type: nim::MessageType::Text,
            ..Default::default()
        }]);
        let add = MessageAction::React {
            index: 45,
            add: true,
        };
        let first = store.action("1", add, "me").unwrap();
        assert!(store.action("1", add, "me").is_none());
        store.finish_action(first, false);
        assert!(!store.reacting("1", 45));
        let second = store.action("1", add, "me").unwrap();
        store.set_comment("a", "1", "me".into(), 45, true);
        store.set_comment("a", "1", "bob".into(), 45, true);
        store.set_comment("a", "1", "bob".into(), 18, true);
        store.finish_action(second, true);
        let reactions = store.get("1").unwrap().reactions("me");
        assert!(reactions[&45].mine && reactions[&45].count == 2);
        assert!(!reactions[&18].mine && reactions[&18].count == 1);
        let remove = store
            .action(
                "1",
                MessageAction::React {
                    index: 45,
                    add: false,
                },
                "me",
            )
            .unwrap();
        store.finish_action(remove, true);
        let after = store.get("1").unwrap().reactions("me");
        assert!(!after[&45].mine && after[&45].count == 1);
    }
    #[test]
    fn interactions_query_only_unresolved_messages_and_keep_live_changes() {
        let mut store = MessageStore::default();
        store.select("a".into());
        let row = |id: &str| Message {
            conversation_id: "a".into(),
            message_client_id: id.into(),
            ..Default::default()
        };
        store.accept_history(store.revision(), vec![row("1"), row("2")]);
        let request = store.interactions().unwrap();
        assert_eq!(request.sources.len(), 2);
        assert!(store.interactions().is_none());
        store.set_comment("a", "2", "bob".into(), 0, true);
        let response = || Interactions {
            pinned: None,
            comments: HashMap::from([("1".to_owned(), HashSet::new())]),
            read: HashSet::new(),
            team: vec![],
        };
        assert!(!store.accept_interactions(request, response()));
        let refreshed = store.interactions().unwrap();
        assert!(store.accept_interactions(refreshed, response()));
        assert_eq!(store.get("2").unwrap().quick_comments.len(), 1);
        store.accept_history(store.revision(), vec![row("1"), row("3")]);
        let next = store.interactions().unwrap();
        assert_eq!(
            next.sources
                .iter()
                .map(|m| m.message_client_id.as_str())
                .collect::<Vec<_>>(),
            ["2", "3"]
        );
    }
}
