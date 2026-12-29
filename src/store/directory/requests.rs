//! A displayed request may have several SDK records. Unread state belongs to
//! one delivery, not to the applicant or to the approve/reject actions.
use super::*;
use nim::{Client, FriendAddApplicationStatus as Status};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct Delivery(String, String, u64, u64);

fn friend_key(r: &FriendAddApplication) -> Delivery {
    Delivery(
        friend_request_key(r),
        r.server_id.clone(),
        r.timestamp,
        r.update_timestamp,
    )
}
fn team_key(r: &TeamJoinActionInfo) -> Delivery {
    Delivery(
        team_request_key(r),
        r.server_id.clone(),
        r.timestamp,
        r.update_timestamp,
    )
}

#[derive(Default)]
pub(super) struct ReadState {
    in_flight: HashSet<Delivery>,
    confirmed: HashSet<Delivery>,
}

#[derive(Default)]
pub struct RequestReads {
    friends: Vec<FriendAddApplication>,
    teams: Vec<TeamJoinActionInfo>,
}

impl RequestReads {
    pub fn record_count(&self) -> usize {
        self.friends.len() + self.teams.len()
    }
    pub async fn execute(&self) -> Vec<bool> {
        let mut results = Vec::with_capacity(self.record_count());
        for item in &self.friends {
            let ok = match Client::friend_service() {
                Ok(service) => service
                    .set_add_application_read_ex(Some(item))
                    .await
                    .is_ok(),
                Err(_) => false,
            };
            results.push(ok);
        }
        for item in &self.teams {
            let ok = match Client::team_service() {
                Ok(service) => service
                    .set_team_join_action_info_read(Some(item))
                    .await
                    .is_ok(),
                Err(_) => false,
            };
            results.push(ok);
        }
        results
    }
    fn keys(&self) -> impl Iterator<Item = Delivery> + '_ {
        self.friends
            .iter()
            .map(friend_key)
            .chain(self.teams.iter().map(team_key))
    }
}

impl ContactStore {
    pub(in crate::store) fn current_friend_delivery(&self, item: &FriendAddApplication) -> bool {
        let key = friend_key(item);
        self.friend_requests
            .iter()
            .any(|r| r.status == Status::Init && friend_key(r) == key)
    }
    pub(in crate::store) fn current_team_delivery(&self, item: &TeamJoinActionInfo) -> bool {
        let key = team_key(item);
        self.team_requests
            .iter()
            .any(|r| r.action_status == nim::TeamJoinActionStatus::Init && team_key(r) == key)
    }
    fn unread_friends<'a>(&'a self, me: &'a str) -> impl Iterator<Item = &'a FriendAddApplication> {
        self.friend_requests.iter().filter(move |r| {
            !r.read
                && r.recipient_account_id == me
                && r.status == Status::Init
                && !self.reads.in_flight.contains(&friend_key(r))
        })
    }
    fn unread_teams<'a>(&'a self, me: &'a str) -> impl Iterator<Item = &'a TeamJoinActionInfo> {
        self.team_requests.iter().filter(move |r| {
            !r.read
                && model::incoming_team_delivery(r, me)
                && !self.reads.in_flight.contains(&team_key(r))
        })
    }
    pub fn unread_requests(&self, me: &str) -> usize {
        self.unread_friends(me).count() + self.unread_teams(me).count()
    }
    pub fn begin_request_reads(&mut self, me: &str) -> Option<RequestReads> {
        let batch = RequestReads {
            friends: self.unread_friends(me).cloned().collect(),
            teams: self.unread_teams(me).cloned().collect(),
        };
        if batch.friends.is_empty() && batch.teams.is_empty() {
            return None;
        }
        self.reads.in_flight.extend(batch.keys());
        Some(batch)
    }
    pub fn finish_request_reads(&mut self, batch: RequestReads, results: &[bool]) {
        for (i, key) in batch.keys().enumerate() {
            if self.reads.in_flight.remove(&key) && results.get(i) == Some(&true) {
                self.reads.confirmed.insert(key);
            }
        }
        self.merge_read_flags();
    }
    pub(super) fn merge_read_flags(&mut self) {
        let mut current = HashSet::new();
        for r in &mut self.friend_requests {
            let key = friend_key(r);
            r.read |= self.reads.confirmed.contains(&key);
            if r.read {
                current.insert(key);
            }
        }
        for r in &mut self.team_requests {
            let key = team_key(r);
            r.read |= self.reads.confirmed.contains(&key);
            if r.read {
                current.insert(key);
            }
        }
        self.reads.confirmed = current;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_late_decision_cannot_approve_a_different_delivery() {
        use crate::store::ContactApplication;
        let mut d = ContactStore::default();
        let first = FriendAddApplication {
            applicant_account_id: "a".into(),
            recipient_account_id: "me".into(),
            server_id: "old".into(),
            timestamp: 100,
            ..Default::default()
        };
        let second = FriendAddApplication {
            server_id: "new".into(),
            ..first.clone()
        };
        d.record_friend_request(first.clone(), "me");
        d.record_friend_request(second, "me");
        d.resolve(ContactApplication::Friend(first), true, "me");
        assert_eq!(d.friend_requests[0].server_id, "new");
        let old = TeamJoinActionInfo {
            operator_account_id: "b".into(),
            team_id: "g".into(),
            server_id: "old".into(),
            timestamp: 100,
            ..Default::default()
        };
        d.record_team_request(old.clone());
        let new = TeamJoinActionInfo {
            server_id: "new".into(),
            ..old.clone()
        };
        d.record_team_request(new.clone());
        d.resolve(ContactApplication::Team(old), false, "me");
        assert_eq!(d.team_requests[0].server_id, "new");
        assert_eq!(d.unread_requests("me"), 2);
        d.resolve(ContactApplication::Team(new), true, "me");
        assert_eq!(d.unread_requests("me"), 1);
    }

    #[test]
    fn read_ack_does_not_resolve_a_request_or_clear_a_later_delivery() {
        let mut d = ContactStore::default();
        let friend = FriendAddApplication {
            applicant_account_id: "alice".into(),
            recipient_account_id: "me".into(),
            server_id: "1".into(),
            timestamp: 100,
            ..Default::default()
        };
        let mut next = friend.clone();
        next.server_id = "2".into();
        next.timestamp = 200;
        let team = TeamJoinActionInfo {
            team_id: "g".into(),
            operator_account_id: "bob".into(),
            ..Default::default()
        };
        d.record_friend_request(friend.clone(), "me");
        d.record_team_request(team.clone());
        let batch = d.begin_request_reads("me").unwrap();
        assert_eq!(d.unread_requests("me"), 0);
        assert!(d.begin_request_reads("me").is_none());
        d.record_friend_request(next.clone(), "me");
        d.finish_request_reads(batch, &[true, false]);
        assert_eq!(d.unread_requests("me"), 2);
        d.record_friend_request(friend, "me");
        assert_eq!(d.friend_requests.len(), 1);
        assert_eq!(d.friend_requests[0].server_id, "2");
        let batch = d.begin_request_reads("me").unwrap();
        d.finish_request_reads(batch, &[true, true]);
        d.record_team_request(team);
        d.record_friend_request(next.clone(), "me");
        assert_eq!(d.unread_requests("me"), 0);
        d.select(Some(friend_request_key(&next)));
        assert!(d.friend_request("me").is_some());
        assert_eq!(d.team_requests.len(), 1);
    }
}
