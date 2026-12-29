//! Native Markdown for AI output. HTML stays literal, links open through
//! GPUI, images use the same bounded NOS decoder as ordinary IM attachments.
use gpui::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, InteractiveText, StrikethroughStyle,
    StyledText, div, prelude::*, px, rgb, rgba,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub fn eligible(message: &nim::Message, bot: Option<&str>) -> bool {
    message.message_type == nim::MessageType::Text
        && (message.stream_config.is_some()
            || message
                .ai_config
                .as_ref()
                .is_some_and(|a| a.ai_status == nim::MessageAIStatus::Response)
            || (!message.is_self
                && bot == Some(message.sender_id.as_str())
                && message.topic_refer.is_some()))
}

pub(super) fn destination(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    match url.scheme() {
        "http" | "https"
            if url.has_host() && url.username().is_empty() && url.password().is_none() =>
        {
            Some(url.into())
        }
        "mailto" | "tel" if !url.path().is_empty() => Some(url.into()),
        _ => None,
    }
}

#[derive(Default)]
struct Inline {
    text: String,
    styles: Vec<(Range<usize>, HighlightStyle)>,
    links: Vec<(Range<usize>, String)>,
}

impl Inline {
    fn append(&mut self, s: &str, mut style: HighlightStyle, link: Option<&str>) {
        if s.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(s);
        let end = self.text.len();
        if let Some(url) = link {
            style.color = Some(rgb(0x2a6bf2).into());
            if let Some((range, last)) = self.links.last_mut()
                && last == url
                && range.end == start
            {
                range.end = end;
            } else {
                self.links.push((start..end, url.to_owned()));
            }
        }
        if style != HighlightStyle::default() {
            self.styles.push((start..end, style))
        }
    }
    fn element(self, id: usize, interactive: bool) -> AnyElement {
        let styled = StyledText::new(self.text).with_highlights(self.styles);
        if self.links.is_empty() || !interactive {
            return styled.into_any_element();
        }
        let (ranges, urls): (Vec<_>, Vec<_>) = self.links.into_iter().unzip();
        InteractiveText::new(("link", id), styled)
            .on_click(ranges, move |i, _, cx| {
                cx.stop_propagation();
                cx.open_url(&urls[i]);
            })
            .into_any_element()
    }
}

#[derive(Default)]
struct Paragraph {
    body: Inline,
    heading: usize,
    quote: bool,
    depth: usize,
    code: bool,
}
enum Block {
    Paragraph(Paragraph),
    Table(Vec<Vec<Inline>>),
    Rule,
    Photo(String),
}
#[derive(Default)]
struct Document {
    blocks: Vec<Block>,
    line: Inline,
    lists: Vec<Option<u64>>,
    heading: usize,
    quotes: usize,
    code: bool,
    table: Vec<Vec<Inline>>,
}

