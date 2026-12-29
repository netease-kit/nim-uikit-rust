use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, SharedString, Style,
    TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, div, fill,
    point, prelude::*, px, relative, rgba, size,
};
use unicode_segmentation::*;

actions!(
    text_input,
    [
        Undo,
        Redo,
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        StartOfDocument,
        EndOfDocument,
        SelectToStart,
        SelectToEnd,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToHome,
        Up,
        Down,
        SelectUp,
        SelectDown,
        InsertNewline,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
    ]
);

struct Snapshot {
    content: SharedString,
    selection: Range<usize>,
    reversed: bool,
}

#[derive(Default)]
struct Edits {
    undo: std::collections::VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    typing: Option<(usize, std::time::Instant)>,
}

pub struct RuneTextInput {
    edits: Edits,
    private: bool,
    font_size: Pixels,
    line_height: Pixels,
    auto_rows: Option<(usize, usize)>,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<Vec<WrappedLine>>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    masked: bool,
    multiline: bool,
    max_length: Option<usize>,
    digits_only: bool,
    scroll: Point<Pixels>,
    reveal_cursor: bool,
}

impl RuneTextInput {
    pub fn new(
        initial: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let content = initial.into();
        let cursor = content.len();
        Self {
            edits: Edits::default(),
            private: false,
            font_size: px(14.),
            line_height: px(22.),
            auto_rows: None,
            focus_handle: cx.focus_handle().tab_stop(true),
            content,
            placeholder: placeholder.into(),
            selected_range: cursor..cursor,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            masked: false,
            multiline: false,
            max_length: None,
            digits_only: false,
            scroll: Point::default(),
            reveal_cursor: true,
        }
    }

    pub fn new_masked(
        initial: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut input = Self::new(initial, placeholder, cx);
        input.private = true;
        input.masked = true;
        input
    }

