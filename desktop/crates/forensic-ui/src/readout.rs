use gpui_kit::base::{SelectableText, TextSelection};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{prelude::FluentBuilder, *};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[cfg(feature = "capture")]
pub struct SelectionProbe(pub String);
#[cfg(feature = "capture")]
impl Global for SelectionProbe {}

pub fn copy(text: String, cx: &mut App) {
    #[cfg(feature = "capture")]
    if cx.has_global::<SelectionProbe>() {
        cx.global_mut::<SelectionProbe>().0 = text;
        return;
    }
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

#[derive(Default, Clone, Copy, Debug)]
struct RangeState {
    anchor: usize,
    end: usize,
}
impl RangeState {
    fn range(self) -> Range<usize> {
        self.anchor.min(self.end)..self.anchor.max(self.end)
    }

    fn navigate(&mut self, value: &str, key: &str, shift: bool, ctrl: bool) -> bool {
        let range = self.range();
        let next = match key {
            "a" if ctrl => {
                self.anchor = 0;
                self.end = value.len();
                return true;
            }
            "left" if !shift && !range.is_empty() => range.start,
            "right" if !shift && !range.is_empty() => range.end,
            "left" if ctrl => 0,
            "right" if ctrl => value.len(),
            "left" => value[..self.end]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i),
            "right" => self.end + value[self.end..].graphemes(true).next().map_or(0, str::len),
            "home" => 0,
            "end" => value.len(),
            _ => return false,
        };
        self.end = next;
        if !shift {
            self.anchor = next;
        }
        true
    }
}

struct CellState {
    focus: FocusHandle,
    range: RangeState,
}

#[derive(IntoElement)]
pub struct Readout {
    pub id: &'static str,
    pub text: String,
    pub color: u32,
    pub accent: u32,
}
impl RenderOnce for Readout {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            text,
            color,
            accent,
        } = self;
        let state = w.use_keyed_state(id, cx, |_, cx| CellState {
            focus: cx.focus_handle().tab_stop(true),
            range: RangeState::default(),
        });
        let focus = state.read(cx).focus.clone();
        let focused = focus.is_focused(w);
        let r = state.read(cx).range.range();
        let mut run = SelectableText::new("run", text.clone());
        if focused && !r.is_empty() && text.get(r.clone()).is_some() {
            run = run.highlights([(
                r,
                HighlightStyle {
                    background_color: Some(rgb(accent).opacity(0.34).into()),
                    ..Default::default()
                },
            )]);
        }
        let pressed = state.clone();
        let copied = state.clone();
        let value = text.clone();
        let tip = text.clone();
        div()
            .id(id)
            .track_focus(&focus)
            .tab_index(0)
            .w_full()
            .min_w_0()
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(rgb(color))
            .whitespace_nowrap()
            .overflow_hidden()
            .cursor_text()
            .focus_visible(move |s| s.bg(rgb(accent).opacity(0.11)).underline())
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                pressed.update(cx, |cell, cx| {
                    cell.range = RangeState::default();
                    cx.notify();
                });
            })
            .on_action(move |_: &base::input::Copy, w, cx| {
                let selection = TextSelection::selected_text(w, cx);
                let range = copied.read(cx).range.range();
                let part = if !selection.is_empty() {
                    &selection
                } else {
                    value.get(range).unwrap_or_default()
                };
                if part.is_empty() {
                    cx.propagate();
                    return;
                }
                copy(part.to_owned(), cx);
                cx.stop_propagation();
            })
            .on_key_down(move |event, w, cx| {
                let k = &event.keystroke;
                if state.update(cx, |cell, cx| {
                    if cell
                        .range
                        .navigate(&text, &k.key, k.modifiers.shift, k.modifiers.control)
                    {
                        cx.notify();
                        true
                    } else {
                        false
                    }
                }) {
                    TextSelection::clear(w, cx);
                    cx.stop_propagation();
                }
            })
            .when(tip.chars().count() > 18, move |s| {
                s.tooltip(move |w, cx| Tooltip::new(tip.clone()).max_w(px(540.)).build(w, cx))
            })
            .child(run)
    }
}

#[cfg(test)]
mod tests {
    use super::RangeState;
    #[test]
    fn selection_preserves_clusters_and_whitespace() {
        let value = " 검토 가📁 ";
        let mut s = RangeState::default();
        for _ in 0..3 {
            assert!(s.navigate(value, "right", true, false));
        }
        assert_eq!(&value[s.range()], " 검토");
        s.navigate(value, "end", false, false);
        for _ in 0..3 {
            s.navigate(value, "left", true, false);
        }
        assert_eq!(&value[s.range()], "가📁 ");
        s.navigate(value, "a", false, true);
        assert_eq!(&value[s.range()], value);
        s.navigate(value, "right", false, false);
        assert_eq!(s.range(), value.len()..value.len());
    }
}
