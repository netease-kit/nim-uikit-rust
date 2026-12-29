//! Sender progress and receiver acknowledgements are independent of the
//! conversation unread badge. The SDK accepts up to 50 team messages per call.
use super::*;
use nim::{
    ConversationType, MessageSendingState, MessageType, TeamMessageReadReceipt,
    TeamMessageReadReceiptDetail,
};

pub(in crate::store) fn send_params() -> nim::SendMessageParams {
    let mut params = nim::SendMessageParams::default();
    params.message_config.read_receipt_enabled = true;
    params
}

pub struct ReadBatch {
    chat: String,
    team: bool,
    sources: Vec<Message>,
}
impl ReadBatch {
    pub async fn send(&self) -> nim::Result<()> {
        let service = Client::message_service()?;
        if self.team {
            service.send_team_message_receipts(&self.sources).await
        } else {
            service.send_p2p_message_receipt(&self.sources[0]).await
        }
    }
}

pub struct ReceiptRequest {
    revision: u64,
    sequence: u64,
    source: Message,
}
impl ReceiptRequest {
    pub async fn load(&self) -> nim::Result<TeamMessageReadReceiptDetail> {
        Client::message_service()?
            .get_team_message_receipt_detail(&self.source, &Default::default())
            .await
    }
}

pub enum ReceiptState {
    Loading,
    Failed,
    Loaded(Box<TeamMessageReadReceiptDetail>),
}

#[derive(Default)]
pub(super) struct Receipts {
    pending: HashSet<(String, String)>,
    sequence: u64,
    detail: Option<(String, ReceiptState)>,
}

impl ChatMessage {
    pub fn shows_receipt(&self) -> bool {
        self.is_self
            && !self.recalled
            && self.send_failure().is_none()
            && self.source.sending_state == Some(MessageSendingState::Succeeded)
            && !matches!(
                self.source.message_type,
                MessageType::Notification | MessageType::Call
            )
            && (self.source.message_type != MessageType::Custom
                || crate::store::MergeCard::from_message(&self.source).is_some())
            && matches!(
                self.source.conversation_type,
                ConversationType::P2P | ConversationType::Team
            )
    }
}

