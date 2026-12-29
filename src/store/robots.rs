//! User-owned bots have real IM conversations. Built-in digital humans use AiStore.
use crate::model::parse_conversation_id;
use nim::Client;
use std::collections::HashSet;

#[derive(Clone, Default)]
pub struct Robot {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
}
impl Robot {
    fn from_sdk(user: nim::UserAIBot) -> Option<Self> {
        if user.account_id.is_empty() {
            return None;
        }
        Some(Self {
            name: user
                .name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| user.account_id.clone()),
            id: user.account_id,
            avatar: user.avatar,
        })
    }
}

#[derive(Default)]
pub struct RobotStore {
    rows: Vec<Robot>,
    revision: u64,
    loading: bool,
    failed: bool,
}

impl RobotStore {
    pub fn rows(&self) -> &[Robot] {
        &self.rows
    }
    pub fn loading(&self) -> bool {
        self.loading
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn get(&self, id: &str) -> Option<&Robot> {
        self.rows.iter().find(|r| r.id == id)
    }
    pub fn for_chat(&self, chat: &str) -> Option<&Robot> {
        let (ty, id) = parse_conversation_id(chat)?;
        if ty != nim::ConversationType::P2P {
            return None;
        }
        self.get(id)
    }
    pub fn begin(&mut self) -> u64 {
        self.loading = true;
        self.failed = false;
        self.revision += 1;
        self.revision
    }
    pub async fn list() -> nim::Result<Vec<Robot>> {
        let service = Client::ai_service()?;
        let mut result = Vec::new();
        let mut seen = HashSet::new();
        let mut params = nim::GetUserAIBotListParams {
            limit: Some(100),
            ..Default::default()
        };
        loop {
            let page = service.get_user_ai_bot_list(&params).await?;
            result.extend(page.bots.into_iter().filter_map(Robot::from_sdk));
            if !page.has_more {
                break;
            }
            let Some(token) = page
                .next_token
                .filter(|t| !t.is_empty() && seen.insert(t.clone()))
            else {
                break;
            };
            params.page_token = Some(token);
        }
        Ok(result)
    }
    pub fn finish(&mut self, revision: u64, rows: Option<Vec<Robot>>) -> bool {
        if self.revision != revision || !self.loading {
            return false;
        }
        self.loading = false;
        self.failed = rows.is_none();
        if let Some(rows) = rows {
            self.rows.clear();
            for row in rows {
                self.replace(row);
            }
        }
        true
    }
    fn replace(&mut self, row: Robot) {
        if row.id.is_empty() {
            return;
        }
        if let Some(existing) = self.rows.iter_mut().find(|r| r.id == row.id) {
            *existing = row
        } else {
            self.rows.push(row)
        }
    }
    pub fn update(&mut self, row: Robot) {
        self.revision += 1;
        self.loading = false;
        self.replace(row);
    }
    pub fn remove(&mut self, id: &str) {
        self.revision += 1;
        self.loading = false;
        self.rows.retain(|r| r.id != id);
    }
    pub async fn save(
        original: Option<Robot>,
        name: String,
        path: Option<std::path::PathBuf>,
    ) -> Result<Robot, String> {
        let name = name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 15 {
            return Err("请输入 1 至 15 个字符的机器人名称".into());
        }
        let avatar = if let Some(path) = path {
            let service = Client::storage_service().map_err(|e| e.to_string())?;
            let task = service
                .create_upload_file_task(&nim::UploadFileParams {
                    file_path: path.to_str().ok_or("无法读取头像路径")?.to_owned(),
                    scene_name: "nim_default_im".into(),
                })
                .map_err(|e| e.to_string())?;
            Some(
                service
                    .upload_file(&task, None)
                    .await
                    .map_err(|e| format!("上传头像失败：{e}"))?,
            )
        } else {
            None
        };
        let service = Client::ai_service().map_err(|e| e.to_string())?;
        let mut row = if let Some(mut row) = original {
            service
                .update_user_ai_bot(&nim::UpdateUserAIBotParams {
                    account_id: row.id.clone(),
                    name: Some(name.clone()),
                    avatar: avatar.clone(),
                    ..Default::default()
                })
                .await
                .map_err(|e| format!("更新机器人失败：{}", e.code))?;
            row.name = name;
            row.avatar = avatar.or(row.avatar);
            row
        } else {
            let id = format!("bot_{}", &uuid::Uuid::new_v4().simple().to_string()[..28]);
            service
                .create_user_ai_bot(&nim::CreateUserAIBotParams {
                    account_id: id.clone(),
                    name: name.clone(),
                    avatar: avatar.clone(),
                    ..Default::default()
                })
                .await
                .map_err(|e| format!("创建机器人失败：{}", e.code))?;
            Robot { id, name, avatar }
        };
        // A successful mutation must not be repeated if read-after-write fails.
        if let Ok(detail) = service
            .get_user_ai_bot(&nim::GetUserAIBotParams {
                account_id: row.id.clone(),
            })
            .await
            && detail.account_id == row.id
            && let Some(fresh) = Robot::from_sdk(detail)
        {
            row = fresh
        }
        Ok(row)
    }
    pub async fn delete(id: String) -> nim::Result<()> {
        Client::ai_service()?
            .delete_user_ai_bot(&nim::DeleteUserAIBotParams { account_id: id })
            .await
    }
    pub async fn refresh_token(id: String) -> nim::Result<()> {
        Client::ai_service()?
            .refresh_user_ai_bot_token(&nim::RefreshUserAIBotTokenParams { account_id: id })
            .await
            .map(|_| ())
    }
    // Secret is requested only on explicit user action and never cached in the store.
    pub async fn configuration(app: String, id: String) -> Result<String, String> {
        let bot = Client::ai_service()
            .map_err(|e| e.to_string())?
            .get_user_ai_bot(&nim::GetUserAIBotParams {
                account_id: id.clone(),
            })
            .await
            .map_err(|e| format!("获取配置失败：{}", e.code))?;
        let token = bot
            .token
            .filter(|t| !t.is_empty() && bot.account_id == id)
            .ok_or("机器人配置不可用")?;
        Ok(format!("{app}|{id}|{token}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_bot_pages_cannot_undo_local_updates_and_only_p2p_routes_to_topics() {
        let mut robots = RobotStore::default();
        let bot = |name: &str| Robot {
            id: "a".into(),
            name: name.into(),
            ..Default::default()
        };
        let rev = robots.begin();
        assert!(robots.finish(rev, Some(vec![bot("1"), bot("2"), Robot::default()])));
        assert_eq!(robots.rows().len(), 1);
        assert_eq!(
            robots
                .for_chat(&crate::model::p2p_conversation_id("me", "a"))
                .unwrap()
                .name,
            "2"
        );
        assert!(
            robots
                .for_chat(&crate::model::team_conversation_id("me", "a"))
                .is_none()
        );
        let rev = robots.begin();
        robots.update(bot("修改"));
        assert!(!robots.finish(rev, Some(vec![])));
        let rev = robots.begin();
        robots.finish(rev, None);
        assert!(robots.failed());
        assert_eq!(robots.get("a").unwrap().name, "修改");
        let rev = robots.begin();
        robots.remove("a");
        assert!(!robots.finish(rev, Some(vec![bot("旧")])));
        assert!(robots.rows().is_empty());
    }
}
