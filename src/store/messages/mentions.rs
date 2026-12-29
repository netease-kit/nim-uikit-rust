//! Mention ranges live with a draft. Match Electron's UTF-16 segment offsets
//! at the SDK boundary, but use Rust byte offsets for editing.
use super::*;
use serde_json::{Value, json};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    pub account: String,
    pub range: Range<usize>,
}

pub fn mentions(message: &Message) -> Vec<Mention> {
    let Some(ext) = message
        .server_extension
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
    else {
        return vec![];
    };
    let Some(entries) = ext["yxAitMsg"].as_object() else {
        return vec![];
    };
    let mut boundaries = HashMap::new();
    let mut units = 0;
    for (pos, ch) in message.text.char_indices() {
        boundaries.insert(units, pos);
        units += ch.len_utf16() as u64;
    }
    boundaries.insert(units, message.text.len());
    let mut out = Vec::new();
    for (account, entry) in entries {
        let Some(token) = entry["text"]
            .as_str()
            .filter(|s| s.starts_with('@') && s.len() > 1)
        else {
            continue;
        };
        for part in entry["segments"].as_array().into_iter().flatten() {
            let offset = |key: &str| part[key].as_u64().and_then(|i| boundaries.get(&i).copied());
            if let (Some(start), Some(end)) = (offset("start"), offset("end"))
                && part["broken"] != true
                && message.text.get(start..end) == Some(token)
            {
                out.push(Mention {
                    account: account.clone(),
                    range: start..end,
                });
            }
        }
    }
    out.sort_by_key(|m| m.range.start);
    let mut end = 0;
    out.retain(|m| {
        if m.range.start < end {
            return false;
        }
        end = m.range.end;
        true
    });
    out
}

pub(super) fn rebase(marks: &mut Vec<Mention>, old: &str, new: &str) {
    if marks.is_empty() {
        return;
    }
    let left = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let right = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(old.len().min(new.len()) - left)
        .take_while(|(a, b)| a == b)
        .count();
    marks.retain_mut(|mark| {
        if mark.range.end <= left {
            return true;
        }
        if mark.range.start < old.len() - right {
            return false;
        }
        mark.range = (new.len() - (old.len() - mark.range.start))
            ..(new.len() - (old.len() - mark.range.end));
        true
    });
}

pub(super) fn encode(
    marks: &[Mention],
    draft: &str,
    previous: Option<&str>,
) -> (Option<String>, nim::MessagePushConfig) {
    let mut push = nim::MessagePushConfig::default();
    let mut ext = previous
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(s).ok())
        .unwrap_or_default();
    let had_mentions = ext.remove("yxAitMsg").is_some();
    let mut entries = serde_json::Map::new();
    let trimmed = draft.trim();
    let left = draft.len() - draft.trim_start().len();
    for m in marks {
        if m.range.start < left || m.range.end > left + trimmed.len() {
            continue;
        }
        let Some(text) = draft.get(m.range.clone()) else {
            continue;
        };
        let entry = entries
            .entry(m.account.clone())
            .or_insert_with(|| json!({"text":text,"segments":[]}));
        if entry["text"] != text {
            continue;
        }
        let start = draft[left..m.range.start].encode_utf16().count();
        let end = start + text.encode_utf16().count();
        entry["segments"]
            .as_array_mut()
            .unwrap()
            .push(json!({"start":start,"end":end,"broken":false}));
    }
    if entries.is_empty() && !had_mentions {
        return (None, push);
    }
    if !entries.is_empty() {
        push.force_push = true;
        push.force_push_content = trimmed.into();
        if !entries.contains_key("ait_all") {
            push.force_push_account_ids = entries.keys().cloned().collect();
        }
        ext.insert("yxAitMsg".into(), Value::Object(entries));
    }
    (Some(Value::Object(ext).to_string()), push)
}

impl MessageStore {
    pub fn begin_roster(&mut self) -> u64 {
        self.roster_revision += 1;
        self.roster_revision
    }
    pub fn set_roster(&mut self, chat: &str, revision: u64, members: Vec<nim::TeamMember>) {
        if self.roster_revision == revision && self.selected() == Some(chat) {
            self.roster_index = members
                .iter()
                .enumerate()
                .map(|(index, m)| (m.account_id.clone(), index))
                .collect();
            self.roster = members;
        }
    }
    pub(super) fn roster_member(&self, id: &str) -> Option<&nim::TeamMember> {
        self.roster_index
            .get(id)
            .and_then(|&index| self.roster.get(index))
    }
    pub fn roster(&self) -> &[nim::TeamMember] {
        &self.roster
    }
}

