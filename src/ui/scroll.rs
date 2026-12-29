//! Keep a message + pixel anchor while GPUI lays out only visible, variable-height rows.
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, ListAlignment, ListOffset, ListState, Pixels,
    Window, canvas, div, list, prelude::*, px, size,
};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Top(Pixels),
    Center,
}

pub const TOP_INSET: Pixels = px(30.);

pub struct MessageScroll {
    state: ListState,
    revision: Cell<Option<u64>>,
    bottom: Cell<bool>,
}

impl Default for MessageScroll {
    fn default() -> Self {
        Self {
            // GPUI clamps wheel deltas to the measured region. Leave headroom for
            // fast trackpad flicks; cached offscreen rows are not repainted.
            state: ListState::new(0, ListAlignment::Top, px(4096.)),
            revision: Cell::new(None),
            bottom: Cell::new(false),
        }
    }
}

impl MessageScroll {
    pub fn scroll_to_bottom(&self) {
        // The pending SDK batch may not have reached the list yet.
        self.bottom.set(true);
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.state.viewport_bounds()
    }

    pub fn logical_scroll_top(&self) -> (usize, Pixels) {
        let top = self.state.logical_scroll_top();
        // Padding belongs to the list, not to the first message. It moves
        // to the new first row when an older page is inserted.
        let inset = if top.item_ix == 0 { TOP_INSET } else { px(0.) };
        (top.item_ix, inset - top.offset_in_item)
    }

    pub fn near_top(&self, threshold: Pixels) -> bool {
        let top = self.state.logical_scroll_top();
        top.item_ix == 0 && top.offset_in_item <= threshold
    }

    pub fn near_bottom(&self, threshold: Pixels) -> bool {
        let Some(last) = self.state.item_count().checked_sub(1) else {
            return true;
        };
        self.state
            .bounds_for_item(last)
            .is_some_and(|row| row.bottom() <= self.bounds().bottom() + threshold)
    }

    pub fn rows(
        &self,
        revision: u64,
        count: usize,
        target: Option<(usize, Placement)>,
        render: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Div {
        let old = self.state.item_count();
        let same_chat = self.revision.replace(Some(revision)) == Some(revision);
        if !same_chat || count < old || (target.is_some() && count != old) {
            let top = self.state.logical_scroll_top();
            self.state.reset(count);
            if same_chat && top.item_ix < count {
                self.state.scroll_to(top);
            }
        } else if count > old {
            let top = self.state.logical_scroll_top();
            // The old final row no longer has the trailing padding.
            let start = old.saturating_sub(1);
            self.state.splice(start..old, count - start);
            self.state.scroll_to(top);
        }
        let bottom = self.bottom.take();
        if bottom && target.is_none() {
            self.state.scroll_to(ListOffset {
                item_ix: count,
                ..Default::default()
            });
        }
        let render = std::rc::Rc::new(render);
        div()
            .relative()
            .size_full()
            .when_some(target, |view, (index, placement)| {
                let state = self.state.clone();
                let measure = render.clone();
                // Center a search hit in one pass. Only measure predecessors up
                // to half a viewport, even for a jump across thousands of rows.
                view.child(
                    canvas(
                        move |bounds, window, cx| {
                            let space = size(
                                AvailableSpace::Definite(bounds.size.width),
                                AvailableSpace::MinContent,
                            );
                            let mut height = |i| {
                                measure(i, window, cx)
                                    .layout_as_root(space, window, cx)
                                    .height
                            };
                            let mut remaining = match placement {
                                Placement::Center => {
                                    ((bounds.size.height - height(index)) / 2.).max(px(0.))
                                }
                                Placement::Top(delta) if index == 0 => delta - TOP_INSET,
                                Placement::Top(delta) => delta,
                            };
                            let mut item_ix = index;
                            while remaining > px(0.) && item_ix > 0 {
                                item_ix -= 1;
                                remaining -= height(item_ix);
                            }
                            state.scroll_to(ListOffset {
                                item_ix,
                                offset_in_item: (-remaining).max(px(0.)),
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(
                list(self.state.clone(), move |i, window, cx| {
                    render(i, window, cx)
                })
                .size_full(),
            )
    }

    #[cfg(test)]
    pub fn scroll_to_item(&self, item_ix: usize) {
        self.state.scroll_to(ListOffset {
            item_ix,
            ..Default::default()
        });
    }

    #[cfg(test)]
    pub fn bounds_for_item(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.state.bounds_for_item(index)
    }
}