impl MessageStore {
    pub fn begin_read_receipts(&mut self) -> Vec<ReadBatch> {
        self.begin_filtered_receipts(|_| true)
    }
    pub fn begin_filtered_receipts(
        &mut self,
        include: impl Fn(&Message) -> bool,
    ) -> Vec<ReadBatch> {
        let Some(chat) = self.selected() else {
            return vec![];
        };
        let Some((kind, _)) = crate::model::parse_conversation_id(chat) else {
            return vec![];
        };
        if self.topic_mode() || !matches!(kind, ConversationType::Team | ConversationType::P2P) {
            return vec![];
        }
        let team = kind == ConversationType::Team;
        let mut batches = vec![];
        let mut batch = Vec::new();
        for row in self.rows().iter().rev() {
            let m = &row.source;
            if row.recalled
                || !include(m)
                || row.is_self
                || row.id.is_empty()
                || m.conversation_type != kind
                || matches!(
                    m.message_type,
                    MessageType::Notification | MessageType::Call
                )
                || (team && !m.message_config.read_receipt_enabled)
            {
                continue;
            }
            if m.message_status.read_receipt_sent
                || self
                    .receipts
                    .pending
                    .contains(&(chat.into(), row.id.clone()))
            {
                if !team {
                    break;
                }
                continue;
            }
            batch.push(m.clone());
            if !team {
                break;
            }
            if batch.len() == 50 {
                batches.push(ReadBatch {
                    chat: chat.into(),
                    team,
                    sources: std::mem::take(&mut batch),
                });
            }
        }
        if !batch.is_empty() {
            batches.push(ReadBatch {
                chat: chat.into(),
                team,
                sources: batch,
            });
        }
        for batch in &batches {
            for m in &batch.sources {
                self.receipts
                    .pending
                    .insert((batch.chat.clone(), m.message_client_id.clone()));
            }
        }
        batches
    }
    pub fn finish_read_receipts(&mut self, batch: ReadBatch, ok: bool) {
        let mut ids = HashSet::new();
        for m in batch.sources {
            self.receipts
                .pending
                .remove(&(batch.chat.clone(), m.message_client_id.clone()));
            ids.insert(m.message_client_id);
        }
        if ok && self.selected() == Some(&batch.chat) {
            for row in &mut self.rows {
                if ids.contains(&row.id) {
                    row.source.message_status.read_receipt_sent = true;
                }
            }
        }
    }
    pub fn update_team_receipt(&mut self, receipt: TeamMessageReadReceipt) {
        if self.selected() != Some(&receipt.conversation_id) {
            return;
        }
        let Some(row) = self
            .rows
            .iter_mut()
            .find(|r| r.id == receipt.message_client_id)
        else {
            return;
        };
        if !row.shows_receipt()
            || row.source.conversation_type != ConversationType::Team
            || (!receipt.message_server_id.is_empty()
                && receipt.message_server_id != row.source.message_server_id)
        {
            return;
        }
        // A delayed history query must not roll back a newer live read.
        if row
            .team_receipt
            .as_ref()
            .is_some_and(|r| r.read_count > receipt.read_count)
        {
            return;
        }
        row.team_receipt = Some(receipt);
    }
    pub fn begin_receipt_detail(&mut self, id: &str) -> Option<ReceiptRequest> {
        let row = self.get(id)?;
        if !row.shows_receipt() || row.source.conversation_type != ConversationType::Team {
            return None;
        }
        let source = row.source.clone();
        self.receipts.sequence += 1;
        self.receipts.detail = Some((id.to_owned(), ReceiptState::Loading));
        Some(ReceiptRequest {
            revision: self.revision,
            sequence: self.receipts.sequence,
            source,
        })
    }
    pub fn receipt_detail(&self, id: &str) -> Option<&ReceiptState> {
        let (key, state) = self.receipts.detail.as_ref()?;
        (key == id && self.get(id).is_some_and(|m| m.shows_receipt())).then_some(state)
    }
    pub fn close_receipt_detail(&mut self) {
        self.receipts.detail = None;
    }
    pub fn finish_receipt_detail(
        &mut self,
        request: ReceiptRequest,
        result: Option<TeamMessageReadReceiptDetail>,
    ) {
        let id = request.source.message_client_id;
        if request.revision != self.revision
            || request.sequence != self.receipts.sequence
            || self.receipt_detail(&id).is_none()
        {
            return;
        }
        let result = result.filter(|detail| {
            let r = &detail.read_receipt;
            r.conversation_id == request.source.conversation_id
                && r.message_client_id == id
                && (r.message_server_id.is_empty()
                    || r.message_server_id == request.source.message_server_id)
                && self
                    .get(&id)
                    .and_then(|m| m.team_receipt.as_ref())
                    .is_none_or(|prev| prev.read_count <= r.read_count)
        });
        let state = if let Some(detail) = result {
            self.update_team_receipt(detail.read_receipt.clone());
            ReceiptState::Loaded(Box::new(detail))
        } else {
            ReceiptState::Failed
        };
        self.receipts.detail = Some((id, state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn incoming(chat: &str, kind: ConversationType, i: u64) -> Message {
        Message {
            conversation_id: chat.into(),
            message_client_id: i.to_string(),
            create_time: i,
            sender_id: "alice".into(),
            conversation_type: kind,
            message_config: send_params().message_config,
            ..Default::default()
        }
    }
    #[test]
    fn acknowledge_once_in_batches_retry_only_failed_and_send_latest_direct() {
        let mut s = MessageStore::default();
        let chat = "me|2|team";
        s.select(chat.into());
        s.apply_messages(
            (1..=103)
                .map(|i| incoming(chat, ConversationType::Team, i))
                .collect(),
        );
        s.mark_message_recalled(chat, "1");
        s.delete(chat, "2");
        let mut batches = s.begin_read_receipts();
        assert_eq!(
            batches.iter().map(|b| b.sources.len()).collect::<Vec<_>>(),
            [50, 50, 1]
        );
        assert!(s.begin_read_receipts().is_empty());
        s.finish_read_receipts(batches.pop().unwrap(), false);
        for batch in batches {
            s.finish_read_receipts(batch, true);
        }
        let mut retry = s.begin_read_receipts();
        assert_eq!(retry.len(), 1);
        assert_eq!(retry[0].sources[0].message_client_id, "3");
        s.finish_read_receipts(retry.pop().unwrap(), true);
        s.apply_messages(vec![incoming(chat, ConversationType::Team, 100)]);
        assert!(s.begin_read_receipts().is_empty());
        let chat = "me|1|alice";
        s.select(chat.into());
        s.apply_messages(
            (1..=4)
                .map(|i| incoming(chat, ConversationType::P2P, i))
                .collect(),
        );
        let mut batches = s.begin_read_receipts();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].sources.len(), 1);
        assert_eq!(batches[0].sources[0].create_time, 4);
        s.finish_read_receipts(batches.pop().unwrap(), true);
        assert!(s.begin_read_receipts().is_empty());
    }
}
