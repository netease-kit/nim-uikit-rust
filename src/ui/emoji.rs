//! Keep the original token for editing and copying. The numeric icon suffix
//! is also the quick-comment index on the Electron wire.
use gpui::{AnyElement, Image, ImageFormat, div, img, prelude::*, px};
use std::sync::{Arc, OnceLock};

pub const LIKE: u32 = 45;

pub struct Face {
    pub index: u32,
    pub token: &'static str,
    image: Arc<Image>,
}

impl Face {
    pub fn icon(&self, size: f32) -> gpui::Img {
        img(self.image.clone()).size(px(size)).flex_shrink_0()
    }
}

pub fn faces() -> &'static [Face] {
    static FACES: OnceLock<Vec<Face>> = OnceLock::new();
    macro_rules! faces {
        ($(($index:literal, $token:literal)),+ $(,)?) => {
            vec![$(Face {
                index: $index,
                token: $token,
                image: Arc::new(Image::from_bytes(ImageFormat::Png,
                    include_bytes!(concat!("../../assets/electron/icon-a-", stringify!($index), ".png")).to_vec())),
            }),+]
        }
    }
    FACES.get_or_init(|| {
        faces![
            (1, "[大笑]"),
            (2, "[开心]"),
            (3, "[色]"),
            (4, "[酷]"),
            (5, "[奸笑]"),
            (6, "[亲]"),
            (7, "[伸舌头]"),
            (8, "[眯眼]"),
            (9, "[可爱]"),
            (10, "[鬼脸]"),
            (11, "[偷笑]"),
            (12, "[喜悦]"),
            (13, "[狂喜]"),
            (14, "[惊讶]"),
            (15, "[流泪]"),
            (16, "[流汗]"),
            (17, "[天使]"),
            (18, "[笑哭]"),
            (19, "[尴尬]"),
            (20, "[惊恐]"),
            (21, "[大哭]"),
            (22, "[烦躁]"),
            (23, "[恐怖]"),
            (24, "[两眼冒星]"),
            (25, "[害羞]"),
            (26, "[睡着]"),
            (27, "[冒星]"),
            (28, "[口罩]"),
            (29, "[OK]"),
            (30, "[好吧]"),
            (31, "[鄙视]"),
            (32, "[难受]"),
            (33, "[不屑]"),
            (34, "[不舒服]"),
            (35, "[愤怒]"),
            (36, "[鬼怪]"),
            (37, "[发怒]"),
            (38, "[生气]"),
            (39, "[不高兴]"),
            (40, "[皱眉]"),
            (41, "[心碎]"),
            (42, "[心动]"),
            (43, "[好的]"),
            (44, "[低级]"),
            (45, "[赞]"),
            (46, "[鼓掌]"),
            (47, "[给力]"),
            (48, "[打你]"),
            (49, "[阿弥陀佛]"),
            (50, "[拜拜]"),
            (51, "[第一]"),
            (52, "[拳头]"),
            (53, "[手掌]"),
            (54, "[剪刀]"),
            (55, "[招手]"),
            (56, "[不要]"),
            (57, "[举着]"),
            (58, "[思考]"),
            (59, "[猪头]"),
            (60, "[不听]"),
            (61, "[不看]"),
            (62, "[不说]"),
            (63, "[猴子]"),
            (64, "[炸弹]"),
            (65, "[睡觉]"),
            (66, "[筋斗云]"),
            (67, "[火箭]"),
            (68, "[救护车]"),
            (70, "[便便]"),
            (71, "[眼睛]"),
        ]
    })
}

pub fn face(index: u32) -> Option<&'static Face> {
    faces().iter().find(|face| face.index == index)
}

fn tokens(text: &str) -> Vec<(&str, Option<&'static Face>)> {
    let mut result = Vec::new();
    let mut start = 0;
    for (pos, _) in text.match_indices('[') {
        if let Some(emoji) = faces()
            .iter()
            .find(|face| text[pos..].starts_with(face.token))
        {
            if start < pos {
                result.push((&text[start..pos], None));
            }
            result.push((emoji.token, Some(emoji)));
            start = pos + emoji.token.len();
        }
    }
    if start < text.len() {
        result.push((&text[start..], None));
    }
    result
}

pub fn preview(text: &str) -> AnyElement {
    if !text.contains('[') {
        return text.to_owned().into_any_element();
    }
    let parts = tokens(text);
    if !parts.iter().any(|(_, face)| face.is_some()) {
        return text.to_owned().into_any_element();
    }
    div()
        .flex()
        .items_center()
        .overflow_hidden()
        .max_w_full()
        .children(parts.into_iter().take(40).map(|(text, face)| {
            match face {
                Some(face) => face.icon(16.).into_any_element(),
                None => div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(text.to_owned())
                    .into_any_element(),
            }
        }))
        .into_any_element()
}

pub fn message(text: &str) -> AnyElement {
    rich_message(text, true, 0)
}

pub fn rich_message(text: &str, interactive: bool, offset: usize) -> AnyElement {
    if !text.contains('[') {
        return super::links::plain(text, interactive, offset);
    }
    let parts = tokens(text);
    if !parts.iter().any(|(_, face)| face.is_some()) {
        return super::links::plain(text, interactive, offset);
    }
    let mut position = offset;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .max_w_full()
        .children(parts.into_iter().map(|(part, face)| {
            let id = position;
            position += part.len();
            match face {
                Some(face) => face.icon(22.).mx(px(2.)).into_any_element(),
                None => div()
                    .min_w(px(0.))
                    .child(super::links::plain(part, interactive, id))
                    .into_any_element(),
            }
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_text_is_lossless_and_indices_match_electron() {
        assert_eq!(face(LIKE).unwrap().token, "[赞]");
        assert!(face(69).is_none());
        let original = "甲[未知][笑哭][赞]🙂\n乙";
        let parts = tokens(original);
        assert_eq!(parts.iter().map(|p| p.0).collect::<String>(), original);
        assert_eq!(
            parts
                .iter()
                .filter_map(|p| p.1.map(|f| f.index))
                .collect::<Vec<_>>(),
            [18, 45]
        );
        for face in faces() {
            assert_eq!(tokens(face.token)[0].1.unwrap().index, face.index);
        }
    }
}