impl crate::store::RootStore {
    pub fn chat_team(&self) -> Option<&nim::Team> {
        let (kind, id) = crate::model::parse_conversation_id(self.messages.selected()?)?;
        if kind == nim::ConversationType::P2P {
            return None;
        }
        self.directory
            .rows()
            .iter()
            .filter_map(|r| r.team.as_ref())
            .find(|t| t.team_id == id)
    }
    pub fn mention_name<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        self.messages
            .roster_member(id)
            .and_then(|m| m.team_nick.as_deref())
            .filter(|n| !n.trim().is_empty())
            .or_else(|| {
                self.directory
                    .friend(id)?
                    .nickname
                    .as_deref()
                    .filter(|n| !n.trim().is_empty())
            })
            .or_else(|| {
                self.directory
                    .profile(id)?
                    .name
                    .as_deref()
                    .filter(|n| !n.trim().is_empty())
            })
    }

    pub fn begin_reply(&mut self, id: &str) -> bool {
        if !self.messages.reply(id) {
            return false;
        }
        let m = self.messages.get(id).unwrap();
        if !m.is_self
            && m.source.conversation_type != nim::ConversationType::P2P
            && !m.source.sender_id.is_empty()
            && m.source.sender_id != self.account()
        {
            let sender = m.source.sender_id.clone();
            let name = self.mention_name(&sender).unwrap_or(&m.sender).to_owned();
            self.messages.mention_author(sender, &name);
        }
        true
    }
    pub fn group_restricts_all(&self) -> bool {
        self.chat_team()
            .and_then(|t| t.server_extension.as_deref())
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .is_some_and(|ext| ext["yxAllowAt"] == "manager")
    }
    fn chat_member(&self) -> Option<&nim::TeamMember> {
        self.messages
            .roster
            .iter()
            .find(|m| m.account_id == self.account())
    }
    fn manages_chat_team(&self, team: &nim::Team) -> bool {
        team.owner_account_id == self.account()
            || self
                .chat_member()
                .is_some_and(|m| m.member_role == Some(nim::TeamMemberRole::Manager))
    }
    pub fn allow_mention_all(&self) -> bool {
        self.chat_team()
            .is_some_and(|team| !self.group_restricts_all() || self.manages_chat_team(team))
    }
    pub fn blocked_composer(&self) -> Option<&'static str> {
        let team = self.chat_team()?;
        if !team.is_valid_team || !team.is_team_effective {
            return Some("你已不在该群聊中");
        }
        if self.chat_member().is_some_and(|m| m.chat_banned) {
            return Some("你已被禁言");
        }
        match team.chat_banned_mode {
            nim::TeamChatBannedMode::BannedAll => Some("全员禁言中"),
            nim::TeamChatBannedMode::BannedNormal if !self.manages_chat_team(team) => {
                Some("当前群设置为禁言")
            }
            _ => None,
        }
    }
    pub fn mention_candidates(&self, query: &str) -> Vec<(String, String)> {
        self.mention_candidates_with_label(query, "所有人")
    }

    pub fn mention_candidates_with_label(&self, query: &str, all: &str) -> Vec<(String, String)> {
        let mut items = Vec::new();
        let query = query.to_lowercase();
        if self.allow_mention_all() && all.to_lowercase().contains(&query) {
            items.push(("ait_all".into(), all.into()));
        }
        for member in &self.messages.roster {
            let id = &member.account_id;
            if id.is_empty() || id == self.account() || id == "ait_all" {
                continue;
            }
            let friend = self.directory.friend(id);
            let name = friend
                .map(|f| f.alias.as_str())
                .filter(|n| !n.is_empty())
                .or_else(|| self.mention_name(id))
                .unwrap_or(id);
            if query.is_empty()
                || name.to_lowercase().contains(&query)
                || id.to_lowercase().contains(&query)
            {
                items.push((id.clone(), name.to_owned()));
            }
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mentions_use_utf16_preserve_other_fields_and_exclude_broken_ranges() {
        let draft = "  🙂甲\n@小明 和 @小明  ";
        let mut marks = draft
            .match_indices("@小明")
            .map(|(start, token)| Mention {
                account: "id".into(),
                range: start..start + token.len(),
            })
            .collect::<Vec<_>>();
        let (ext, push) = encode(&marks, draft, Some(r#"{"other":3}"#));
        let data: Value = serde_json::from_str(ext.as_ref().unwrap()).unwrap();
        assert_eq!(data["other"], 3);
        assert_eq!(
            data["yxAitMsg"]["id"]["segments"],
            json!([{"start":4,"end":7,"broken":false},{"start":10,"end":13,"broken":false}])
        );
        assert!(push.force_push);
        assert_eq!(push.force_push_account_ids, ["id"]);
        let source = Message {
            text: draft.trim().into(),
            server_extension: ext.clone(),
            ..Default::default()
        };
        let decoded = mentions(&source);
        assert_eq!(decoded.len(), 2);
        assert_eq!(&source.text[decoded[1].range.clone()], "@小明");
        let edited = draft.replacen("小明", "小红", 1);
        rebase(&mut marks, draft, &edited);
        assert_eq!(marks.len(), 1);
        let shifted = format!("开头{edited}");
        rebase(&mut marks, &edited, &shifted);
        assert_eq!(&shifted[marks[0].range.clone()], "@小明");
        let (stripped, push) = encode(&[], &shifted, ext.as_deref());
        assert_eq!(stripped.unwrap(), r#"{"other":3}"#);
        assert!(!push.force_push);
        let bad=Message{server_extension:Some(r#"{"yxAitMsg":{"id":{"text":"@小明","segments":[{"start":1,"end":3},{"start":4,"end":7,"broken":true},{"start":4,"end":9000}]}}}"#.into()),..source};
        assert!(mentions(&bad).is_empty());
    }
}

#[cfg(test)]
mod team_tests {
    use crate::{
        model::{ContactRow, team_conversation_id},
        sdk,
        store::RootStore,
    };
    use nim::{Team, TeamChatBannedMode, TeamMemberRole};
    #[test]
    fn new_replies_use_current_group_nick_without_rewriting_earlier_mentions() {
        let mut root = RootStore::default();
        root.login(sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        let chat = team_conversation_id("me", "g");
        root.messages.select(chat.clone());
        root.directory.upsert(ContactRow {
            kind: "好友".into(),
            id: "a".into(),
            nickname: Some("昵称".into()),
            ..Default::default()
        });
        let set_nick = |root: &mut RootStore, nick: &str| {
            let rev = root.messages.begin_roster();
            root.messages.set_roster(
                &chat,
                rev,
                vec![nim::TeamMember {
                    team_id: "g".into(),
                    account_id: "a".into(),
                    team_nick: Some(nick.into()),
                    ..Default::default()
                }],
            );
        };
        set_nick(&mut root, "原名");
        root.messages.apply_messages(vec![nim::Message {
            message_client_id: "p".into(),
            conversation_id: chat.clone(),
            sender_id: "a".into(),
            conversation_type: nim::ConversationType::Team,
            message_type: nim::MessageType::Text,
            text: "问题".into(),
            ..Default::default()
        }]);
        root.messages.set_draft("@乙 ".into());
        root.messages.mark_mention("b".into(), 0.."@乙".len());
        assert!(root.begin_reply("p"));
        assert_eq!(root.messages.draft(), "@乙 @原名 ");
        root.directory.set_alias("a", "私有备注".into());
        set_nick(&mut root, "新名字");
        assert!(root.begin_reply("p"));
        assert_eq!(root.messages.draft(), "@乙 @原名 ");
        assert_eq!(
            root.messages.mention_before("@乙 ".len()),
            Some(0.."@乙 ".len())
        );
        root.messages.cancel_composition();
        root.messages.set_draft(String::new());
        assert!(root.begin_reply("p"));
        root.messages.set_draft("@新名字 @丙 ".into());
        root.messages
            .mark_mention("c".into(), "@新名字 ".len().."@新名字 @丙".len());
        assert_eq!(root.messages.draft(), "@新名字 @丙 ");
        assert_eq!(
            root.messages.mention_before(root.messages.draft().len()),
            Some("@新名字 ".len().."@新名字 @丙 ".len())
        );
        root.messages.cancel_composition();
        assert!(root.messages.composer_label().is_empty());
        assert_eq!(
            root.messages.mention_before("@新名字 ".len()),
            Some(0.."@新名字 ".len())
        );
        root.messages.select("other".into());
        assert_eq!(root.mention_name("a"), Some("昵称"));
    }

    #[test]
    fn media_replies_keep_existing_draft_and_never_send_local_aliases() {
        use nim::MessageType::*;
        let mut root = RootStore::default();
        root.login(sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        let chat = team_conversation_id("me", "g");
        root.messages.select(chat.clone());
        root.directory.upsert(ContactRow {
            kind: "好友".into(),
            id: "peer".into(),
            nickname: Some("昵称".into()),
            alias: "本地备注".into(),
            ..Default::default()
        });
        for (i, kind) in [Image, Audio, Video, File, Location, Text]
            .into_iter()
            .enumerate()
        {
            let id = i.to_string();
            root.messages.apply_messages(vec![nim::Message {
                conversation_id: chat.clone(),
                conversation_type: nim::ConversationType::Team,
                message_client_id: id.clone(),
                message_type: kind,
                sender_id: "peer".into(),
                text: "你好🙂".into(),
                ..Default::default()
            }]);
            root.messages.set_draft("文字🙂".into());
            assert!(root.begin_reply(&id));
            assert!(root.begin_reply(&id));
            assert_eq!(root.messages.draft(), "文字🙂@昵称 ");
            root.messages.cancel_composition();
        }
        root.messages.set_draft(String::new());
        root.messages.apply_messages(vec![nim::Message {
            conversation_id: chat,
            conversation_type: nim::ConversationType::Team,
            message_client_id: "own".into(),
            sender_id: "me".into(),
            is_self: true,
            ..Default::default()
        }]);
        assert!(root.begin_reply("own"));
        assert_eq!(root.messages.draft(), "");
    }
    #[test]
    fn live_membership_and_moderation_affect_composer_and_mention_all() {
        let mut root = RootStore::default();
        root.login(sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        let chat = team_conversation_id("me", "g");
        root.messages.select(chat.clone());
        let mut team = Team {
            team_id: "g".into(),
            owner_account_id: "other".into(),
            is_valid_team: true,
            is_team_effective: true,
            server_extension: Some(r#"{"yxAllowAt":"manager"}"#.into()),
            chat_banned_mode: TeamChatBannedMode::BannedNormal,
            ..Default::default()
        };
        root.directory.upsert(ContactRow::from_team(&team));
        let roster = |role, banned| {
            vec![nim::TeamMember {
                team_id: "g".into(),
                account_id: "me".into(),
                member_role: Some(role),
                chat_banned: banned,
                ..Default::default()
            }]
        };
        let stale = root.messages.begin_roster();
        let rev = root.messages.begin_roster();
        root.messages
            .set_roster(&chat, rev, roster(TeamMemberRole::Normal, false));
        root.messages
            .set_roster(&chat, stale, roster(TeamMemberRole::Manager, false));
        assert!(!root.allow_mention_all() && root.mention_candidates("").is_empty());
        assert_eq!(root.blocked_composer(), Some("当前群设置为禁言"));
        root.messages
            .set_roster(&chat, rev, roster(TeamMemberRole::Manager, false));
        assert!(root.allow_mention_all() && root.blocked_composer().is_none());
        team.chat_banned_mode = TeamChatBannedMode::BannedAll;
        root.directory.upsert(ContactRow::from_team(&team));
        assert_eq!(root.blocked_composer(), Some("全员禁言中"));
        team.chat_banned_mode = TeamChatBannedMode::None;
        team.server_extension = None;
        root.directory.upsert(ContactRow::from_team(&team));
        root.messages
            .set_roster(&chat, rev, roster(TeamMemberRole::Normal, true));
        assert_eq!(root.blocked_composer(), Some("你已被禁言"));
        assert!(root.allow_mention_all());
        team.is_valid_team = false;
        root.directory.upsert(ContactRow::from_team(&team));
        assert_eq!(root.blocked_composer(), Some("你已不在该群聊中"));
    }
}
