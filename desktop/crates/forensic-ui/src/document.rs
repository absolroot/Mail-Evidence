use super::{Palette, col};
use forensic_locale::tr;
use gpui_kit::{
    component::input::{Editor, EditorState},
    *,
};

/// A read-only view of the exact text copied by the document command.
pub struct JsonDocument {
    pub state: Entity<EditorState>,
    pub text: SharedString,
}
impl JsonDocument {
    pub fn new(text: String, w: &mut Window, cx: &mut App) -> Self {
        let text: SharedString = text.into();
        let state = cx.new(|cx| {
            EditorState::new(w, cx)
                .language("json")
                .line_number(true)
                .folding(false)
                .soft_wrap(true)
                .searchable(false)
                .default_value(text.clone())
        });
        Self { state, text }
    }
    pub fn render(&self, p: Palette) -> Div {
        let state = self.state.clone();
        col()
            .flex_1()
            .w_full()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(p.rule))
            .overflow_hidden()
            .bg(rgb(p.tint))
            .capture_action(move |_: &base::input::Copy, _, cx| {
                let part = state.read(cx).selected_value();
                if !part.is_empty() {
                    super::readout::copy(part.to_string(), cx);
                }
                cx.stop_propagation();
            })
            .child(
                Editor::new(&self.state)
                    .aria_label(tr("레코드 JSON 읽기 전용", "Read-only record JSON"))
                    .readonly(true)
                    .h(relative(1.))
                    .bordered(false)
                    .text_size(px(13.))
                    .font_family("Cascadia Mono"),
            )
    }
}
