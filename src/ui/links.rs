//! Keep display ranges in the original UTF-8 text. Only validated HTTP links
//! use the platform URL opener. Multi-select retains the color without a hitbox.
use gpui::{AnyElement, HighlightStyle, InteractiveText, StyledText, prelude::*, rgb};
use std::ops::Range;

fn links(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found = vec![];
    let mut offset = 0;
    while let Some(i) = text[offset..].find(['H', 'h']) {
        let start = offset + i;
        let rest = &text[start..];
        if !rest
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
            && !rest
                .get(..8)
                .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
        {
            offset = start + 1;
            continue;
        }
        let len = rest
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '<' | '>'
                            | '"'
                            | '“'
                            | '”'
                            | '，'
                            | '。'
                            | '！'
                            | '？'
                            | '、'
                            | '）'
                            | '》'
                            | '；'
                    )
            })
            .unwrap_or(rest.len());
        let candidate = rest[..len].trim_end_matches(['.', ',', '!', ';', ':']);
        let candidate = if candidate.ends_with(')')
            && candidate.matches(')').count() > candidate.matches('(').count()
        {
            &candidate[..candidate.len() - 1]
        } else {
            candidate
        };
        if !candidate.contains('\\')
            && let Some(url) = super::markdown::destination(candidate)
        {
            found.push((start..start + candidate.len(), url));
        }
        offset = start + len;
    }
    found
}
pub(super) fn plain(text: &str, interactive: bool, id: usize) -> AnyElement {
    let links = if text.contains("://") {
        links(text)
    } else {
        vec![]
    };
    if links.is_empty() {
        return text.to_owned().into_any_element();
    }
    let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    let styled =
        StyledText::new(text.to_owned()).with_highlights(ranges.iter().cloned().map(|range| {
            (
                range,
                HighlightStyle {
                    color: Some(rgb(0x1861df).into()),
                    ..Default::default()
                },
            )
        }));
    if !interactive {
        return styled.into_any_element();
    }
    InteractiveText::new(("text-link", id), styled)
        .on_click(ranges, move |i, _, cx| {
            cx.stop_propagation();
            cx.open_url(&urls[i]);
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_links_keep_utf8_offsets_and_leave_other_schemes_literal() {
        let text = "文档📘HTTPS://example.com/目录，好 (http://example.org/a(b)).\nfile:///tmp/abc javascript:alert(1) https://foo@bar.com";
        let found = links(text);
        assert_eq!(found.len(), 2);
        assert_eq!(&text[found[0].0.clone()], "HTTPS://example.com/目录");
        assert_eq!(&text[found[1].0.clone()], "http://example.org/a(b)");
        assert!(found[0].1.starts_with("https://example.com/"));
    }
}
