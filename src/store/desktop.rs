//! Local application preferences survive account changes. No SDK login is needed.
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

const FILE: &str = "window-close-config.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClosePreference {
    #[default]
    #[serde(rename = "default")]
    Ask,
    Minimize,
    Quit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "zh")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

impl Language {
    pub fn text(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Chinese => zh,
            Self::English => en,
        }
    }

    /// Match Electron's getMsgContentTipByType for generated labels only.
    pub(super) fn message_label(self, kind: nim::MessageType) -> &'static str {
        use nim::MessageType::*;
        match kind {
            Text => self.text("[文本消息]", "[Text Message]"),
            Image => self.text("[图片消息]", "[Image Message]"),
            Audio => self.text("[音频消息]", "[Audio Message]"),
            Video => self.text("[视频消息]", "[Video Message]"),
            Location => self.text("[地理位置消息]", "[Location Message]"),
            File => self.text("[文件消息]", "[File Message]"),
            Tip => self.text("[提示消息]", "[Tip Message]"),
            Robot => self.text("[机器消息]", "[Robot Message]"),
            Call => self.text("[话单消息]", "[Call Message]"),
            Notification => self.text("[通知消息]", "[Notification Message]"),
            Custom => self.text("[自定义消息]", "[Custom Message]"),
            _ => self.text("[暂不支持消息体]", "[Unknown Message]"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DesktopPreferences {
    pub language: Language,
    pub close_preference: ClosePreference,
}

impl DesktopPreferences {
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&file, &self)?;
        file.persist(dir.join(FILE))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electron_close_settings_roundtrip_and_invalid_files_ask() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("prefs");
        let read = || DesktopPreferences::load(&dir).close_preference;
        assert_eq!(read(), ClosePreference::Ask);
        let mut prefs = DesktopPreferences {
            language: Language::English,
            ..Default::default()
        };
        for choice in [
            ClosePreference::Minimize,
            ClosePreference::Quit,
            ClosePreference::Ask,
        ] {
            prefs.close_preference = choice;
            prefs.save(&dir).unwrap();
            assert_eq!(read(), choice);
            assert_eq!(DesktopPreferences::load(&dir).language, Language::English);
        }
        std::fs::write(dir.join(FILE), r#"{"closePreference":"quit"}"#).unwrap();
        assert_eq!(read(), ClosePreference::Quit);
        std::fs::write(dir.join(FILE), r#"{"closePreference":"other"}"#).unwrap();
        assert_eq!(read(), ClosePreference::Ask);
        std::fs::write(dir.join(FILE), b"{").unwrap();
        assert_eq!(read(), ClosePreference::Ask);
    }
}
