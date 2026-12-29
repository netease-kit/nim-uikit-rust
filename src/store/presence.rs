//! Presence subscriptions are account-scoped. Do not cancel subscriptions
//! created by another device when local contacts change.
use super::RootStore;
use crate::model::parse_conversation_id;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

const WEEK: u32 = 7 * 24 * 3600;

#[derive(Default)]
pub struct PresenceStore {
    online: HashMap<String, (i64, bool)>,
    next: HashMap<String, Instant>,
    pending: HashSet<String>,
}
pub struct Watch(Vec<String>);
impl Watch {
    pub async fn subscribe(&self) -> nim::Result<Vec<String>> {
        nim::Client::subscription_service()?
            .subscribe_user_status(nim::SubscribeUserStatusOption {
                account_ids: self.0.clone(),
                duration: WEEK,
                immediate_sync: true,
            })
            .await
    }
}
impl PresenceStore {
    pub fn online(&self, id: &str) -> bool {
        self.online.get(id).is_some_and(|(_, online)| *online)
    }
    pub fn label(&self, id: &str) -> &'static str {
        if self.online(id) {
            "(在线)"
        } else {
            "(离线)"
        }
    }
    pub fn subscribed(&self, id: &str) -> bool {
        self.next
            .get(id)
            .is_some_and(|t| *t > Instant::now() + Duration::from_secs(60))
    }
    pub(super) fn apply(&mut self, items: Vec<nim::UserStatus>) {
        for item in items {
            let id = item.account_id;
            if id.is_empty()
                || self
                    .online
                    .get(&id)
                    .is_some_and(|(time, _)| item.publish_time < *time)
            {
                continue;
            }
            let online = item
                .server_extension
                .as_deref()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|v| v["online"].as_array().map(|a| !a.is_empty()));
            if online.is_none() && !matches!(item.status_type, 1..=3) {
                continue;
            }
            self.online.insert(
                id,
                (
                    item.publish_time,
                    online.unwrap_or(item.status_type == nim::UserStatusType::Login as u32),
                ),
            );
        }
    }
    pub fn finish(&mut self, watch: Watch, failed: Option<Vec<String>>) {
        for id in watch.0 {
            self.pending.remove(&id);
            let delay = if failed.as_ref().is_none_or(|list| list.contains(&id)) {
                60
            } else {
                WEEK - 3600
            };
            self.next
                .insert(id, Instant::now() + Duration::from_secs(delay.into()));
        }
    }
}
impl RootStore {
    pub fn presence_requests(&mut self, allow: impl Fn(&str) -> bool) -> Vec<Watch> {
        let direct = self
            .conversations
            .rows()
            .iter()
            .filter_map(|row| parse_conversation_id(&row.id))
            .filter(|(kind, _)| *kind == nim::ConversationType::P2P)
            .map(|(_, id)| id);
        let friends = self
            .directory
            .rows()
            .iter()
            .filter(|c| c.kind == "好友")
            .map(|c| c.id.as_str());
        let now = Instant::now();
        let mut seen = HashSet::new();
        let ids = direct
            .chain(friends)
            .filter(|id| !id.is_empty() && *id != self.account && allow(id) && seen.insert(*id))
            .take(3000)
            .filter(|id| {
                self.presence.next.get(*id).is_none_or(|at| now >= *at)
                    && self.presence.pending.insert((*id).to_owned())
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        ids.chunks(100).map(|chunk| Watch(chunk.to_vec())).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn other_clients_and_stale_disconnects() {
        let mut presence = PresenceStore::default();
        let status = |time, ty, ext: &str| nim::UserStatus {
            account_id: "peer".into(),
            publish_time: time,
            status_type: ty,
            server_extension: Some(ext.into()),
            ..Default::default()
        };
        presence.apply(vec![status(4, 3, r#"{"online":[4]}"#), status(3, 2, "")]);
        assert!(presence.online("peer"));
        presence.apply(vec![status(5, 1, r#"{"online":[]}"#)]);
        assert!(!presence.online("peer"));
        presence.apply(vec![status(6, 1, "bad"), status(7, 10001, "")]);
        assert_eq!(presence.label("peer"), "(在线)");
    }
    #[test]
    fn distinct_peers_skip_teams_and_pending_batches() {
        let mut s = RootStore::default();
        for i in 0..101 {
            s.directory.upsert(crate::model::ContactRow {
                id: i.to_string(),
                kind: "好友".into(),
                ..Default::default()
            });
        }
        for id in [
            crate::model::team_conversation_id("me", "group"),
            crate::model::p2p_conversation_id("me", "1"),
        ] {
            s.conversations.upsert(crate::model::ConversationRow {
                id,
                ..Default::default()
            });
        }
        let requests = s.presence_requests(|_| true);
        assert_eq!(
            requests.iter().map(|w| w.0.len()).collect::<Vec<_>>(),
            vec![100, 1]
        );
        assert!(s.presence_requests(|_| true).is_empty());
        for watch in requests {
            s.presence.finish(watch, Some(vec![]));
        }
        assert!(s.presence.subscribed("1"));
        assert!(!s.presence.subscribed("group"));
        s.reset();
        assert!(!s.presence.subscribed("1"));
    }
}