    pub fn with_font_size(mut self, size: Pixels) -> Self {
        self.font_size = size;
        self
    }
    pub fn private(mut self) -> Self {
        self.private = true;
        self
    }
    pub fn clear_edits(&mut self) {
        self.edits = Edits::default();
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
            reversed: self.selection_reversed,
        }
    }
    fn save_edit(&mut self, range: &Range<usize>, text: &str, ime: bool) {
        if self.private
            || self.marked_range.is_some()
            || (!ime && &self.content[range.clone()] == text)
        {
            return;
        }
        self.edits.redo.clear();
        let typing =
            !ime && range.is_empty() && text.chars().count() == 1 && !text.trim().is_empty();
        let merge = typing
            && self.edits.typing.is_some_and(|(pos, at)| {
                pos == range.start && at.elapsed() < std::time::Duration::from_millis(750)
            });
        self.edits.typing = typing.then(|| (range.start + text.len(), std::time::Instant::now()));
        if !merge {
            self.edits.undo.push_back(self.snapshot());
            let mut bytes = self
                .edits
                .undo
                .iter()
                .map(|s| s.content.len())
                .sum::<usize>();
            while self.edits.undo.len() > 100 || bytes > 512 * 1024 {
                let Some(old) = self.edits.undo.pop_front() else {
                    break;
                };
                bytes -= old.content.len();
            }
        }
    }
    fn restore(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        self.edits.typing = None;
        self.content = snapshot.content;
        self.selected_range = snapshot.selection;
        self.selection_reversed = snapshot.reversed;
        self.reveal_cursor = true;
        self.last_layout = None;
        cx.notify();
    }
    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_composing()
            && let Some(previous) = self.edits.undo.pop_back()
        {
            self.edits.redo.push(self.snapshot());
            self.restore(previous, cx);
        }
    }
    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_composing()
            && let Some(next) = self.edits.redo.pop()
        {
            self.edits.undo.push_back(self.snapshot());
            self.restore(next, cx);
        }
    }

    /// Size a textarea from shaped visual lines, including soft wraps. Once
    /// the maximum is reached, the existing caret and scroll logic takes over.
    pub fn with_auto_rows(mut self, min: usize, max: usize, height: Pixels) -> Self {
        let min = min.max(1);
        self.auto_rows = Some((min, max.max(min)));
        self.line_height = height.max(px(1.));
        self
    }

    pub fn with_digits(mut self, limit: usize) -> Self {
        self.digits_only = true;
        self.max_length = Some(limit);
        let filtered = self.normalized(&self.content, 0..self.content.len());
        self.selected_range = filtered.len()..filtered.len();
        self.content = filtered.into();
        self
    }
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.max_length = Some(limit);
        self
    }

    pub fn is_composing(&self) -> bool {
        self.marked_range.is_some()
    }

    pub(crate) fn represents(&self, value: &str) -> bool {
        self.value() == self.normalized(value, 0..self.content.len())
    }

    fn normalized(&self, text: &str, replaced: Range<usize>) -> String {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = if self.multiline {
            text
        } else {
            text.replace('\n', " ")
        };
        let text = if self.digits_only {
            text.chars().filter(char::is_ascii_digit).collect()
        } else {
            text
        };
        if let Some(limit) = self.max_length {
            let kept = self.content[..replaced.start].graphemes(true).count()
                + self.content[replaced.end..].graphemes(true).count();
            return text
                .graphemes(true)
                .take(limit.saturating_sub(kept))
                .collect();
        }
        text
    }

    pub fn placeholder(&self) -> &str {
        super::i18n::t(&self.placeholder)
    }
    pub fn set_placeholder(&mut self, value: String, cx: &mut Context<Self>) {
        if self.placeholder.as_ref() != value {
            self.placeholder = value.into();
            cx.notify();
        }
    }
    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn caret(&self) -> Option<usize> {
        (self.selected_range.is_empty() && !self.is_composing()).then_some(self.selected_range.end)
    }

    pub fn is_masked(&self) -> bool {
        self.masked
    }

    pub fn set_masked(&mut self, masked: bool, cx: &mut Context<Self>) {
        self.masked = masked;
        cx.notify();
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.clear_edits();
        self.content = self.normalized(&value.into(), 0..self.content.len()).into();
        self.reveal_cursor = true;
        self.scroll = Point::default();
        let cursor = self.content.len();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.start, cx)
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), cx);
        } else {
            self.move_to(self.selected_range.end, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
        self.select_to(self.content.len(), cx)
    }

    fn paragraph(&self, offset: usize) -> Range<usize> {
        let start = self.content[..offset].rfind('\n').map_or(0, |i| i + 1);
        let end = self.content[offset..]
            .find('\n')
            .map_or(self.content.len(), |i| offset + i);
        start..end
    }

    fn word_at(&self, offset: usize) -> Range<usize> {
        if self.masked {
            return 0..self.content.len();
        }
        self.content
            .split_word_bound_indices()
            .map(|(start, segment)| start..start + segment.len())
            .find(|r| r.contains(&offset) || r.end == self.content.len())
            .unwrap_or(0..0)
    }

    fn word_edge(&self, forward: bool) -> usize {
        let offset = self.cursor_offset();
        if self.masked {
            return if forward { self.content.len() } else { 0 };
        }
        let mut words = self
            .content
            .split_word_bound_indices()
            .filter(|(_, segment)| !segment.trim().is_empty());
        if forward {
            words
                .find_map(|(start, s)| (start + s.len() > offset).then_some(start + s.len()))
                .unwrap_or(self.content.len())
        } else {
            words
                .rev()
                .find_map(|(start, _)| (start < offset).then_some(start))
                .unwrap_or(0)
        }
    }

    fn delete_to(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(to, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn vertical(&mut self, delta: f32, extend: bool, cx: &mut Context<Self>) {
        if !self.multiline {
            return;
        }
        let (Some(lines), Some(bounds)) = (&self.last_layout, self.last_bounds) else {
            return;
        };
        let height = self.line_height;
        let (x, y) = self.position_for_display_offset(
            lines,
            self.display_offset(self.cursor_offset()),
            height,
        );
        let next = y + height * (delta + 0.5);
        let offset = if next < px(0.) {
            0
        } else {
            self.index_for_mouse_position(bounds.origin + point(x, next))
        };
        if extend {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    fn insert_newline(&mut self, _: &InsertNewline, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", window, cx);
        }
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_boundary(self.cursor_offset()), cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_boundary(self.cursor_offset()), cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle);
        self.is_selecting = true;
        let offset = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(offset, cx);
        } else if event.click_count >= 2 {
            let range = if event.click_count == 2 {
                self.word_at(offset)
            } else {
                self.paragraph(offset)
            };
            self.move_to(range.start, cx);
            self.select_to(range.end, cx);
        } else {
            self.move_to(offset, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), cx);
        }
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.masked && !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }
    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.masked && !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.edits.typing = None;
        self.selection_reversed = false;
        self.reveal_cursor = true;
        self.selected_range = offset..offset;
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.edits.typing = None;
        self.reveal_cursor = true;
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(index, _)| (index > offset).then_some(index))
            .unwrap_or(self.content.len())
    }

    fn offset_from_utf16(text: &str, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for character in text.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += character.len_utf16();
            utf8_offset += character.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for character in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += character.len_utf8();
            utf16_offset += character.len_utf16();
        }
        utf16_offset
    }

    pub(crate) fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        Self::offset_from_utf16(&self.content, range.start)
            ..Self::offset_from_utf16(&self.content, range.end.max(range.start))
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(lines)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        let line_height = self.line_height;
        let local = point(position.x - bounds.left(), position.y - bounds.top());
        let mut y = px(0.);
        let mut offset = 0;
        for line in lines {
            let height = line.size(line_height).height;
            if local.y < y + height {
                let point = point(local.x, local.y - y);
                let index = line
                    .closest_index_for_position(point, line_height)
                    .unwrap_or_else(|index| index);
                return self.content_offset_from_display(offset + index);
            }
            offset += line.len() + 1;
            y += height;
        }
        self.content.len()
    }

    fn display_offset(&self, offset: usize) -> usize {
        if !self.masked {
            return offset;
        }
        self.content[..offset].graphemes(true).count() * "•".len()
    }

    fn content_offset_from_display(&self, offset: usize) -> usize {
        if !self.masked {
            return self
                .content
                .floor_char_boundary(offset.min(self.content.len()));
        }
        let count = offset / "•".len();
        self.content
            .grapheme_indices(true)
            .nth(count)
            .map(|(index, _)| index)
            .unwrap_or(self.content.len())
    }

    fn x_for_line_index(line: &WrappedLine, index: usize) -> Pixels {
        for run in line.runs() {
            for glyph in &run.glyphs {
                if glyph.index >= index {
                    return glyph.position.x;
                }
            }
        }
        line.width()
    }

    fn row_starts(line: &WrappedLine) -> Vec<usize> {
        let mut starts = vec![0];
        for boundary in line.wrap_boundaries() {
            if let Some(run) = line.runs().get(boundary.run_ix)
                && let Some(glyph) = run.glyphs.get(boundary.glyph_ix)
                && starts.last().copied() != Some(glyph.index)
            {
                starts.push(glyph.index);
            }
        }
        starts
    }

    fn position_for_line_offset(
        line: &WrappedLine,
        offset: usize,
        line_height: Pixels,
    ) -> (Pixels, Pixels) {
        let starts = Self::row_starts(line);
        let row = starts
            .iter()
            .enumerate()
            .rev()
            .find_map(|(row, start)| (*start <= offset).then_some(row))
            .unwrap_or(0);
        let row_start = starts[row];
        let x = Self::x_for_line_index(line, offset).max(Self::x_for_line_index(line, row_start))
            - Self::x_for_line_index(line, row_start);
        (x, line_height * row as f32)
    }

    fn position_for_display_offset(
        &self,
        lines: &[WrappedLine],
        offset: usize,
        line_height: Pixels,
    ) -> (Pixels, Pixels) {
        let mut y = px(0.);
        let mut line_start = 0;
        for line in lines {
            let line_end = line_start + line.len();
            if offset <= line_end {
                let (x, row_y) = Self::position_for_line_offset(
                    line,
                    offset.saturating_sub(line_start),
                    line_height,
                );
                return (x, y + row_y);
            }
            line_start = line_end + 1;
            y += line.size(line_height).height;
        }
        let y = if y > line_height {
            y - line_height
        } else {
            px(0.)
        };
        let last = lines.last();
        (
            last.map(|line| line.width()).unwrap_or(px(0.)),
            y + last
                .map(|line| {
                    let rows = Self::row_starts(line).len();
                    line_height * (rows.saturating_sub(1)) as f32
                })
                .unwrap_or(px(0.)),
        )
    }

    fn reset(&mut self) {
        self.content = "".into();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.last_layout = None;
        self.last_bounds = None;
        self.is_selecting = false;
    }
}

