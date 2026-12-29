//! Shared bounded, background decode for GPUI thumbnails and previews.
use super::i18n::t;
use gpui::{App, Asset, Image, ImageFormat, ObjectFit, Window, div, img, prelude::*, px, rgb};
use std::{io::Cursor, sync::Arc};

pub struct RemoteImage<const EDGE: u32>;
impl<const EDGE: u32> Asset for RemoteImage<EDGE> {
    type Source = String;
    type Output = Option<Arc<Image>>;
    fn load(url: String, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        smol::unblock(move || {
            let limit = if EDGE <= 180 { 4 } else { 20 };
            let bytes = crate::sdk::download_nos(&url, limit * 1024 * 1024).ok()?;
            decode(&bytes, EDGE)
        })
    }
}
fn decode(bytes: &[u8], edge: u32) -> Option<Arc<Image>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let thumb = if image.width() > edge || image.height() > edge {
        image.thumbnail(edge, edge)
    } else {
        image
    };
    let mut data = Cursor::new(Vec::new());
    thumb.write_to(&mut data, image::ImageFormat::Png).ok()?;
    Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        data.into_inner(),
    )))
}

#[derive(IntoElement)]
pub struct Photo {
    pub url: String,
    pub local: String,
    pub large: bool,
}
impl RenderOnce for Photo {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let image = if self.url.is_empty() {
            let path =
                std::path::PathBuf::from(self.local.strip_prefix("file://").unwrap_or(&self.local));
            Some(path.is_absolute().then(|| img(path)))
        } else {
            let asset = if self.large {
                window.use_asset::<RemoteImage<1600>>(&self.url, cx)
            } else {
                window.use_asset::<RemoteImage<720>>(&self.url, cx)
            };
            asset.map(|a| a.map(img))
        };
        match image {
            Some(Some(photo)) => photo
                .size_full()
                .object_fit(ObjectFit::Contain)
                .rounded(px(8.))
                .into_any_element(),
            state => div()
                .size_full()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(super::COLOR_PANEL_MUTED))
                .text_size(px(12.))
                .text_color(rgb(super::COLOR_SUBTEXT))
                .child(if state.is_some() {
                    t("图片加载失败")
                } else {
                    t("加载中…")
                })
                .into_any_element(),
        }
    }
}

#[cfg(target_os = "macos")]
pub struct LocalCover;
#[cfg(target_os = "macos")]
impl Asset for LocalCover {
    type Source = String;
    type Output = Option<Arc<Image>>;
    fn load(local: String, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        smol::unblock(move || {
            let path = std::path::Path::new(local.strip_prefix("file://").unwrap_or(&local));
            if !path.is_absolute() || !path.is_file() {
                return None;
            }
            let temp = tempfile::NamedTempFile::new().ok()?;
            crate::native::media_info(path, Some(temp.path()))?;
            decode(&std::fs::read(temp.path()).ok()?, 720)
        })
    }
}
#[derive(IntoElement)]
pub struct VideoCover {
    pub local: String,
    pub url: String,
}
impl RenderOnce for VideoCover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut cover = None;
        #[cfg(target_os = "macos")]
        if self.url.is_empty() && !self.local.is_empty() {
            cover = window.use_asset::<LocalCover>(&self.local, cx).flatten();
        }
        if cover.is_none() && !self.url.is_empty() {
            let join = if self.url.contains('?') { '&' } else { '?' };
            let url = format!("{}{join}vframe&offset=1", self.url);
            cover = window.use_asset::<RemoteImage<720>>(&url, cx).flatten();
        }
        div().size_full().when_some(cover, |v, c| {
            v.child(img(c).size_full().object_fit(ObjectFit::Cover))
        })
    }
}

/// Match PreviewImage.vue's 560 px fit height, integer tenths avoid zoom drift.
pub struct PhotoZoom(u8);

impl Default for PhotoZoom {
    fn default() -> Self {
        Self(10)
    }
}

