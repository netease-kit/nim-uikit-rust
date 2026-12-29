//! The view shows one contiguous range. When a search jumps outside the
//! loaded page, keep the recent tail (including live updates) behind a gap.
//! A forward query bridges the gap, or "back to bottom" restores the tail.
use super::*;
use nim::QueryDirection::{self, Asc, Desc};

const PAGE_SIZE: u32 = 100;
type Key = (u64, String);

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Edge {
    #[default]
    Initial,
    Ready,
    Loading,
    End,
}

#[derive(Default)]
pub(super) struct Paging {
    generation: u64,
    older: Edge,
    gap: Option<Gap>,
}

struct Gap {
    through: Key,
    recent: Edge,
    fetching: bool,
}

impl Paging {
    pub(super) fn visible<'a>(&self, rows: &'a [ChatMessage]) -> &'a [ChatMessage] {
        if let Some(gap) = &self.gap {
            let end = rows
                .partition_point(|row| (row.timestamp, &row.id) <= (gap.through.0, &gap.through.1));
            &rows[..end]
        } else {
            rows
        }
    }
}

pub struct HistoryPage {
    revision: u64,
    generation: u64,
    direction: QueryDirection,
    anchor: Message,
}

impl HistoryPage {
    pub async fn load(&self) -> nim::Result<Vec<Message>> {
        MessageStore::fetch_history(
            self.anchor.conversation_id.clone(),
            Some(self.anchor.clone()),
            self.direction,
        )
        .await
    }
}

fn last_key(messages: &[Message]) -> Option<Key> {
    messages
        .iter()
        .map(|m| (m.create_time, &m.message_client_id))
        .max()
        .map(|(time, id)| (time, id.clone()))
}

fn can_anchor(row: &&ChatMessage) -> bool {
    !row.recalled
        && !row.id.is_empty()
        && !matches!(
            row.source.sending_state,
            Some(nim::MessageSendingState::Failed | nim::MessageSendingState::Sending)
        )
}

impl MessageStore {
    pub async fn history(id: String) -> nim::Result<Vec<Message>> {
        Self::fetch_history(id, None, Desc).await
    }

    async fn fetch_history(
        conversation_id: String,
        anchor_message: Option<Message>,
        direction: QueryDirection,
    ) -> nim::Result<Vec<Message>> {
        Client::message_service()?
            .get_message_list(&nim::MessageListOption {
                conversation_id,
                anchor_message,
                limit: PAGE_SIZE,
                reverse: direction == Desc,
                direction,
                ..Default::default()
            })
            .await
    }

    pub fn accept_latest(&mut self, revision: u64, messages: Vec<Message>) {
        if revision != self.revision {
            return;
        }
        let edge = if messages.len() >= PAGE_SIZE as usize {
            Edge::Ready
        } else {
            Edge::End
        };
        if let Some(gap) = &mut self.paging.gap {
            if messages
                .iter()
                .any(|m| (m.create_time, &m.message_client_id) <= (gap.through.0, &gap.through.1))
            {
                self.paging.gap = None;
            } else {
                gap.recent = edge;
            }
        } else if self.paging.older == Edge::Initial {
            self.paging.older = edge;
        }
        self.accept_history(revision, messages);
    }

    pub fn accept_context(
        &mut self,
        revision: u64,
        target: &str,
        mut messages: Vec<Message>,
    ) -> bool {
        if revision != self.revision || self.recalled.contains(target) {
            return false;
        }
        messages.retain(|m| self.accepts(m));
        if !messages
            .iter()
            .any(|m| m.message_client_id == target && !m.is_deleted)
        {
            return false;
        }
        let Some(through) = last_key(&messages) else {
            return false;
        };
        self.return_to_recent();
        self.paging.generation += 1;
        if self
            .rows
            .first()
            .is_none_or(|row| (row.timestamp, &row.id) > (through.0, &through.1))
        {
            self.paging.gap = Some(Gap {
                through,
                recent: if self.paging.older == Edge::Loading {
                    Edge::Ready
                } else {
                    self.paging.older
                },
                fetching: false,
            });
        }
        self.paging.older = Edge::Ready;
        self.accept_history(revision, messages)
    }

    pub fn has_newer(&self) -> bool {
        self.paging.gap.is_some()
    }

    pub fn return_to_recent(&mut self) {
        if self.paging.gap.is_none() {
            return;
        }
        let split = self.rows().len();
        let gap = self.paging.gap.take().unwrap();
        self.paging.generation += 1;
        self.paging.older = gap.recent;
        self.drain_prefix(split);
        self.end_selection();
    }

