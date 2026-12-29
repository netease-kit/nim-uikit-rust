//! Same palette, signed UTF-16 account hash and two-character fallback as Avatar.vue.
use super::media::RemoteImage;
use gpui::{App, ObjectFit, Window, div, img, prelude::*, px, rgb};
use unicode_segmentation::UnicodeSegmentation;

fn color(id: &str) -> u32 {
    let palette = [
        0x60cfa7, 0x53c3f3, 0x537ff4, 0x854fe2, 0xbe65d9, 0xe9749d, 0xf9b751,
    ];
    let hash = id
        .encode_utf16()
        .fold(0i32, |n, c| n.wrapping_mul(31).wrapping_add(c as i32));
    palette[(hash.unsigned_abs() as usize) % palette.len()]
}
fn initials(name: &str) -> &str {
    let start = name
        .grapheme_indices(true)
        .rev()
        .nth(1)
        .map(|(i, _)| i)
        .unwrap_or(0);
    &name[start..]
}

#[derive(IntoElement)]
pub struct Avatar {
    id: String,
    name: String,
    url: Option<String>,
    diameter: f32,
}
pub fn avatar(id: &str, name: &str, url: Option<&str>, diameter: f32) -> Avatar {
    Avatar {
        id: id.into(),
        name: name.into(),
        url: url.filter(|url| !url.is_empty()).map(str::to_owned),
        diameter,
    }
}
impl RenderOnce for Avatar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = px(self.diameter);
        let source = self.url.as_ref().and_then(|url| {
            if let Some(index) = crate::contacts::TEAM_AVATARS.iter().position(|v| v == url) {
                return Some(crate::electron_image_source(&format!(
                    "groupAvatar{}.png",
                    index + 1
                )));
            }
            window
                .use_asset::<RemoteImage<180>>(url, cx)
                .flatten()
                .map(Into::into)
        });
        let name = if self.name.trim().is_empty() {
            &self.id
        } else {
            self.name.trim()
        };
        div()
            .size(size)
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(color(&self.id)))
            .text_color(rgb(0xffffff))
            .text_size(px(if self.diameter >= 60. { 20. } else { 12. }))
            .child(if let Some(source) = source {
                img(source)
                    .size(size)
                    .object_fit(ObjectFit::Cover)
                    .rounded_full()
                    .into_any_element()
            } else {
                div().child(initials(name).to_owned()).into_any_element()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_preserves_graphemes_and_stable_palette() {
        assert_eq!(initials("张小明"), "小明");
        assert_eq!(initials("A👨‍👩‍👧‍👦林"), "👨‍👩‍👧‍👦林");
        assert_eq!(initials("单"), "单");
        assert_eq!(color("a"), 0xf9b751);
    }
}