impl EntityInputHandler for RuneTextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let new_text = self.normalized(new_text, range.clone());
        self.save_edit(&range, &new_text, false);
        self.reveal_cursor = true;
        self.selection_reversed = false;
        self.content =
            (self.content[0..range.start].to_owned() + &new_text + &self.content[range.end..])
                .into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.marked_range.take();
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let new_text = self.normalized(new_text, range.clone());
        self.save_edit(&range, &new_text, true);
        self.reveal_cursor = true;
        self.selection_reversed = false;
        self.content =
            (self.content[0..range.start].to_owned() + &new_text + &self.content[range.end..])
                .into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        self.selected_range = new_selected_range_utf16
            .as_ref()
            .map(|selection| {
                let start = Self::offset_from_utf16(&new_text, selection.start);
                let end = Self::offset_from_utf16(&new_text, selection.end);
                range.start + start..range.start + end.max(start)
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());

        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let lines = self.last_layout.as_ref()?;
        let line_height = self.line_height;
        let bounds = self.last_bounds.unwrap_or(bounds);
        let start = self.display_offset(self.range_from_utf16(&range_utf16).start);
        let end = self.display_offset(self.range_from_utf16(&range_utf16).end);
        let (start_x, start_y) = self.position_for_display_offset(lines, start, line_height);
        let (end_x, end_y) = self.position_for_display_offset(lines, end, line_height);
        Some(Bounds::from_corners(
            point(bounds.left() + start_x, bounds.top() + start_y),
            point(
                bounds.left() + end_x.max(start_x + px(1.0)),
                bounds.top() + end_y + line_height,
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        cursor_point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        self.last_bounds?;
        Some(self.offset_to_utf16(self.index_for_mouse_position(cursor_point)))
    }
}

struct RuneTextElement {
    input: Entity<RuneTextInput>,
}

struct PrepaintState {
    scroll: Point<Pixels>,
    lines: Vec<WrappedLine>,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
}

impl IntoElement for RuneTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for RuneTextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let input = self.input.read(cx);
        if let Some((min, max)) = input.auto_rows {
            let content = input.content.clone();
            let line_height = input.line_height;
            let font_size = input.font_size;
            let text_style = window.text_style();
            let run = TextRun {
                len: content.len(),
                font: text_style.font(),
                color: text_style.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let layout = window.request_measured_layout(style, move |known, space, window, _| {
                let width = known.width.or(match space.width {
                    gpui::AvailableSpace::Definite(w) => Some(w),
                    _ => None,
                });
                let min_height = line_height * min as f32;
                let height = if content.is_empty() {
                    min_height
                } else {
                    let lines = window
                        .text_system()
                        .shape_text(
                            content.clone(),
                            font_size,
                            std::slice::from_ref(&run),
                            width.map(|w| (w - px(2.)).max(px(1.))),
                            None,
                        )
                        .unwrap_or_default();
                    lines
                        .iter()
                        .fold(px(0.), |sum, l| sum + l.size(line_height).height)
                        .clamp(min_height, line_height * max as f32)
                };
                size(width.unwrap_or_default(), height)
            });
            return (layout, ());
        }
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let style = window.text_style();
        let (display_text, text_color) = if content.is_empty() {
            (
                input.placeholder().to_owned().into(),
                gpui::rgb(0xc0c4cc).into(),
            )
        } else if input.masked {
            (
                "•".repeat(content.graphemes(true).count()).into(),
                style.color,
            )
        } else {
            (content, style.color)
        };
        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if !input.masked {
            if let Some(marked_range) = input.marked_range.as_ref() {
                vec![
                    TextRun {
                        len: marked_range.start,
                        ..run.clone()
                    },
                    TextRun {
                        len: marked_range.end - marked_range.start,
                        underline: Some(UnderlineStyle {
                            color: Some(run.color),
                            thickness: px(1.0),
                            wavy: false,
                        }),
                        ..run.clone()
                    },
                    TextRun {
                        len: display_text.len() - marked_range.end,
                        ..run
                    },
                ]
                .into_iter()
                .filter(|run| run.len > 0)
                .collect::<Vec<_>>()
            } else {
                vec![run]
            }
        } else {
            vec![run]
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let lines = window
            .text_system()
            .shape_text(
                display_text,
                font_size,
                &runs,
                input
                    .multiline
                    .then_some((bounds.size.width - px(2.)).max(px(1.))),
                None,
            )
            .unwrap_or_default();
        let line_height = window.line_height();
        let display_cursor = input.display_offset(input.cursor_offset());
        let (cursor_x, cursor_y) =
            input.position_for_display_offset(&lines, display_cursor, line_height);
        let mut scroll = input.scroll;
        let height = lines
            .iter()
            .fold(px(0.), |sum, l| sum + l.size(line_height).height);
        if input.multiline {
            scroll.y = scroll.y.min((height - bounds.size.height).max(px(0.)));
            if input.reveal_cursor || input.last_bounds.is_none_or(|b| b.size != bounds.size) {
                scroll.y = scroll
                    .y
                    .min(cursor_y)
                    .max(cursor_y + line_height - bounds.size.height)
                    .max(px(0.));
            }
        } else {
            let width = lines.first().map_or(px(0.), |line| line.width());
            scroll.x = scroll
                .x
                .min(cursor_x)
                .max(cursor_x + px(1.) - bounds.size.width)
                .min(width + px(1.) - bounds.size.width)
                .max(px(0.));
        }
        let bounds = Bounds::new(bounds.origin - scroll, bounds.size);
        let cursor = if input.selected_range.is_empty() {
            Some(fill(
                Bounds::new(
                    point(bounds.left() + cursor_x, bounds.top() + cursor_y),
                    size(px(1.), line_height),
                ),
                gpui::rgb(super::COLOR_BLUE),
            ))
        } else {
            None
        };
        let display_start = input.display_offset(input.selected_range.start);
        let display_end = input.display_offset(input.selected_range.end);
        let mut selection = Vec::new();
        if display_start < display_end {
            let mut line_start = 0;
            let mut y = px(0.);
            for line in &lines {
                let line_end = line_start + line.len();
                let starts = RuneTextInput::row_starts(line);
                for (row, row_start) in starts.iter().enumerate() {
                    let row_end = starts.get(row + 1).copied().unwrap_or(line.len());
                    let start = display_start.max(line_start + *row_start);
                    let end = display_end.min(line_start + row_end);
                    if start < end {
                        let origin = RuneTextInput::x_for_line_index(line, *row_start);
                        let x1 = RuneTextInput::x_for_line_index(line, start - line_start) - origin;
                        let x2 = RuneTextInput::x_for_line_index(line, end - line_start) - origin;
                        let row_y = y + window.line_height() * row as f32;
                        selection.push(fill(
                            Bounds::from_corners(
                                point(bounds.left() + x1, bounds.top() + row_y),
                                point(
                                    bounds.left() + x2.max(x1 + px(1.0)),
                                    bounds.top() + row_y + window.line_height(),
                                ),
                            ),
                            rgba(0x3311ff30),
                        ));
                    }
                }
                line_start = line_end + 1;
                y += line.size(window.line_height()).height;
            }
        }
        PrepaintState {
            scroll,
            lines: lines.to_vec(),
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        for selection in prepaint.selection.drain(..) {
            window.paint_quad(selection);
        }
        let line_height = window.line_height();
        let bounds = Bounds::new(bounds.origin - prepaint.scroll, bounds.size);
        let mut y = bounds.top();
        for line in &prepaint.lines {
            line.paint(
                point(bounds.left(), y),
                line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .unwrap();
            y += line.size(line_height).height;
        }
        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }
        self.input.update(cx, |input, _cx| {
            input.scroll = prepaint.scroll;
            input.reveal_cursor = false;
            input.last_layout = Some(std::mem::take(&mut prepaint.lines));
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for RuneTextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .when(self.auto_rows.is_none(), |v| v.flex_1())
            .when(self.auto_rows.is_some(), |v| v.flex_none().w_full())
            .min_w(px(0.0))
            .min_h(self.line_height)
            .when(!self.multiline, |field| field.h(self.line_height))
            .overflow_hidden()
            .on_scroll_wheel(cx.listener(|input, event: &gpui::ScrollWheelEvent, _, cx| {
                if input.multiline {
                    input.scroll.y =
                        (input.scroll.y - event.delta.pixel_delta(input.line_height).y).max(px(0.));
                    input.reveal_cursor = false;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .key_context("RuneTextInput")
            .track_focus(&self.focus_handle().tab_stop(true))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(
                cx.listener(|i, _: &Home, _, cx| {
                    i.move_to(i.paragraph(i.cursor_offset()).start, cx)
                }),
            )
            .on_action(cx.listener(|i, _: &StartOfDocument, _, cx| i.move_to(0, cx)))
            .on_action(cx.listener(|i, _: &WordLeft, _, cx| i.move_to(i.word_edge(false), cx)))
            .on_action(cx.listener(|i, _: &Up, _, cx| i.vertical(-1., false, cx)))
            .on_action(cx.listener(|i, _: &SelectHome, _, cx| {
                i.select_to(i.paragraph(i.cursor_offset()).start, cx)
            }))
            .on_action(cx.listener(|i, _: &SelectToStart, _, cx| i.select_to(0, cx)))
            .on_action(
                cx.listener(|i, _: &SelectWordLeft, _, cx| i.select_to(i.word_edge(false), cx)),
            )
            .on_action(cx.listener(|i, _: &SelectUp, _, cx| i.vertical(-1., true, cx)))
            .on_action(
                cx.listener(|i, _: &DeleteWordLeft, w, cx| i.delete_to(i.word_edge(false), w, cx)),
            )
            .on_action(
                cx.listener(|i, _: &End, _, cx| i.move_to(i.paragraph(i.cursor_offset()).end, cx)),
            )
            .on_action(cx.listener(|i, _: &EndOfDocument, _, cx| i.move_to(i.content.len(), cx)))
            .on_action(cx.listener(|i, _: &WordRight, _, cx| i.move_to(i.word_edge(true), cx)))
            .on_action(cx.listener(|i, _: &Down, _, cx| i.vertical(1., false, cx)))
            .on_action(cx.listener(|i, _: &SelectEnd, _, cx| {
                i.select_to(i.paragraph(i.cursor_offset()).end, cx)
            }))
            .on_action(cx.listener(|i, _: &SelectToEnd, _, cx| i.select_to(i.content.len(), cx)))
            .on_action(
                cx.listener(|i, _: &SelectWordRight, _, cx| i.select_to(i.word_edge(true), cx)),
            )
            .on_action(cx.listener(|i, _: &SelectDown, _, cx| i.vertical(1., true, cx)))
            .on_action(
                cx.listener(|i, _: &DeleteWordRight, w, cx| i.delete_to(i.word_edge(true), w, cx)),
            )
            .on_action(cx.listener(|i, _: &DeleteToHome, w, cx| {
                i.delete_to(i.paragraph(i.cursor_offset()).start, w, cx)
            }))
            .on_action(cx.listener(Self::insert_newline))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .line_height(self.line_height)
            .text_size(self.font_size)
            .child(RuneTextElement { input: cx.entity() })
    }
}

/// Textarea variant backed by the same GPUI input protocol. The entity keeps
/// UTF-8/UTF-16 selection state and accepts newline characters; the surrounding
/// shell controls the available height and wrapping policy.
pub type RuneTextarea = RuneTextInput;

impl RuneTextInput {
    pub fn new_textarea(
        initial: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut input = Self::new(initial, placeholder, cx);
        input.multiline = true;
        input
    }
}

impl Focusable for RuneTextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Installs the platform-standard editing shortcuts used by RuneTextInput.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-z", Undo, Some("RuneTextInput")),
        KeyBinding::new("cmd-shift-z", Redo, Some("RuneTextInput")),
        KeyBinding::new("ctrl-z", Undo, Some("RuneTextInput")),
        KeyBinding::new("ctrl-y", Redo, Some("RuneTextInput")),
        KeyBinding::new("ctrl-shift-z", Redo, Some("RuneTextInput")),
        KeyBinding::new("backspace", Backspace, Some("RuneTextInput")),
        KeyBinding::new("delete", Delete, Some("RuneTextInput")),
        KeyBinding::new("left", Left, Some("RuneTextInput")),
        KeyBinding::new("right", Right, Some("RuneTextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("RuneTextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("RuneTextInput")),
        KeyBinding::new("cmd-a", SelectAll, Some("RuneTextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("RuneTextInput")),
        KeyBinding::new("cmd-v", Paste, Some("RuneTextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("RuneTextInput")),
        KeyBinding::new("cmd-c", Copy, Some("RuneTextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("RuneTextInput")),
        KeyBinding::new("cmd-x", Cut, Some("RuneTextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("RuneTextInput")),
        KeyBinding::new("home", Home, Some("RuneTextInput")),
        KeyBinding::new("cmd-left", Home, Some("RuneTextInput")),
        KeyBinding::new("cmd-up", StartOfDocument, Some("RuneTextInput")),
        KeyBinding::new("ctrl-home", StartOfDocument, Some("RuneTextInput")),
        KeyBinding::new("alt-left", WordLeft, Some("RuneTextInput")),
        KeyBinding::new("ctrl-left", WordLeft, Some("RuneTextInput")),
        KeyBinding::new("up", Up, Some("RuneTextInput")),
        KeyBinding::new("shift-home", SelectHome, Some("RuneTextInput")),
        KeyBinding::new("cmd-shift-left", SelectHome, Some("RuneTextInput")),
        KeyBinding::new("cmd-shift-up", SelectToStart, Some("RuneTextInput")),
        KeyBinding::new("ctrl-shift-home", SelectToStart, Some("RuneTextInput")),
        KeyBinding::new("alt-shift-left", SelectWordLeft, Some("RuneTextInput")),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, Some("RuneTextInput")),
        KeyBinding::new("shift-up", SelectUp, Some("RuneTextInput")),
        KeyBinding::new("alt-backspace", DeleteWordLeft, Some("RuneTextInput")),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, Some("RuneTextInput")),
        KeyBinding::new("end", End, Some("RuneTextInput")),
        KeyBinding::new("cmd-right", End, Some("RuneTextInput")),
        KeyBinding::new("cmd-down", EndOfDocument, Some("RuneTextInput")),
        KeyBinding::new("ctrl-end", EndOfDocument, Some("RuneTextInput")),
        KeyBinding::new("alt-right", WordRight, Some("RuneTextInput")),
        KeyBinding::new("ctrl-right", WordRight, Some("RuneTextInput")),
        KeyBinding::new("down", Down, Some("RuneTextInput")),
        KeyBinding::new("shift-end", SelectEnd, Some("RuneTextInput")),
        KeyBinding::new("cmd-shift-right", SelectEnd, Some("RuneTextInput")),
        KeyBinding::new("cmd-shift-down", SelectToEnd, Some("RuneTextInput")),
        KeyBinding::new("ctrl-shift-end", SelectToEnd, Some("RuneTextInput")),
        KeyBinding::new("alt-shift-right", SelectWordRight, Some("RuneTextInput")),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, Some("RuneTextInput")),
        KeyBinding::new("shift-down", SelectDown, Some("RuneTextInput")),
        KeyBinding::new("alt-delete", DeleteWordRight, Some("RuneTextInput")),
        KeyBinding::new("ctrl-delete", DeleteWordRight, Some("RuneTextInput")),
        KeyBinding::new("cmd-backspace", DeleteToHome, Some("RuneTextInput")),
        KeyBinding::new("shift-enter", InsertNewline, Some("RuneTextInput")),
        KeyBinding::new(
            "ctrl-cmd-space",
            ShowCharacterPalette,
            Some("RuneTextInput"),
        ),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn paste_edit_and_compose(cx: &mut TestAppContext) {
        cx.update(bind_keys);
        let (view, cx) = cx.add_window_view(|window, cx| {
            let editor = RuneTextInput::new("", "输入账号", cx);
            window.focus(&editor.focus_handle);
            editor
        });
        cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a\r\n中🙂".into())));
        cx.simulate_keystrokes("cmd-v");
        cx.update(|window, cx| {
            view.update(cx, |input, cx| {
                assert_eq!(input.value(), "a 中🙂");
                input.replace_and_mark_text_in_range(Some(2..5), "拼🙂音", Some(1..3), window, cx);
                assert_eq!(&input.content[input.selected_range.clone()], "🙂");
                assert_eq!(input.marked_text_range(window, cx), Some(2..6));
                input.replace_text_in_range(None, "你好", window, cx);
                assert_eq!(input.value(), "a 你好");
            })
        });
        cx.simulate_keystrokes("cmd-z");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "a 中🙂"));
        cx.simulate_keystrokes("cmd-shift-z");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "a 你好"));
        cx.simulate_keystrokes("cmd-a backspace");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), ""));
    }

    #[gpui::test]
    fn undo_and_redo_do_not_leak_across_resets(cx: &mut TestAppContext) {
        cx.update(bind_keys);
        let (view, cx) = cx.add_window_view(|window, cx| {
            let editor = RuneTextarea::new_textarea("", "", cx);
            window.focus(&editor.focus_handle);
            editor
        });
        cx.simulate_input("abc");
        cx.simulate_keystrokes("ctrl-z");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), ""));
        cx.simulate_keystrokes("ctrl-y");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "abc"));
        cx.update(|_, cx| view.update(cx, |editor, cx| editor.set_value("新的草稿", cx)));
        cx.simulate_keystrokes("cmd-z");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "新的草稿"));
    }

    #[gpui::test]
    fn multiline_cursor_follows_visual_rows(cx: &mut TestAppContext) {
        cx.update(bind_keys);
        let (view, cx) = cx.add_window_view(|window, cx| {
            let editor = RuneTextarea::new_textarea("你好🙂\na", "", cx);
            window.focus(&editor.focus_handle);
            editor
        });
        cx.simulate_keystrokes("up left right");
        cx.update(|_, cx| {
            let editor = view.read(cx);
            assert!(editor.content.is_char_boundary(editor.cursor_offset()));
            assert!(editor.cursor_offset() <= "你好🙂".len());
        });
        cx.simulate_keystrokes("down end shift-enter");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "你好🙂\na\n"));
    }

    #[gpui::test]
    fn keyboard_word_paragraph_and_document_selection(cx: &mut TestAppContext) {
        cx.update(bind_keys);
        let original = "甲👩‍💻乙\nhello world";
        let (view, cx) = cx.add_window_view(|window, cx| {
            let editor = RuneTextarea::new_textarea(original, "", cx);
            window.focus(&editor.focus_handle);
            editor
        });
        let selected = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let input = view.read(cx);
                input.content[input.selected_range.clone()].to_owned()
            })
        };
        cx.simulate_keystrokes("alt-shift-left");
        assert_eq!(selected(cx), "world");
        cx.simulate_keystrokes("cmd-shift-left");
        assert_eq!(selected(cx), "hello world");
        cx.simulate_keystrokes("cmd-shift-up");
        assert_eq!(selected(cx), original);
        cx.simulate_keystrokes("cmd-down alt-backspace");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "甲👩‍💻乙\nhello "));
        cx.simulate_keystrokes("cmd-z cmd-up right shift-right");
        assert_eq!(selected(cx), "👩‍💻");
        cx.simulate_keystrokes("cmd-up shift-down");
        assert_eq!(selected(cx), "甲👩‍💻乙\n");
        cx.simulate_keystrokes("cmd-down cmd-backspace");
        cx.update(|_, cx| assert_eq!(view.read(cx).value(), "甲👩‍💻乙\n"));
        cx.simulate_keystrokes("cmd-z ctrl-home ctrl-shift-end");
        assert_eq!(selected(cx), original);
    }

    #[gpui::test]
    fn double_click_selects_a_word_and_triple_click_selects_a_paragraph(cx: &mut TestAppContext) {
        cx.update(bind_keys);
        let (view, cx) = cx.add_window_view(|_, cx| {
            RuneTextarea::new_textarea("甲 word 乙\n下一行", "", cx).with_auto_rows(1, 4, px(20.))
        });
        cx.simulate_resize(size(px(400.), px(200.)));
        cx.run_until_parked();
        let position = cx.update(|_, cx| {
            let input = view.read(cx);
            let line = &input.last_layout.as_ref().unwrap()[0];
            let x = RuneTextInput::x_for_line_index(line, "甲 wo".len());
            input.last_bounds.unwrap().origin + point(x, px(10.))
        });
        for (click_count, expected) in [(2, "word"), (3, "甲 word 乙")] {
            cx.simulate_event(MouseDownEvent {
                position,
                click_count,
                modifiers: Default::default(),
                button: MouseButton::Left,
                first_mouse: false,
            });
            cx.simulate_mouse_up(position, MouseButton::Left, Default::default());
            cx.update(|window, cx| {
                let input = view.read(cx);
                assert!(
                    input.focus_handle.is_focused(window),
                    "position {position:?}, bounds {:?}",
                    input.last_bounds
                );
                assert_eq!(&input.content[input.selected_range.clone()], expected);
            });
            cx.simulate_keystrokes("cmd-c");
            cx.update(|_, cx| {
                assert_eq!(
                    cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
                    Some(expected)
                );
            });
        }
    }

    #[gpui::test]
    fn masked_click_maps_back_to_graphemes(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| RuneTextInput::new_masked("a👨‍👩‍👧b", "", cx));
        cx.update(|_, cx| {
            let editor = view.read(cx);
            let bounds = editor.last_bounds.unwrap();
            let line = &editor.last_layout.as_ref().unwrap()[0];
            let x = RuneTextInput::x_for_line_index(line, "••".len());
            assert_eq!(
                editor.index_for_mouse_position(bounds.origin + point(x, px(10.))),
                "a👨‍👩‍👧".len()
            );
        });
    }
}
