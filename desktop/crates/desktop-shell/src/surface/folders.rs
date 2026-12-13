use super::*;
use forensic_locale::tr;
use gpui_kit::component::tooltip::Tooltip;
use std::collections::{HashMap, HashSet};
use view_logic::MailFolder;

// Keep children next to the parent even when the store enumerates breadth first.
// A broken parent or a cycle must not hide a readable folder.
fn ordered<'a>(source: &str, folders: &'a [MailFolder]) -> Vec<(&'a MailFolder, usize)> {
    let mut children: HashMap<Option<u32>, Vec<&MailFolder>> = HashMap::new();
    for f in folders.iter().filter(|f| f.source_id == source) {
        children.entry(f.parent_node_id).or_default().push(f);
    }
    let mut result = vec![];
    let mut seen = HashSet::new();
    let roots = children
        .get(&None)
        .into_iter()
        .flatten()
        .copied()
        .chain(folders.iter().filter(|f| f.source_id == source));
    for root in roots {
        let mut stack = vec![(root, 0)];
        while let Some((f, level)) = stack.pop() {
            if !seen.insert(f.node_id) {
                continue;
            }
            result.push((f, level));
            if let Some(nodes) = children.get(&Some(f.node_id)) {
                stack.extend(nodes.iter().rev().map(|child| (*child, level + 1)));
            }
        }
    }
    result
}
impl Desktop {
    pub(super) fn mailboxes(&self, p: Palette, cx: &Context<Self>) -> Div {
        let case = self.case.as_ref().unwrap();
        let q = &case.view.query;
        let mut folders = col()
            .id("mail-folders")
            .overflow_y_scroll()
            .track_scroll(&self.folders)
            .flex_1()
            .p(px(8.))
            .gap(px(4.))
            .child(
                bold(tr("메일함", "Mailbox"), 15., p.ink)
                    .m(px(10.))
                    .flex_shrink_0(),
            );
        let mut index = 0usize;
        for (i, source) in std::iter::once(None)
            .chain(case.info.sources.iter().map(Some))
            .enumerate()
        {
            let mut next = q.clone();
            next.source = source.map(|s| s.id.clone());
            next.start = 0;
            next.folder = None;
            next.include_children = false;
            let name = source
                .and_then(|s| s.path.file_name()?.to_str())
                .unwrap_or(tr("전체 자료", "All sources"));
            let title = source.map_or_else(|| name.to_owned(), |s| s.path.display().to_string());
            folders = folders.child(
                click(
                    p.entry(next.source == q.source && q.folder.is_none())
                        .h(px(33.))
                        .rounded(px(4.))
                        .child(icon("inbox", p.muted))
                        .child(label(name, 13., p.ink).flex_1()),
                    ("filter", i),
                    Cmd::Run(Op::Query(next.clone())),
                    cx,
                )
                .role(Role::Button)
                .aria_label(title.clone())
                .focusable()
                .tab_index(0)
                .focus_visible(move |s| s.bg(rgb(p.sel)))
                .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx)),
            );
            let Some(source) = source else { continue };
            if case.info.sources.len() > 1 && next.source != q.source {
                continue;
            }
            for (folder, depth) in ordered(&source.id, &case.info.folders) {
                let mut filter = next.clone();
                filter.folder = Some(folder.node_id);
                filter.include_children = q.include_children;
                let active = q.source == filter.source && q.folder == filter.folder;
                let tip = format!("{}  ·  NID 0x{:08X}", folder.path, folder.node_id);
                folders = folders.child(
                    click(
                        p.entry(active)
                            .h(px(29.))
                            .pl(px(16. + depth.min(6) as f32 * 12.))
                            .gap(px(6.))
                            .rounded(px(4.))
                            .child(icon("folder", if active { p.accent } else { p.muted }))
                            .child(label(&folder.name, 13., p.ink).flex_1()),
                        ("store-folder", index),
                        Cmd::Run(Op::Query(filter)),
                        cx,
                    )
                    .role(Role::Button)
                    .aria_label(tip.clone())
                    .focusable()
                    .tab_index(0)
                    .focus_visible(move |s| s.bg(rgb(p.sel)))
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                );
                index += 1;
            }
        }
        col()
            .flex_shrink_0()
            .child(folders.vertical_scrollbar(&self.folders))
    }
}
