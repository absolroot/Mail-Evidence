use super::*;
use forensic_locale::tr;
use widgets::*;

fn titles() -> [&'static str; 3] {
    [
        tr("자료", "Sources"),
        tr("검색과 복사", "Find & copy"),
        tr("화면", "View"),
    ]
}
const POPUP_WIDTH: f32 = 290.;
#[derive(Clone)]
pub(super) struct OpenMenu {
    pub which: usize,
    row: Option<usize>,
    restore: Option<FocusHandle>,
}
struct Entry {
    text: &'static str,
    key: &'static str,
    icon: &'static str,
    cmd: Option<Cmd>,
    checked: Option<bool>,
}
impl Entry {
    fn new(text: &'static str, icon: &'static str, key: &'static str, cmd: Cmd) -> Self {
        Self {
            text,
            key,
            icon,
            cmd: Some(cmd),
            checked: None,
        }
    }
    fn enabled(mut self, value: bool) -> Self {
        if !value {
            self.cmd = None;
        }
        self
    }
    fn toggle(text: &'static str, active: bool, cmd: Cmd) -> Self {
        Self {
            text,
            key: "",
            icon: if active { "check" } else { "" },
            cmd: Some(cmd),
            checked: Some(active),
        }
    }
    fn separator() -> Self {
        Self {
            text: "",
            icon: "",
            key: "",
            cmd: None,
            checked: None,
        }
    }
}
impl Desktop {
    fn commands(&self, which: usize) -> Vec<Entry> {
        if which == 3 {
            return forensic_locale::LANGUAGES
                .iter()
                .enumerate()
                .map(|(i, language)| {
                    Entry::toggle(
                        language.1,
                        forensic_locale::current() == i,
                        Cmd::Language(i),
                    )
                })
                .collect();
        }
        let mail = self.product == Product::Mail;
        let v = self
            .case
            .as_ref()
            .map(|c| &c.view)
            .filter(|_| !self.settings);
        let history = v.is_some_and(|v| v.history.is_some());
        let browse = v.is_some_and(|v| v.parent.is_none()) && !history;
        let nearby = v.is_some_and(|v| v.query.nearby.is_some()) && !history;
        let record = v.filter(|v| v.comparison.is_none()).and_then(View::record);
        let standalone = v.is_some_and(|v| v.mft.is_some());
        let message = v.and_then(View::message);
        let hex = v
            .filter(|v| v.tab == Tab::Hex)
            .and_then(|v| v.evidence.as_ref());
        match which {
            0 => {
                let mut entries = vec![
                    Entry::new(
                        tr("파일 열기…", "Open files…"),
                        "file",
                        "Ctrl+O",
                        Cmd::Choose(false),
                    ),
                    Entry::new(
                        tr("원본 경로 입력", "Enter source path"),
                        "file-text",
                        "Ctrl+L",
                        Cmd::FocusPath,
                    ),
                    Entry::new(
                        tr("폴더에서 찾기…", "Find in folder…"),
                        "folder-open",
                        "Ctrl+Shift+O",
                        Cmd::Choose(true),
                    ),
                ];
                if !mail && self.settings && !self.paths.is_empty() {
                    entries.push(Entry::new(
                        if self.paths.len() == 2 {
                            tr("$MFT 교체…", "Replace $MFT…")
                        } else {
                            tr("$MFT 연결…", "Link $MFT…")
                        },
                        "file-text",
                        "",
                        Cmd::ChooseMft,
                    ));
                }
                entries.push(Entry::separator());
                if mail {
                    entries.push(
                        Entry::new(
                            tr("선택 메일 저장…", "Save message…"),
                            "download",
                            "Ctrl+S",
                            Cmd::Save(false),
                        )
                        .enabled(message.is_some_and(|m| m.can_read_message)),
                    );
                    entries.push(
                        Entry::new(
                            tr("선택 첨부 파일 저장…", "Save attachment…"),
                            "paperclip",
                            "Ctrl+Shift+S",
                            Cmd::Save(true),
                        )
                        .enabled(v.is_some_and(|v|v.file().is_some_and(|file|match v.tab{
                            Tab::Attachments=>true,
                            Tab::Findings=>v.finding().and_then(|f|f.attachment.as_ref())==Some(&file.id),
                            Tab::Hex=>matches!(v.evidence.as_ref().map(|e|&e.origin),Some(view_logic::Origin::Decoded{attachment,..}) if attachment==&file.id),
                            _=>false,
                        }))),
                    );
                    entries.push(
                        Entry::new(
                            tr("검색 결과 일괄 저장…", "Export results…"),
                            "download",
                            "",
                            Cmd::Batch(surface::BatchAction::Show),
                        )
                        .enabled(v.is_some_and(|v| {
                            v.messages.is_some()
                                && v.count() > 0
                                && (browse || v.query.exact.is_some())
                        })),
                    );
                } else {
                    entries.push(
                        Entry::new(
                            if nearby {
                                tr("주변 기록 CSV 저장…", "Save nearby records as CSV…")
                            } else {
                                tr("검색 결과 CSV 저장…", "Save results as CSV…")
                            },
                            "table",
                            "Ctrl+S",
                            Cmd::Save(false),
                        )
                        .enabled((browse || nearby) && v.is_some_and(|v| v.count() > 0)),
                    );
                    entries.push(
                        Entry::new(
                            tr("파일 이력 CSV 저장…", "Save history as CSV…"),
                            "file-clock",
                            "Ctrl+Shift+S",
                            Cmd::Save(true),
                        )
                        .enabled(record.is_some()),
                    );
                }
                if !mail {
                    entries.push(Entry::new(
                        tr("로그 분석·카빙…", "Analysis and carving…"),
                        "file-text",
                        "",
                        Cmd::Logs(log_tool::Inspect::Start),
                    ));
                }
                entries.extend([
                    Entry::separator(),
                    Entry::new(
                        tr("원본 정보", "Source details"),
                        "file-text",
                        "Ctrl+I",
                        Cmd::Run(Op::Report(self.report_index(), 0)),
                    )
                    .enabled(self.case.is_some()),
                    Entry::new(tr("자료 닫기", "Close sources"), "x", "Ctrl+W", Cmd::Close)
                        .enabled(self.case.is_some() || !self.paths.is_empty()),
                    Entry::new(
                        if self.can_reopen_classic() {
                            tr("기존 앱에서 원본 다시 열기", "Reopen sources in Classic")
                        } else {
                            tr("기존 앱 열기", "Open Classic")
                        },
                        "external-link",
                        "",
                        Cmd::Classic(self.can_reopen_classic()),
                    ),
                    Entry::new(tr("종료", "Quit"), "log-out", "Alt+F4", Cmd::Quit),
                ]);
                entries
            }
            1 => {
                let (caption, value) = if let Some(e) = hex {
                    (tr("선택 바이트 복사", "Copy selected bytes"), Some(e.hex()))
                } else if v.is_some_and(|v| v.tab == Tab::Json)
                    && (record.is_some() || v.and_then(View::mft_row).is_some())
                {
                    (
                        tr("JSON 전체 복사", "Copy all JSON"),
                        self.json.as_ref().map(|doc| doc.text.to_string()),
                    )
                } else if mail {
                    (
                        tr("메일 제목 복사", "Copy subject"),
                        message.map(|m| m.name.clone()),
                    )
                } else {
                    (
                        tr("전체 경로 복사", "Copy full path"),
                        record.map(|r| r.path()).or_else(|| {
                            v.and_then(View::mft_row)
                                .filter(|r| r.name.is_some())
                                .map(|r| r.path.clone())
                        }),
                    )
                };
                let enabled = value.is_some();
                let mut entries = vec![
                    Entry::new(
                        caption,
                        "copy",
                        "Ctrl+C",
                        Cmd::Copy(value.unwrap_or_default()),
                    )
                    .enabled(enabled),
                ];
                if let Some(e) = hex {
                    entries.push(Entry::new(
                        tr("오프셋 복사 (16진수)", "Copy offset (hex)"),
                        "",
                        "",
                        Cmd::Copy(format!("0x{:X}", e.offset())),
                    ));
                    entries.push(Entry::new(
                        tr("오프셋 복사 (10진수)", "Copy offset (decimal)"),
                        "",
                        "",
                        Cmd::Copy(e.offset().to_string()),
                    ));
                }
                entries.extend([
                    Entry::separator(),
                    Entry::new(
                        if mail {
                            tr("메일 검색", "Search messages")
                        } else {
                            tr("파일 이름 검색", "Search file names")
                        },
                        "search",
                        "Ctrl+F",
                        Cmd::Find,
                    )
                    .enabled(browse),
                    Entry::new(
                        tr("고급 검색…", "Advanced search…"),
                        "sliders-horizontal",
                        "Ctrl+Shift+F",
                        Cmd::Criteria(criteria::Change::Open),
                    )
                    .enabled(browse && !standalone),
                    Entry::new(tr("검색어 지우기", "Clear search"), "x", "", Cmd::Clear)
                        .enabled(browse),
                    Entry::new(
                        if mail {
                            tr("대화와 회신 주소 비교", "Compare replies")
                        } else {
                            tr("주변 기록 열기", "Open nearby records")
                        },
                        "file-clock",
                        "Ctrl+R",
                        Cmd::Run(if mail {
                            Op::Tab(Tab::Conversation)
                        } else {
                            Op::Nearby(0)
                        }),
                    )
                    .enabled(if mail {
                        message.is_some()
                    } else {
                        record.is_some() && !nearby
                    }),
                    Entry::new(
                        tr("오프셋으로 이동", "Go to offset"),
                        "hexagon",
                        "Ctrl+G",
                        Cmd::FocusJump,
                    )
                    .enabled(hex.is_some()),
                ]);
                if mail
                    && browse
                    && let Some(m) = message
                {
                    entries.push(Entry::new(
                        if m.pinned {
                            tr("상단 고정 해제", "Unpin message")
                        } else {
                            tr("상단에 고정", "Pin message")
                        },
                        if m.pinned { "pin-off" } else { "pin" },
                        "",
                        Cmd::Run(Op::Pin),
                    ));
                    entries.push(Entry::new(
                        if m.bookmarked {
                            tr("북마크 해제", "Remove bookmark")
                        } else {
                            tr("북마크 추가", "Add bookmark")
                        },
                        "bookmark",
                        "Ctrl+B",
                        Cmd::Run(Op::Bookmark),
                    ));
                }
                if v.is_some_and(|v| {
                    v.history
                        .as_ref()
                        .and_then(|h| h.get(v.active.0))
                        .is_some_and(|a| a.is_rename())
                }) {
                    entries.push(Entry::new(
                        tr("변경 전후 비교", "Compare changes"),
                        "file-clock",
                        "Ctrl+Shift+R",
                        Cmd::Run(Op::Compare),
                    ));
                }
                entries
            }
            _ => {
                let mut entries = Vec::new();
                if !mail {
                    entries.push(
                        Entry::toggle(
                            tr("전체 경로 표시", "Full paths"),
                            self.full_paths,
                            Cmd::Paths,
                        )
                        .enabled(v.is_some_and(|v| v.report.is_none() && v.comparison.is_none())),
                    );
                    entries.push(
                        Entry::toggle(
                            tr("검색 필터 표시", "Show filters"),
                            self.filters,
                            Cmd::Filters,
                        )
                        .enabled(browse && !standalone),
                    );
                }
                entries.extend([
                    Entry::toggle(
                        tr("좁은 행 간격", "Compact rows"),
                        self.compact,
                        Cmd::Density,
                    )
                    .enabled(browse),
                    Entry::separator(),
                    Entry::toggle(
                        if self.allowed {
                            tr("화면 전환 효과", "Transitions")
                        } else {
                            tr(
                                "전환 효과 (Windows에서 꺼짐)",
                                "Transitions (off in Windows)",
                            )
                        },
                        self.effects && self.allowed,
                        Cmd::Motion,
                    )
                    .enabled(self.allowed),
                    Entry::new(
                        tr("표시 언어", "Display language"),
                        "languages",
                        "",
                        Cmd::Menu(3),
                    ),
                    Entry::new(tr("설정", "Settings"), "settings", "Ctrl+,", Cmd::Settings)
                        .enabled(!self.settings),
                    Entry::new(tr("도움말", "Help"), "info", "F1", Cmd::Guide(0)),
                ]);
                entries
            }
        }
    }

