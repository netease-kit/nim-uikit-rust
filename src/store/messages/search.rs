use super::*;

#[derive(Default)]
pub(super) struct Search {
    generation: u64,
    keyword: String,
    cloud: bool,
    results: Vec<ChatMessage>,
    status: Option<String>,
    next: Option<SearchRequest>,
    loading: bool,
    // Keep invalidations only for the current query, including global searches
    // that receive notifications for a non-selected conversation.
    pending: Option<Invalidations>,
}

#[derive(Default)]
struct Invalidations {
    messages: HashMap<String, HashSet<String>>,
    cleared: HashMap<String, u64>,
}

#[derive(Clone)]
pub struct SearchRequest {
    cloud: bool,
    token: Option<String>,
    generation: u64,
    keyword: String,
    conversation: Option<String>,
}

impl SearchRequest {
    pub async fn execute(&self) -> nim::Result<(Vec<Message>, String)> {
        let service = Client::message_service()?;
        let params = nim::MessageSearchExParams {
            conversation_id: self.conversation.clone(),
            keyword_list: Some(vec![self.keyword.clone()]),
            // The native index also includes file names and attachment descriptions.
            message_types: None,
            strategy: if self.cloud {
                nim::SearchStrategy::FTS
            } else {
                nim::SearchStrategy::SQLLike
            },
            limit: 100,
            page_token: self.token.clone(),
            total_count: false,
            ..Default::default()
        };
        let result = if self.cloud {
            service.search_cloud_messages_ex(&params).await?
        } else {
            service.search_local_messages(&params).await?
        };
        let mut messages: Vec<_> = result
            .items
            .into_iter()
            .flat_map(|item| item.messages)
            .collect();
        messages.sort_by_key(|m| std::cmp::Reverse(m.create_time));
        // Native SQLLike may supply a cursor even for the final partial page.
        let token = if messages.is_empty()
            || (self.conversation.is_some() && !self.cloud && messages.len() < 100)
        {
            String::new()
        } else {
            result.next_page_token
        };
        Ok((messages, token))
    }
}

impl Search {
    pub(super) fn remove(&mut self, chat: &str, id: &str) {
        if let Some(changes) = &mut self.pending {
            changes
                .messages
                .entry(chat.into())
                .or_default()
                .insert(id.into());
        }
        self.results
            .retain(|m| m.id != id || m.source.conversation_id != chat);
    }

    pub(super) fn clear_through(&mut self, chat: &str, time: u64) {
        if let Some(changes) = &mut self.pending {
            let through = changes.cleared.entry(chat.into()).or_default();
            *through = (*through).max(time);
        }
        self.results
            .retain(|m| m.source.conversation_id != chat || m.timestamp > time);
    }

    pub(super) fn delete_conversations(&mut self, ids: &[String]) {
        for id in ids {
            self.clear_through(id, u64::MAX);
        }
    }
}

