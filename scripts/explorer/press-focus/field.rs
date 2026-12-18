//! Single-line ASCII input for the fixed synthetic draft and native 'd' key.
use crate::Form;
use gpui::{
    Bounds, Context, ElementInputHandler, EntityInputHandler, IntoElement, Pixels, Point, Role,
    UTF16Selection, Window, canvas, div, prelude::*, px, rgb,
};
use std::ops::Range;

impl Form {
    pub(crate) fn editor(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let focus = self.handles["Draft"].clone();
        let entity = cx.entity();
        div()
            .id("draft")
            .track_focus(&focus)
            .role(Role::TextInput)
            .aria_label("Draft")
            .aria_value(self.draft.clone())
            .w(px(220.))
            .h(px(36.))
            .relative()
            .bg(rgb(0xdddddd))
            .focus(|d| d.bg(rgb(0xffeeaa)))
            .child(self.draft.clone())
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, w, cx| {
                        w.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}

impl EntityInputHandler for Form {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.draft.len();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = r.start.min(self.draft.len())..r.end.min(self.draft.len());
        adjusted.replace(range.clone());
        self.draft.get(range).map(str::to_owned)
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.draft.len())
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if text != "d" {
            return;
        }
        let end = self.draft.len();
        let range = r.unwrap_or(end..end);
        if self.draft.get(range.clone()).is_none() {
            return;
        }
        self.draft.replace_range(range, text);
        self.emit("edit", "Draft", w);
        w.notify_text_input_changed(&self.handles["Draft"]);
        cx.notify();
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }
    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