    pub fn earlier_status(&self) -> Option<&'static str> {
        match self.paging.older {
            Edge::Loading => Some("正在加载..."),
            Edge::End => Some("没有更多了"),
            _ => None,
        }
    }

    pub fn begin_page(&mut self, direction: QueryDirection) -> Option<HistoryPage> {
        let anchor = match direction {
            Desc if self.paging.older == Edge::Ready => {
                let row = self.rows().iter().find(can_anchor)?.source.clone();
                self.paging.older = Edge::Loading;
                row
            }
            Asc if self.paging.gap.as_ref().is_some_and(|gap| !gap.fetching) => {
                let row = self.rows().iter().rev().find(can_anchor)?.source.clone();
                self.paging.gap.as_mut()?.fetching = true;
                row
            }
            _ => return None,
        };
        Some(HistoryPage {
            revision: self.revision,
            generation: self.paging.generation,
            direction,
            anchor,
        })
    }

    pub fn finish_page(
        &mut self,
        request: HistoryPage,
        result: nim::Result<Vec<Message>>,
    ) -> nim::Result<bool> {
        if self.revision != request.revision || self.paging.generation != request.generation {
            return Ok(false);
        }
        let count = self.rows().len();
        match request.direction {
            Desc if self.paging.older == Edge::Loading => {
                self.paging.older = Edge::Ready;
                let messages = result?;
                let full = messages.len() >= PAGE_SIZE as usize;
                self.accept_history(request.revision, messages);
                if !full || self.rows().len() == count {
                    self.paging.older = Edge::End;
                }
            }
            Asc if self.paging.gap.as_ref().is_some_and(|gap| gap.fetching) => {
                let gap = self.paging.gap.as_mut().unwrap();
                gap.fetching = false;
                let messages = result?;
                if messages.len() >= PAGE_SIZE as usize
                    && let Some(key) = last_key(&messages)
                    && key > gap.through
                    && self
                        .rows
                        .get(count)
                        .is_none_or(|row| (row.timestamp, &row.id) > (key.0, &key.1))
                {
                    gap.through = key;
                } else {
                    self.paging.gap = None;
                }
                self.accept_history(request.revision, messages);
            }
            _ => return Ok(false),
        }
        Ok(self.rows().len() != count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(time: u64) -> Message {
        Message {
            conversation_id: "a".into(),
            message_client_id: time.to_string(),
            create_time: time,
            ..Default::default()
        }
    }
    #[test]
    fn pages_are_anchored_deduplicated_and_invalidated_on_navigation() {
        let mut m = MessageStore::default();
        m.select("a".into());
        m.accept_latest(m.revision(), (101..=200).rev().map(row).collect());
        let request = m.begin_page(Desc).unwrap();
        assert_eq!(request.anchor.message_client_id, "101");
        assert!(m.begin_page(Desc).is_none());
        m.delete("a", "20");
        m.apply_messages(vec![row(201)]);
        assert!(
            m.finish_page(request, Ok((2..=101).map(row).collect()))
                .unwrap()
        );
        assert_eq!(m.rows.len(), 199);
        assert_eq!(m.rows.last().unwrap().id, "201");
        let request = m.begin_page(Desc).unwrap();
        assert_eq!(request.anchor.message_client_id, "2");
        m.select("b".into());
        assert!(!m.finish_page(request, Ok(vec![row(1)])).unwrap());
        assert!(m.rows.is_empty());
        m.select("a".into());
        m.accept_latest(m.revision(), vec![row(1)]);
        assert!(m.begin_page(Desc).is_none());
    }

    #[test]
    fn recalled_target_does_not_move_the_current_history_window() {
        let mut store = MessageStore::default();
        store.select("a".into());
        let rev = store.revision();
        store.accept_latest(rev, (101..=200).map(row).collect());
        store.mark_message_recalled("a", "15");
        assert!(!store.accept_context(rev, "15", (1..=30).map(row).collect()));
        assert_eq!(store.rows().first().unwrap().timestamp, 101);
        assert!(!store.has_newer());
    }

    #[test]
    fn search_context_does_not_skip_unloaded_history_or_mix_in_live_messages() {
        let mut store = MessageStore::default();
        store.select("a".into());
        let rev = store.revision();
        store.accept_latest(rev, (401..=500).map(row).collect());
        let stale = store.begin_page(Desc).unwrap();
        store.accept_context(rev, "195", (180..=210).map(row).collect());
        assert!(!store.finish_page(stale, Ok(vec![row(400)])).unwrap());
        store.apply_messages(vec![row(501)]);
        assert_eq!(store.rows().len(), 31);
        assert!(store.get("501").is_some());
        assert_eq!(store.visible_index("501"), None);
        assert_eq!(store.visible_index("195"), Some(15));
        let next = store.begin_page(Asc).unwrap();
        assert_eq!(next.anchor.create_time, 210);
        assert!(store.begin_page(Asc).is_none());
        store.delete("a", "280");
        store
            .finish_page(next, Ok((211..=310).map(row).collect()))
            .unwrap();
        assert_eq!(store.rows().last().unwrap().timestamp, 310);
        let next = store.begin_page(Asc).unwrap();
        store
            .finish_page(next, Ok((311..=410).map(row).collect()))
            .unwrap();
        assert_eq!(store.rows().last().unwrap().timestamp, 501);
        assert_eq!(store.rows().len(), 321);
        assert!(store.begin_page(Asc).is_none());
    }

    #[test]
    fn return_to_latest_discards_only_disjoint_context_and_ignores_pending_pages() {
        let mut store = MessageStore::default();
        store.select("a".into());
        let rev = store.revision();
        store.accept_context(rev, "8", (1..=15).map(row).collect());
        store.accept_latest(rev, (201..=300).map(row).collect());
        let stale = store.begin_page(Asc).unwrap();
        assert_eq!(store.rows().len(), 15);
        store.apply_messages(vec![row(301)]);
        store.return_to_recent();
        assert!(!store.finish_page(stale, Ok(vec![row(16)])).unwrap());
        assert_eq!(store.rows().len(), 101);
        assert_eq!(store.visible_index("301"), Some(100));
        assert!(store.get("8").is_none());
        assert_eq!(store.begin_page(Desc).unwrap().anchor.create_time, 201);
    }
}