impl Document {
    fn flush(&mut self) {
        if self.line.text.is_empty() {
            return;
        }
        self.blocks.push(Block::Paragraph(Paragraph {
            body: std::mem::take(&mut self.line),
            heading: self.heading,
            quote: self.quotes > 0,
            depth: self.lists.len(),
            code: self.code,
        }));
    }
    fn parse(input: &str) -> Option<Vec<Block>> {
        if input.len() > 256 * 1024 {
            return None;
        }
        let mut doc = Self::default();
        let mut strong = 0usize;
        let mut emphasis = 0usize;
        let mut strike = 0usize;
        let mut link = None;
        let mut image: Option<String> = None;
        let mut alt = String::new();
        for (number, event) in Parser::new_ext(
            input,
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
        )
        .enumerate()
        {
            if number > 8192 || doc.blocks.len() > 1024 {
                return None;
            }
            if let Some(url) = image.as_ref() {
                match event {
                    Event::Text(s) | Event::Code(s) => alt.push_str(&s),
                    Event::End(TagEnd::Image) => {
                        if crate::sdk::is_nos_url(url) {
                            doc.flush();
                            doc.blocks.push(Block::Photo(image.take()?));
                        } else {
                            doc.line.append(
                                if alt.is_empty() { "[图片]" } else { &alt },
                                Default::default(),
                                destination(url).as_deref(),
                            );
                            image = None;
                        }
                        alt.clear();
                    }
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { level, .. } => {
                        doc.flush();
                        doc.heading = level as usize
                    }
                    Tag::BlockQuote(_) => {
                        doc.flush();
                        doc.quotes += 1
                    }
                    Tag::List(n) => {
                        doc.flush();
                        doc.lists.push(n)
                    }
                    Tag::Item => {
                        doc.flush();
                        if let Some(Some(n)) = doc.lists.last_mut() {
                            doc.line.text = format!("{n}.  ");
                            *n = n.saturating_add(1)
                        } else {
                            doc.line.text = "•  ".into()
                        }
                    }
                    Tag::CodeBlock(_) => {
                        doc.flush();
                        doc.code = true
                    }
                    Tag::Strong => strong += 1,
                    Tag::Emphasis => emphasis += 1,
                    Tag::Strikethrough => strike += 1,
                    Tag::Link { dest_url, .. } => link = destination(&dest_url),
                    Tag::Image { dest_url, .. } => image = Some(dest_url.to_string()),
                    Tag::Table(_) => doc.flush(),
                    Tag::TableRow | Tag::TableHead => doc.table.push(Vec::new()),
                    _ => {}
                },
                Event::End(tag) => match tag {
                    TagEnd::Paragraph | TagEnd::Item | TagEnd::HtmlBlock => doc.flush(),
                    TagEnd::Heading(_) => {
                        doc.flush();
                        doc.heading = 0
                    }
                    TagEnd::BlockQuote(_) => {
                        doc.flush();
                        doc.quotes = doc.quotes.saturating_sub(1)
                    }
                    TagEnd::List(_) => {
                        doc.flush();
                        doc.lists.pop();
                    }
                    TagEnd::CodeBlock => {
                        doc.line.text = doc.line.text.trim_end_matches('\n').into();
                        doc.flush();
                        doc.code = false
                    }
                    TagEnd::Strong => strong = strong.saturating_sub(1),
                    TagEnd::Emphasis => emphasis = emphasis.saturating_sub(1),
                    TagEnd::Strikethrough => strike = strike.saturating_sub(1),
                    TagEnd::Link => link = None,
                    TagEnd::TableCell => doc.table.last_mut()?.push(std::mem::take(&mut doc.line)),
                    TagEnd::Table => doc
                        .blocks
                        .push(Block::Table(std::mem::take(&mut doc.table))),
                    _ => {}
                },
                Event::Text(ref s)
                | Event::Html(ref s)
                | Event::InlineHtml(ref s)
                | Event::Code(ref s) => {
                    let code = matches!(event, Event::Code(_));
                    doc.line.append(
                        s,
                        HighlightStyle {
                            color: code.then(|| rgb(0xb91c1c).into()),
                            background_color: code.then(|| rgba(0x1f293714).into()),
                            font_weight: (strong > 0).then_some(FontWeight::BOLD),
                            font_style: (emphasis > 0).then_some(FontStyle::Italic),
                            strikethrough: (strike > 0).then_some(StrikethroughStyle {
                                thickness: px(1.),
                                color: None,
                            }),
                            ..Default::default()
                        },
                        link.as_deref(),
                    );
                }
                Event::Rule => {
                    doc.flush();
                    doc.blocks.push(Block::Rule)
                }
                Event::HardBreak | Event::SoftBreak => doc.line.text.push('\n'),
                _ => {}
            }
        }
        doc.flush();
        (!doc.blocks.is_empty()).then_some(doc.blocks)
    }
}

