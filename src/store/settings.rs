use nim::{Client, User, UserUpdateParams};

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub sign: String,
    pub gender: u32,
    pub mobile: String,
    pub email: String,
    pub avatar: Option<String>,
}

impl Profile {
    pub async fn load(account: String) -> nim::Result<Option<User>> {
        Ok(Client::user_service()?
            .get_user_list(&[account])
            .await?
            .pop())
    }
    pub async fn save(
        mut self,
        old: Self,
        photo: Option<std::path::PathBuf>,
    ) -> Result<Self, String> {
        if let Some(path) = photo {
            let service = Client::storage_service().map_err(|e| e.to_string())?;
            let task = service
                .create_upload_file_task(&nim::UploadFileParams {
                    file_path: path.to_string_lossy().into_owned(),
                    scene_name: "nim_default_im".into(),
                })
                .map_err(|e| e.to_string())?;
            self.avatar = Some(
                service
                    .upload_file(&task, None)
                    .await
                    .map_err(|e| e.to_string())?,
            );
        }
        if self != old {
            Client::user_service()
                .map_err(|e| e.to_string())?
                .update_self_user_profile(&UserUpdateParams {
                    name: (self.name != old.name).then(|| self.name.clone()),
                    sign: (self.sign != old.sign).then(|| self.sign.clone()),
                    email: (self.email != old.email).then(|| self.email.clone()),
                    mobile: (self.mobile != old.mobile).then(|| self.mobile.clone()),
                    gender: (self.gender != old.gender).then_some(self.gender),
                    avatar: self
                        .avatar
                        .clone()
                        .filter(|a| Some(a) != old.avatar.as_ref()),
                    ..Default::default()
                })
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    MobilePush,
    DoNotDisturb,
}

#[derive(Default)]
struct Toggle {
    value: Option<bool>,
    pending: bool,
}

#[derive(Default)]
pub struct SettingsStore {
    pub preferences: crate::sdk::Preferences,
    mobile_push: Toggle,
    dnd: Toggle,
    profile: Profile,
    profile_revision: u64,
}

impl Setting {
    pub async fn load(self) -> nim::Result<bool> {
        let service = Client::setting_service()?;
        match self {
            Self::MobilePush => service.get_push_mobile_on_desktop_online().await,
            Self::DoNotDisturb => Ok(service.get_dnd_config()?.dnd_on),
        }
    }

    pub async fn save(self, enabled: bool) -> nim::Result<()> {
        let service = Client::setting_service()?;
        match self {
            Self::MobilePush => service.set_push_mobile_on_desktop_online(enabled).await,
            Self::DoNotDisturb => {
                let mut config = service.get_dnd_config()?;
                config.dnd_on = enabled;
                service.set_dnd_config(&config).await
            }
        }
    }
}

impl SettingsStore {
    pub fn cloud_search(&self) -> bool {
        self.preferences.cloud_search
    }
    pub fn profile(&self) -> &Profile {
        &self.profile
    }
    pub fn profile_revision(&self) -> u64 {
        self.profile_revision
    }
    pub fn set_profile(&mut self, profile: Profile) {
        self.profile_revision += 1;
        self.profile = profile;
    }
    pub fn avatar(&self) -> Option<&str> {
        self.profile.avatar.as_deref()
    }
    pub fn update_user(&mut self, user: User) {
        self.set_profile(Profile {
            avatar: user.avatar,
            gender: user.gender.unwrap_or_default(),
            email: user.email.unwrap_or_default(),
            mobile: user.mobile.unwrap_or_default(),
            name: user.name.unwrap_or_default(),
            sign: user.sign.unwrap_or_default(),
        });
    }

    fn toggle(&self, key: Setting) -> &Toggle {
        match key {
            Setting::MobilePush => &self.mobile_push,
            Setting::DoNotDisturb => &self.dnd,
        }
    }
    fn toggle_mut(&mut self, key: Setting) -> &mut Toggle {
        match key {
            Setting::MobilePush => &mut self.mobile_push,
            Setting::DoNotDisturb => &mut self.dnd,
        }
    }

    pub fn checked(&self, key: Setting) -> bool {
        self.toggle(key).value.unwrap_or(false)
    }

    pub fn available(&self, key: Setting) -> bool {
        let state = self.toggle(key);
        state.value.is_some() && !state.pending
    }

    pub fn initialize(&mut self, key: Setting, value: bool) {
        self.toggle_mut(key).value.get_or_insert(value);
    }

    pub fn begin_toggle(&mut self, key: Setting) -> Option<bool> {
        let state = self.toggle_mut(key);
        if state.pending {
            return None;
        }
        let next = !state.value?;
        state.pending = true;
        Some(next)
    }

    pub fn finish_toggle(&mut self, key: Setting, value: Option<bool>) {
        let state = self.toggle_mut(key);
        state.pending = false;
        if value.is_some() {
            state.value = value;
        }
    }

    pub fn mobile_push_changed(&mut self, value: bool) {
        self.mobile_push.value = Some(value);
    }
}