impl PhotoZoom {
    pub fn adjust(&mut self, step: i8) {
        self.0 = self.0.saturating_add_signed(step).clamp(2, 30);
    }
    pub fn can_adjust(&self, step: i8) -> bool {
        (step < 0 && self.0 > 2) || (step > 0 && self.0 < 30)
    }
    pub fn dimensions(&self, width: u32, height: u32) -> (f32, f32, f32) {
        let (w, h) = if width == 0 || height == 0 {
            (560., 560.)
        } else {
            (width as f32, height as f32)
        };
        let fit = (560. / h).min(1.);
        let w = (w * fit).round().max(1.);
        let h = (h * fit).round().max(1.);
        let scale = f32::from(self.0) / 10.;
        (
            (w + 40.).max(900.),
            (w * scale).round().max(1.),
            (h * scale).round().max(1.),
        )
    }
}

pub fn file_icon(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "gif" | "jpg" | "jpeg" | "webp" => "icon-tupian2.png",
        "pdf" | "ppt" | "pptx" => "icon-PPT.png",
        "doc" | "docx" => "icon-Word.png",
        "xls" | "xlsx" => "icon-Excel.png",
        "zip" | "rar" | "7z" => "icon-RAR1.png",
        "mp3" | "wav" | "wmv" | "aac" => "icon-yinle.png",
        "mp4" | "mkv" | "rmvb" | "avi" | "flv" | "mov" => "icon-shipin.png",
        "txt" => "icon-qita.png",
        _ => "icon-weizhiwenjian.png",
    }
}

fn file_size(mut bytes: u64) -> String {
    for unit in ["B", "KB", "MB", "GB", "TB", "PB", "EB"] {
        if bytes < 1024 {
            return format!("{bytes}{unit}");
        }
        bytes = bytes / 1024 + u64::from(bytes % 1024 >= 512);
    }
    unreachable!()
}

fn file_title(name: &str) -> (&str, &str) {
    let split = name
        .rfind('.')
        .filter(|&i| i > 0 && name[i..].chars().count() <= 16)
        .unwrap_or(name.len());
    name.split_at(split)
}

pub fn file_card(
    item: &crate::model::AttachmentPreview,
    outgoing: Option<bool>,
) -> impl IntoElement + use<> {
    let name = crate::playback::save_name(&item.name);
    let (base, suffix) = file_title(&name);
    div()
        .w(px(260.))
        .max_w_full()
        .flex()
        .items_center()
        .gap(px(12.))
        .when_some(outgoing, |v, own| {
            v.p(px(12.))
                .rounded(px(8.))
                .when(own, |v| v.bg(rgb(0xd6e5f6)).rounded_tr(px(0.)))
                .when(!own, |v| v.bg(rgb(0xe8eaed)).rounded_tl(px(0.)))
        })
        .child(
            crate::electron_img(file_icon(&name))
                .size(px(32.))
                .flex_shrink_0(),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .flex()
                        .text_size(px(14.))
                        .text_color(rgb(0x1890ff))
                        .child(div().min_w(px(0.)).truncate().child(base.to_owned()))
                        .child(div().flex_shrink_0().child(suffix.to_owned())),
                )
                .child(
                    div()
                        .mt(px(4.))
                        .text_size(px(12.))
                        .text_color(rgb(0x999999))
                        .child(file_size(item.size)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_attributes_match_electron() {
        assert_eq!(file_title("版本.文档.DOCX"), ("版本.文档", ".DOCX"));
        assert_eq!(file_icon("版本.文档.DOCX"), "icon-Word.png");
        assert_eq!(file_title("无后缀"), ("无后缀", ""));
        assert_eq!(file_size(124672), "122KB");
        assert_eq!(file_size(1048576), "1MB");
    }
    #[test]
    fn thumbnail_rejects_invalid_bytes() {
        assert!(decode(b"broken", 180).is_none());
        assert!(decode(include_bytes!("../../assets/electron/logo.png"), 180).is_some());
    }
}