    pub(super) fn dismiss_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take() {
            self.motion.finish();
            if let Some(handle) = menu.restore {
                w.focus(&handle, cx);
            }
            cx.notify();
        }
    }
    pub(super) fn open_menu(
        &mut self,
        which: usize,
        keyboard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.allowed = motion::system_allows_motion();
        cx.set_reduce_motion(!self.allowed || !self.effects);
        self.motion
            .start(Cue::Menu, cx.reduce_motion() || self.menu.is_some());
        let restore = if let Some(old) = self.menu.take() {
            old.restore
        } else {
            w.focused(cx)
        };
        let row = if which == 3 {
            Some(forensic_locale::current())
        } else if keyboard {
            self.commands(which)
                .iter()
                .position(|entry| entry.cmd.is_some())
        } else {
            None
        };
        self.menu = Some(OpenMenu {
            which,
            row,
            restore,
        });
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn menu_key(
        &mut self,
        k: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = k.key.as_str();
        let direct = if k.modifiers.alt {
            match key {
                "f" => Some(0),
                "e" => Some(1),
                "v" => Some(2),
                _ => None,
            }
        } else if key == "f10" {
            Some(0)
        } else {
            None
        };
        if let Some(which) = direct {
            if self.menu.as_ref().is_some_and(|m| m.which == which) {
                self.dismiss_menu(w, cx)
            } else {
                self.open_menu(which, true, w, cx)
            }
            return true;
        }
        if k.modifiers.control && !k.modifiers.alt {
            let shortcut = match (key, k.modifiers.shift) {
                (",", false) => "Ctrl+,",
                ("i", false) => "Ctrl+I",
                ("l", false) => "Ctrl+L",
                ("o", false) => "Ctrl+O",
                ("o", true) => "Ctrl+Shift+O",
                ("w", false) => "Ctrl+W",
                ("s", false) => "Ctrl+S",
                ("s", true) => "Ctrl+Shift+S",
                ("r", false) => "Ctrl+R",
                ("r", true) => "Ctrl+Shift+R",
                ("f", false) => "Ctrl+F",
                ("f", true) => "Ctrl+Shift+F",
                ("g", false) => "Ctrl+G",
                ("b", false) if self.product == Product::Mail => "Ctrl+B",
                _ => "",
            };
            if !shortcut.is_empty() {
                let which = match key {
                    "," => 2,
                    "f" | "g" | "r" | "b" => 1,
                    _ => 0,
                };
                if let Some(cmd) = self
                    .commands(which)
                    .into_iter()
                    .find(|item| item.key == shortcut)
                    .and_then(|e| e.cmd)
                {
                    self.command(cmd, w, cx);
                }
                return true;
            }
        }
        let Some(active) = &self.menu else {
            return false;
        };
        let (which, current) = (active.which, active.row);
        let entries = self.commands(which);
        match key {
            "escape" | "tab" => self.dismiss_menu(w, cx),
            "left" | "right" if which == 3 => {
                self.menu.as_mut().unwrap().row = Some(current.unwrap_or(0) ^ 1);
                cx.notify();
            }
            "left" | "right" => {
                self.open_menu((which + if key == "left" { 2 } else { 1 }) % 3, true, w, cx)
            }
            "up" | "down" | "home" | "end" => {
                let valid = entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.cmd.is_some())
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>();
                if valid.is_empty() {
                    return true;
                }
                let idx = valid.iter().position(|i| Some(*i) == current);
                let last = valid.len() - 1;
                let next = match key {
                    "up" if which == 3 => (idx.unwrap_or(0) + valid.len() - 2) % valid.len(),
                    "down" if which == 3 => (idx.unwrap_or(0) + 2) % valid.len(),
                    "home" => 0,
                    "end" => last,
                    "up" => idx.filter(|i| *i > 0).map_or(last, |i| i - 1),
                    _ => idx.map_or(0, |i| (i + 1) % valid.len()),
                };
                self.menu.as_mut().unwrap().row = Some(valid[next]);
                cx.notify();
            }
            "enter" | "space" => {
                if let Some(cmd) = current
                    .and_then(|i| entries.get(i))
                    .and_then(|e| e.cmd.clone())
                {
                    self.command(cmd, w, cx)
                }
            }
            _ => {}
        }
        true
    }
    fn command_groups(&self, p: Palette, current: usize, cx: &Context<Self>) -> Div {
        let mut groups = row().gap(px(2.)).h(px(34.)).flex_shrink_0();
        for (i, title) in titles().into_iter().enumerate() {
            let active = current == i;
            let item = row()
                .h(px(30.))
                .flex_1()
                .rounded(px(4.))
                .justify_center()
                .when(active, |s| s.bg(rgb(p.sel)))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(p.hover))))
                .child(bold(title, 13., if active { p.accent } else { p.muted }));
            groups = groups.child(
                click(item, ("command-group", i), Cmd::Menu(i), cx)
                    .role(Role::Tab)
                    .aria_label(title)
                    .aria_selected(active),
            );
        }
        groups
    }
    pub(super) fn menu_popup(
        &self,
        p: Palette,
        menu: &OpenMenu,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let mut popup = p
            .panel()
            .id("menu-popup")
            .role(Role::Menu)
            .aria_label(if menu.which == 3 {
                tr("표시 언어", "Display language")
            } else {
                titles()[menu.which]
            })
            .absolute()
            .occlude()
            .right(px(12.))
            .top(px(WORKSPACE_HEIGHT))
            .w(px(if menu.which == 3 {
                424.
            } else if forensic_locale::english() {
                338.
            } else {
                POPUP_WIDTH
            }))
            .p(px(4.))
            .rounded(px(7.))
            .shadow_md()
            .opacity(0.78 + 0.22 * p.1.value(Cue::Menu))
            .when(menu.which != 3, |s| {
                s.child(self.command_groups(p, menu.which, cx))
            })
            .when(menu.which == 3, |s| {
                s.child(row().h(px(32.)).px(px(10.)).child(label(
                    tr("표시 언어", "Display language"),
                    13.,
                    p.ink,
                )))
            })
            .child(div().my(px(4.)).child(p.rule()));
        let mut language_grid = row().flex_wrap();
        for (index, entry) in self.commands(menu.which).into_iter().enumerate() {
            if entry.text.is_empty() {
                popup = popup.child(div().mx(px(6.)).my(px(4.)).child(p.rule()));
                continue;
            }
            let enabled = entry.cmd.is_some();
            let current = menu.row == Some(index);
            let item = row()
                .h(px(30.))
                .gap(px(9.))
                .px(px(10.))
                .rounded(px(4.))
                .flex_shrink_0()
                .when(current, |s| s.bg(rgb(p.sel)))
                .child(row().size(px(16.)).when(!entry.icon.is_empty(), |s| {
                    s.child(icon(
                        entry.icon,
                        if entry.checked == Some(true) {
                            p.accent
                        } else {
                            p.muted
                        },
                    ))
                }))
                .child(label(entry.text, 13., p.ink).flex_1())
                .child(label(entry.key, 12., p.muted).text_right().flex_shrink_0())
                .when(!enabled, |s| s.opacity(0.48));
            let item = if let Some(command) = entry.cmd {
                click(item, ("command", index), command, cx).on_mouse_move(cx.listener(
                    move |s, _, _, cx| {
                        if let Some(m) = &mut s.menu
                            && m.row != Some(index)
                        {
                            m.row = Some(index);
                            cx.notify();
                        }
                    },
                ))
            } else {
                item.id(("disabled-command", index))
            };
            let item = item
                .role(if entry.checked.is_some() {
                    Role::MenuItemCheckBox
                } else {
                    Role::MenuItem
                })
                .aria_label(entry.text)
                .aria_selected(current)
                .when_some(entry.checked, |s, b| s.aria_toggled(b.into()))
                .when(!entry.key.is_empty(), |s| s.aria_keyshortcuts(entry.key));
            if menu.which == 3 {
                language_grid = language_grid.child(item.w(px(206.)));
            } else {
                popup = popup.child(item);
            }
        }
        if menu.which == 3 {
            popup = popup.child(language_grid);
        }
        popup
    }
}