impl MessageStore {
    pub fn search_keyword(&self) -> &str {
        &self.search.keyword
    }
    pub fn search_end(&self) -> Option<&'static str> {
        (!self.search.loading
            && self.search.next.is_none()
            && self.search.status.is_none()
            && !self.search.results.is_empty())
        .then_some(if self.search.cloud {
            "没有更多数据了"
        } else {
            "没有更多了"
        })
    }
    pub fn search_results(&self) -> &[ChatMessage] {
        &self.search.results
    }
    pub fn search_status(&self) -> Option<&str> {
        self.search.status.as_deref()
    }

    pub fn clear_search(&mut self) {
        self.search.generation += 1;
        self.search.results.clear();
        self.search.keyword.clear();
        self.search.status = None;
        self.search.pending = None;
        self.search.loading = false;
        self.search.next = None;
    }

    pub fn begin_search(&mut self, keyword: &str, global: bool) -> Option<SearchRequest> {
        self.begin_search_in(keyword, global, false)
    }
    pub(in crate::store) fn begin_search_in(
        &mut self,
        keyword: &str,
        global: bool,
        cloud: bool,
    ) -> Option<SearchRequest> {
        self.clear_search();
        let keyword = keyword.trim();
        if keyword.is_empty() {
            return None;
        }
        let conversation = if global {
            None
        } else {
            Some(self.selected.clone()?)
        };
        self.search.keyword = keyword.to_owned();
        self.search.cloud = cloud;
        self.search.status = Some("正在搜索…".into());
        self.search.pending = Some(Invalidations::default());
        self.search.loading = true;
        Some(SearchRequest {
            cloud,
            token: None,
            generation: self.search.generation,
            keyword: keyword.into(),
            conversation,
        })
    }

    pub fn has_next_page(&self) -> bool {
        self.search.next.is_some() && !self.search.loading
    }
    pub fn next_search_page(&mut self) -> Option<SearchRequest> {
        if !self.has_next_page() {
            return None;
        }
        self.search.loading = true;
        self.search.status = Some("加载中…".into());
        self.search.next.clone()
    }
    pub fn finish_search(
        &mut self,
        request: SearchRequest,
        result: nim::Result<(Vec<Message>, String)>,
    ) {
        if self.search.generation != request.generation || !self.search.loading {
            return;
        }
        self.search.loading = false;
        let Some(changes) = &self.search.pending else {
            return;
        };
        match result {
            Ok((messages, token)) => {
                let mut seen: HashSet<_> = self
                    .search
                    .results
                    .iter()
                    .map(|row| (row.source.conversation_id.clone(), row.id.clone()))
                    .collect();
                for m in messages {
                    let chat = &m.conversation_id;
                    let id = &m.message_client_id;
                    if m.is_deleted
                        || id.is_empty()
                        || changes
                            .messages
                            .get(chat)
                            .is_some_and(|ids| ids.contains(id))
                        || changes
                            .cleared
                            .get(chat)
                            .is_some_and(|time| m.create_time <= *time)
                        || request
                            .conversation
                            .as_ref()
                            .is_some_and(|expected| expected != chat)
                        || (self.selected() == Some(chat)
                            && (self.deleted.contains(id)
                                || self.recalled.contains(id)
                                || self.cleared_through.is_some_and(|t| m.create_time <= t)))
                        || !seen.insert((chat.clone(), id.clone()))
                    {
                        continue;
                    }
                    self.search.results.push(ChatMessage::from_sdk(&m));
                }
                self.search.next = (!token.is_empty() && request.token.as_ref() != Some(&token))
                    .then_some(SearchRequest {
                        token: Some(token),
                        ..request
                    });
                self.search.status = self
                    .search
                    .results
                    .is_empty()
                    .then(|| "暂无搜索结果".into());
                if self.search.next.is_none() {
                    self.search.pending = None;
                }
            }
            Err(error) => self.search.status = Some(format!("搜索失败：{error}")),
        }
    }

    pub async fn surrounding_history(anchor: Message, cloud: bool) -> nim::Result<Vec<Message>> {
        let service = Client::message_service()?;
        let mut rows = Vec::new();
        for direction in [nim::QueryDirection::Desc, nim::QueryDirection::Asc] {
            rows.extend(
                service
                    .get_message_list(&nim::MessageListOption {
                        conversation_id: anchor.conversation_id.clone(),
                        anchor_message: Some(anchor.clone()),
                        limit: 50,
                        direction,
                        only_query_local: !cloud,
                        ..Default::default()
                    })
                    .await?,
            );
        }
        rows.push(anchor);
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_deduplicate_and_respect_intervening_removals() {
        let mut store = MessageStore::default();
        store.select("a".into());
        let msg = |id: &str| Message {
            conversation_id: "a".into(),
            message_client_id: id.into(),
            ..Default::default()
        };
        let first = store.begin_search("关键字", false).unwrap();
        store.finish_search(first, Ok((vec![msg("1"), msg("2")], "next".into())));
        store.delete("a", "1");
        let next = store.next_search_page().unwrap();
        assert_eq!(next.token.as_deref(), Some("next"));
        assert!(store.next_search_page().is_none());
        store.mark_message_recalled("a", "3");
        store.finish_search(
            next,
            Ok((vec![msg("1"), msg("2"), msg("3"), msg("4")], "next".into())),
        );
        assert!(!store.has_next_page());
        assert_eq!(
            store
                .search_results()
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["2", "4"]
        );
    }
}