pub fn render(input: &str, interactive: bool) -> AnyElement {
    let Some(blocks) = Document::parse(input) else {
        return input.to_owned().into_any_element();
    };
    div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .max_w_full()
        .text_size(px(14.))
        .line_height(px(22.4))
        .gap(px(8.))
        .children(blocks.into_iter().enumerate().map(|(i, block)| {
            match block {
                Block::Paragraph(p) if p.code => div()
                    .id(("markdown-code", i))
                    .max_w_full()
                    .overflow_x_scroll()
                    .bg(rgb(0x0d1117))
                    .text_color(rgb(0xc9d1d9))
                    .text_size(px(13.3))
                    .line_height(px(20.))
                    .rounded(px(6.))
                    .p(px(12.))
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .font_family("Menlo")
                            .child(p.body.text),
                    )
                    .into_any_element(),
                Block::Paragraph(p) => {
                    let size = [14., 20.3, 18.2, 16.52, 15.12, 14., 14.][p.heading.min(6)];
                    div()
                        .max_w_full()
                        .min_w(px(0.))
                        .ml(px(22. * p.depth.saturating_sub(1).min(8) as f32))
                        .when(p.heading > 0, |v| {
                            v.text_color(rgb(0x111827))
                                .text_size(px(size))
                                .line_height(px(size * 1.4))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(p.heading == 1, |v| {
                            v.pb(px(8.)).border_b_1().border_color(rgb(0xe5e7eb))
                        })
                        .when(p.quote, |v| {
                            v.border_l_4()
                                .border_color(rgb(0x2f80ed))
                                .px(px(12.))
                                .py(px(8.))
                                .bg(rgb(0xf6f8fa))
                                .text_color(rgb(0x4b5563))
                        })
                        .child(p.body.element(i, interactive))
                        .into_any_element()
                }
                Block::Table(rows) => div()
                    .id(("markdown-table", i))
                    .max_w_full()
                    .overflow_x_scroll()
                    .children(rows.into_iter().enumerate().map(|(j, row)| {
                        div()
                            .id(("table-row", j))
                            .flex()
                            .children(row.into_iter().enumerate().map(|(k, cell)| {
                                div()
                                    .w(px(156.))
                                    .flex_shrink_0()
                                    .border_1()
                                    .border_color(rgb(0xd0d7de))
                                    .px(px(10.))
                                    .py(px(6.))
                                    .when(j == 0, |v| {
                                        v.bg(rgb(0xf6f8fa)).font_weight(FontWeight::SEMIBOLD)
                                    })
                                    .child(cell.element(k, interactive))
                            }))
                    }))
                    .into_any_element(),
                Block::Rule => div()
                    .w_full()
                    .h(px(1.))
                    .bg(rgb(0xd0d7de))
                    .into_any_element(),
                Block::Photo(url) => div()
                    .max_w_full()
                    .w(px(300.))
                    .h(px(180.))
                    .child(super::media::Photo {
                        url,
                        local: String::new(),
                        large: false,
                    })
                    .into_any_element(),
            }
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_routing_respects_message_type_and_sender() {
        let mut m = nim::Message {
            message_type: nim::MessageType::Text,
            sender_id: "alice".into(),
            topic_refer: Some(Default::default()),
            ..Default::default()
        };
        assert!(!eligible(&m, Some("bot")));
        m.sender_id = "bot".into();
        assert!(eligible(&m, Some("bot")));
        m.is_self = true;
        assert!(!eligible(&m, Some("bot")));
        m.stream_config = Some(Default::default());
        assert!(eligible(&m, None));
        m.stream_config = None;
        m.ai_config = Some(nim::MessageAIConfig {
            ai_status: nim::MessageAIStatus::Response,
            ..Default::default()
        });
        assert!(eligible(&m, None));
        m.message_type = nim::MessageType::Image;
        assert!(!eligible(&m, None));
    }
    #[test]
    fn unicode_styles_and_links_are_nonoverlapping_and_plain_html_stays_text() {
        let text = "# 标题\n\n**粗 *斜体🙂*** ~~删除~~ [访问](https://example.org/) [拒绝](javascript:alert)\n\n> 引用\n\n|甲|乙|\n|-|-|\n|1|2|\n\n~~~rust\n测试\n~~~\n\n![本地](file:///tmp/a)\n\n<script>test</script>";
        let blocks = Document::parse(text).unwrap();
        let Block::Paragraph(p) = &blocks[0] else {
            panic!()
        };
        assert_eq!(p.heading, 1);
        let Block::Paragraph(p) = &blocks[1] else {
            panic!()
        };
        assert_eq!(p.body.text, "粗 斜体🙂 删除 访问 拒绝");
        assert_eq!(p.body.links.len(), 1);
        assert_eq!(&p.body.text[p.body.links[0].0.clone()], "访问");
        assert!(p.body.styles.windows(2).all(|p| p[0].0.end <= p[1].0.start));
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b,Block::Table(t) if t.len()==2&&t[0].len()==2))
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b,Block::Paragraph(p) if p.quote))
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b,Block::Paragraph(p) if p.code))
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b,Block::Paragraph(p) if p.body.text.contains("<script>")))
        );
        assert!(!blocks.iter().any(|b| matches!(b, Block::Photo(_))));
        assert!(destination("data:text/html,abc").is_none());
        assert!(destination("https://example.com@other.example").is_none());
        assert!(destination("tel:12345").is_some());
    }
}
