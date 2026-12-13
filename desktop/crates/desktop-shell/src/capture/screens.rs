use super::*;

fn check_json(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, dir: &Path, history: bool) {
    use crate::readout::SelectionProbe;
    let document = app.read(cx).json.as_ref().unwrap().state.clone();
    let original = app.read(cx).view().record().unwrap().json();
    assert_eq!(document.read(cx).value().as_ref(), original);
    let focus = document.read(cx).focus_handle(cx);
    w.focus(&focus, cx);
    let key = |key: &'static str, w: &mut Window, cx: &mut App| {
        let _ = w.draw(cx);
        w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
    };
    for k in ["ctrl-home", "shift-right"] {
        key(k, w, cx);
    }
    assert_eq!(document.read(cx).selected_value().as_ref(), "{");
    key("ctrl-c", w, cx);
    assert_eq!(cx.global::<SelectionProbe>().0, "{");
    key("ctrl-a", w, cx);
    assert_eq!(document.read(cx).selected_value().as_ref(), original);
    key("backspace", w, cx);
    assert_eq!(document.read(cx).value().as_ref(), original);
    key("ctrl-end", w, cx);
    w.focus(&app.read(cx).focus.clone(), cx);
    let before = app.read(cx).view().record().unwrap().pos;
    if history {
        let item = app.read(cx).view().active;
        perform(app, w, cx, Op::Activity(usize::from(item.0 == 0), 0));
        let v = app.read(cx).view();
        assert_eq!(v.tab, Tab::Json);
        assert_ne!(v.record().unwrap().pos, before);
        assert_eq!(
            app.read(cx).json.as_ref().unwrap().text.as_ref(),
            v.record().unwrap().json()
        );
        perform(app, w, cx, Op::Activity(item.0, item.1));
    } else {
        let idx = app.read(cx).view().selected.unwrap();
        perform(app, w, cx, Op::Select(usize::from(idx == 0)));
        let v = app.read(cx).view();
        assert_eq!(v.tab, Tab::Json);
        assert_ne!(v.record().unwrap().pos, before);
        assert_eq!(
            app.read(cx).json.as_ref().unwrap().text.as_ref(),
            v.record().unwrap().json()
        );
        perform(app, w, cx, Op::Select(idx));
    }
    key("ctrl-c", w, cx);
    assert_eq!(cx.global::<SelectionProbe>().0, original);
    cx.global_mut::<SelectionProbe>().0.clear();
    app.update(cx, |s, cx| {
        s.command(Cmd::Theme(!s.dark), w, cx);
        s.message.clear();
    });
    resize(w, cx, 820., 500.);
    save(
        app,
        w,
        cx,
        dir,
        if history {
            "ntfs-activity-json-light"
        } else {
            "ntfs-json-light"
        },
    );
    perform(app, w, cx, Op::Tab(Tab::Fields));
    save(
        app,
        w,
        cx,
        dir,
        if history {
            "ntfs-activity-fields-light"
        } else {
            "ntfs-fields-light"
        },
    );
    perform(app, w, cx, Op::Tab(Tab::Json));
    assert_eq!(app.read(cx).view().record().unwrap().pos, before);
    resize(w, cx, 1280., WINDOW_HEIGHT);
    app.update(cx, |s, cx| s.command(Cmd::Theme(!s.dark), w, cx));
    println!("PASS JSON readonly selection, copy, change, restore history={history}");
}

pub(super) fn audit(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, dir: &Path) {
    let prefix = if app.read(cx).product == Product::Ntfs {
        "ntfs"
    } else {
        "mail"
    };
    let nt = prefix == "ntfs";
    let shoot =
        |tag: &str, w: &mut Window, cx: &mut App| save(app, w, cx, dir, &format!("{prefix}-{tag}"));
    let original = app.read(cx).case.clone().unwrap();
    let command = |cmd, w: &mut Window, cx: &mut App| app.update(cx, |s, cx| s.command(cmd, w, cx));
    command(Cmd::Settings, w, cx);
    shoot("hash", w, cx);
    command(Cmd::Menu(0), w, cx);
    shoot("settings-menu", w, cx);
    command(Cmd::Dismiss, w, cx);
    command(Cmd::SourceHelp, w, cx);
    resize(w, cx, 820., 500.);
    shoot("help", w, cx);
    command(Cmd::SourceHelp, w, cx);
    let old = app.read(cx).paths.clone();
    app.update(cx,|s,_|{
        s.changed_sources=true;
        s.paths=vec![PathBuf::from(if nt{r"C:\자료\원본 수집 자료\이름이 길고 여러 폴더에 걸쳐 보관된 변경 저널을 확인하기 위한 검수용 사례\$J"}else{r"C:\자료\원본 수집 자료\메일 증거 수집\오랫동안 유지한 수신함과 보낸 메일함을 한 번에 복사한 장기 보관용 메일 자료 검수본.mbox"})];
    });
    shoot("long", w, cx);
    app.update(cx, |s, _| {
        s.paths = old;
        s.changed_sources = false;
    });
    command(Cmd::SourceHelp, w, cx);
    command(Cmd::SourceHelp, w, cx);
    resize(w, cx, 1280., WINDOW_HEIGHT);
    app.update(cx, |s, _| {
        s.changed_sources = true;
        s.discovered.extend(s.paths.iter().cloned());
        s.message = "폴더에서 찾은 파일을 확인하세요.".into();
    });
    shoot("discovered", w, cx);
    app.update(cx, |s, _| {
        s.discovered.clear();
        s.changed_sources = false;
        s.message.clear();
        s.busy = Some(Cancel::default());
    });
    shoot("busy", w, cx);
    command(Cmd::Cancel, w, cx);
    assert!(app.read(cx).case.is_some());
    shoot("cancel", w, cx);
    app.update(cx, |s, _| {
        s.message = "이 폴더에서 지원하는 자료를 찾지 못했습니다.".into()
    });
    shoot("error", w, cx);
    command(Cmd::Resume, w, cx);
    app.update(cx, |s, _| s.message.clear());
    shoot("start", w, cx);
    // Sample the menu before sorting can wake the independent overlay scrollbar.
    motion_probe(app, w, cx, dir, prefix);
    let mut q = app.read(cx).view().query.clone();
    for (step, expected) in ["date+", "date-", ""].into_iter().enumerate() {
        q.order("date");
        perform(app, w, cx, Op::Query(q.clone()));
        assert_eq!(app.read(cx).view().query.sort, expected);
        if step == 0 {
            let s = app.read(cx);
            s.list.scroll_to_item(s.view().selected.unwrap());
            shoot("sort", w, cx);
        }
    }
    perform(
        app,
        w,
        cx,
        Op::Query(Query {
            text: "no-matches-0000".into(),
            ..Default::default()
        }),
    );
    assert_eq!(app.read(cx).view().count(), 0);
    shoot("none", w, cx);
    command(Cmd::Menu(0), w, cx);
    shoot("none-menu", w, cx);
    command(Cmd::Dismiss, w, cx);
    perform(app, w, cx, Op::Query(Query::default()));
    if nt {
        perform(
            app,
            w,
            cx,
            Op::Query(Query {
                limit: 50,
                start: 50,
                ..Default::default()
            }),
        );
        shoot("page", w, cx);
        perform(
            app,
            w,
            cx,
            Op::Query(Query {
                files: true,
                text: "report".into(),
                ..Default::default()
            }),
        );
        shoot("files", w, cx);
        command(Cmd::Paths, w, cx);
        shoot("short", w, cx);
        command(Cmd::Paths, w, cx);
        for (tab, name) in [
            (Tab::Fields, "fields"),
            (Tab::Json, "json"),
            (Tab::Hex, "hex"),
        ] {
            perform(app, w, cx, Op::Tab(tab));
            shoot(name, w, cx);
            if tab == Tab::Json {
                check_json(app, w, cx, dir, name == "activity-json");
            }
        }
        app.update(cx, |s, cx| {
            s.jump.update(cx, |j, cx| j.set_value("0xZZ", w, cx))
        });
        command(Cmd::Jump, w, cx);
        shoot("jump-error", w, cx);
        perform(app, w, cx, Op::History);
        for (tab, name) in [
            (Tab::Overview, "activity"),
            (Tab::Fields, "activity-fields"),
            (Tab::Json, "activity-json"),
        ] {
            perform(app, w, cx, Op::Tab(tab));
            shoot(name, w, cx);
            if tab == Tab::Json {
                check_json(app, w, cx, dir, name == "activity-json");
            }
        }
        perform(app, w, cx, Op::Back);
        perform(
            app,
            w,
            cx,
            Op::Query(Query {
                reasons: 0x3000,
                ..Default::default()
            }),
        );
        shoot("applied", w, cx);
        command(Cmd::Filters, w, cx);
        resize(w, cx, 900., 570.);
        app.update(cx, |s, cx| {
            s.usn.update(cx, |i, cx| i.set_value("-2", w, cx))
        });
        command(Cmd::Usn(false), w, cx);
        shoot("usn-error", w, cx);
        resize(w, cx, 1280., WINDOW_HEIGHT);
        command(Cmd::Filters, w, cx);
        app.update(cx, |s, cx| s.usn.update(cx, |i, cx| i.set_value("", w, cx)));
    } else {
        let source = Some(original.info.sources[0].id.clone());
        perform(
            app,
            w,
            cx,
            Op::Query(Query {
                source,
                ..Default::default()
            }),
        );
        shoot("source", w, cx);
        perform(app, w, cx, Op::Tab(Tab::Attachments));
        let csv = app
            .read(cx)
            .view()
            .detail
            .as_ref()
            .unwrap()
            .attachments
            .iter()
            .position(|a| a.name.ends_with(".csv"))
            .unwrap();
        perform(app, w, cx, Op::Attachment(csv));
        shoot("csv", w, cx);
        perform(app, w, cx, Op::Tab(Tab::Body));
        command(Cmd::Density, w, cx);
        shoot("compact", w, cx);
        command(Cmd::Density, w, cx);
        perform(app, w, cx, Op::Tab(Tab::Headers));
        shoot("headers", w, cx);
        let index = app
            .read(cx)
            .view()
            .messages
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|m| m.count == 0)
            .unwrap();
        perform(app, w, cx, Op::Select(index));
        perform(app, w, cx, Op::Tab(Tab::Attachments));
        shoot("no-attachment", w, cx);
        perform(app, w, cx, Op::Tab(Tab::Findings));
        if !app
            .read(cx)
            .view()
            .detail
            .as_ref()
            .unwrap()
            .findings
            .is_empty()
        {
            for i in 0..app.read(cx).view().len() {
                perform(app, w, cx, Op::Select(i));
                if app
                    .read(cx)
                    .view()
                    .detail
                    .as_ref()
                    .unwrap()
                    .findings
                    .is_empty()
                {
                    break;
                }
            }
        }
        assert!(
            app.read(cx)
                .view()
                .detail
                .as_ref()
                .unwrap()
                .findings
                .is_empty()
        );
        shoot("no-finding", w, cx);
    }
    app.update(cx, |s, cx| {
        s.input.update(cx, |i, cx| i.set_value("", w, cx));
        s.accept(original, None, w, cx);
        s.busy = Some(Cancel::default());
        s.saving = true;
    });
    shoot("saving", w, cx);
    app.update(cx, |s, _| {
        s.saving = false;
        s.busy = None;
    });
    let out = PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join(if nt {
        "sample-results.csv"
    } else {
        "sample-message.eml"
    });
    perform(app, w, cx, Op::Save(out.clone(), false));
    let bytes = std::fs::read(&out).unwrap();
    assert!(!bytes.is_empty());
    println!("PASS {prefix} saved bytes={}", bytes.len());
    shoot("saved", w, cx);
    app.update(cx, |s, _| s.message.clear());
    println!("PASS {prefix} audit states");
}

pub(super) async fn recover(app: &Entity<Desktop>, nt: bool, cx: &mut AsyncWindowContext) {
    cx.update(|w, cx| {
        perform(
            app,
            w,
            cx,
            Op::Query(Query {
                text: "no-matches-0000".into(),
                ..Default::default()
            }),
        );
        app.update(cx, |s, cx| s.command(Cmd::ResetQuery, w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert!(app.read(cx).view().count() > 0 && app.read(cx).view().query.text.is_empty());
        app.update(cx, |s, cx| s.command(Cmd::Settings, w, cx));
    })
    .unwrap();
    pointer_click(app, cx, 118., 23.).await;
    cx.update(|w, cx| {
        let a = app.read(cx);
        assert!(
            !a.settings
                && if nt {
                    a.view().query.files
                } else {
                    a.view().query.anomalies
                }
        );
        app.update(cx, |s, cx| s.command(Cmd::Settings, w, cx));
    })
    .unwrap();
    pointer_click(app, cx, 50., 23.).await;
    cx.update(|_, cx| {
        let a = app.read(cx);
        assert!(!a.settings && !a.view().query.files && !a.view().query.anomalies);
    })
    .unwrap();
    println!("PASS reset, restore and switch from settings");
}

pub(super) async fn locations(
    app: &Entity<Desktop>,
    nt: bool,
    cx: &mut AsyncWindowContext,
    root: &Path,
) {
    let prefix = if nt { "ntfs" } else { "mail" };
    let (original, editor, output, old_count) = cx
        .update(|w, cx| {
            app.update(cx, |s, cx| s.command(Cmd::Settings, w, cx));
            resize(w, cx, 820., 500.);
            let _ = w.draw(cx);
            let state = app.read(cx);
            (
                state.paths.clone(),
                state.editors[0].input.clone(),
                state.output.clone(),
                state.case.as_ref().unwrap().info.total,
            )
        })
        .unwrap();
    cx.update(|w, cx| {
        assert_eq!(
            editor.read(cx).value().as_ref(),
            original[0].to_str().unwrap()
        );
        w.focus(&app.read(cx).focus.clone(), cx);
    })
    .unwrap();
    press(app, cx, "ctrl-l").await;
    cx.update(|w, cx| assert!(editor.read(cx).focus_handle(cx).is_focused(w)))
        .unwrap();
    press(app, cx, "ctrl-a").await;
    cx.update(|_, cx| {
        assert_eq!(
            editor.read(cx).selected_value().as_ref(),
            original[0].to_str().unwrap()
        )
    })
    .unwrap();
    press(app, cx, "backspace").await;
    cx.update(|w, cx| {
        assert!(app.read(cx).paths[0].as_os_str().is_empty());
        assert!(app.read(cx).changed_sources);
        editor.update(cx, |s, cx| s.replace_all("missing", w, cx));
        output.update(cx, |s, cx| {
            s.set_value(root.to_string_lossy().into_owned(), w, cx)
        });
    })
    .unwrap();
    press(app, cx, "enter").await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(
            s.settings && s.message.contains("전체 경로"),
            "paths={:?}, message={}, focus={}",
            s.paths,
            s.message,
            editor.read(cx).focus_handle(cx).is_focused(w)
        );
        assert_eq!(s.output_folder(cx).as_deref(), Some(root));
        assert_eq!(s.case.as_ref().unwrap().info.total, old_count);
        save(app, w, cx, root, &format!("{prefix}-path-error"));
        editor.update(cx, |e, cx| {
            e.replace_all(format!("\"{}\"", original[0].display()), w, cx)
        });
    })
    .unwrap();
    cx.update(|w, cx| {
        assert_eq!(
            app.read(cx).paths[0].to_string_lossy(),
            format!("\"{}\"", original[0].display())
        );
        save(app, w, cx, root, &format!("{prefix}-path-edit"));
    })
    .unwrap();
    press(app, cx, "enter").await;
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(!s.settings && !s.changed_sources, "{}", s.message);
        assert_eq!(s.paths, original);
        assert_eq!(s.case.as_ref().unwrap().info.total, old_count);
        output.update(cx, |o, cx| o.set_value("", w, cx));
        resize(w, cx, 1280., WINDOW_HEIGHT);
    })
    .unwrap();
    println!(
        "PASS {prefix} source path select-all, delete, edit, output, reject, quoted path and reopen count={old_count}"
    );
}

pub(super) async fn advanced(
    app: &Entity<Desktop>,
    nt: bool,
    cx: &mut AsyncWindowContext,
    root: &Path,
) {
    use crate::criteria::Change::*;
    let prefix = if nt { "ntfs" } else { "mail" };
    let command = |change, w: &mut Window, cx: &mut App| {
        app.update(cx, |s, cx| s.command(Cmd::Criteria(change), w, cx))
    };
    let before = cx
        .update(|w, cx| {
            resize(w, cx, 820., 500.);
            app.read(cx).view().query.clone()
        })
        .unwrap();
    press(app, cx, "ctrl-shift-f").await;
    cx.update(|w, cx| {
        let fill = |i: usize, text: &str, w: &mut Window, cx: &mut App| {
            let e = app
                .read(cx)
                .draft
                .as_ref()
                .expect("Ctrl+Shift+F opens search")
                .fields[i]
                .clone();
            e.update(cx, |s, cx| s.set_value(text.to_owned(), w, cx));
        };
        let values = if nt {
            [
                "report",
                "report-final.docx",
                "0x100000000002A",
                "281474976710661",
                "2026-01-15",
                "22:00:04",
                "2026-01-15",
                "22:00:04",
                "+09:00",
            ]
        } else {
            [
                "market-stall-map.png",
                "avery",
                "lina",
                "poster",
                "2025-11-21",
                "16:20",
                "2025-11-21",
                "16:20",
                "+00:00",
            ]
        };
        for (i, text) in values.iter().enumerate() {
            fill(i, text, w, cx);
        }
        if !nt {
            command(Scope(7), w, cx);
            command(Has(Some(true)), w, cx);
            command(Findings(true), w, cx);
            command(Clue(1), w, cx);
            command(Clue(2), w, cx);
            save(app, w, cx, root, "mail-clues");
            command(Clue(1), w, cx);
            command(Clue(2), w, cx);
            command(Findings(false), w, cx);
        }
        fill(7, "00:00", w, cx);
        command(Apply, w, cx);
        assert!(
            app.read(cx)
                .draft
                .as_ref()
                .unwrap()
                .error
                .contains("종료 시각")
        );
        assert_eq!(app.read(cx).view().query, before);
        save(app, w, cx, root, &format!("{prefix}-range-error"));
        fill(7, values[7], w, cx);
        command(Calendar(4), w, cx);
        save(app, w, cx, root, &format!("{prefix}-calendar"));
    })
    .unwrap();
    press(app, cx, "left").await;
    press(app, cx, "right").await;
    press(app, cx, "enter").await;
    cx.update(|w, cx| {
        save(app, w, cx, root, &format!("{prefix}-advanced"));
        command(Apply, w, cx);
    })
    .unwrap();
    settle(app, cx).await;
    let applied = cx
        .update(|w, cx| {
            assert_eq!(app.read(cx).view().count(), 1, "{}", app.read(cx).message);
            assert!(app.read(cx).draft.is_none());
            if nt {
                assert_eq!(
                    app.read(cx).view().evidence.as_ref().unwrap().offset(),
                    0x985c
                );
            } else {
                assert_eq!(
                    app.read(cx).view().message().unwrap().name,
                    "Harbor Market poster and booth map"
                );
            }
            resize(w, cx, 1280., WINDOW_HEIGHT);
            save(app, w, cx, root, &format!("{prefix}-filtered"));
            app.read(cx).view().query.clone()
        })
        .unwrap();
    press(app, cx, "ctrl-shift-f").await;
    cx.update(|w, cx| command(Reset, w, cx)).unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        assert!(app.read(cx).draft.is_none());
        assert_eq!(app.read(cx).view().query, applied);
        perform(app, w, cx, Op::Query(before));
    })
    .unwrap();
    println!(
        "PASS {prefix} advanced search shortcut, invalid range, calendar, one matched source, reset and cancel"
    );
}

pub(super) async fn disk_mail(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    let temp = PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap());
    let image = temp.join("Mail.raw");
    let dest = temp.join("Extracted");
    std::fs::create_dir(&dest).unwrap();
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| {
            s.paths.clear();
            s.settings = true;
            s.pending = None;
            s.sync_sources(w, cx);
            s.command(Cmd::Discover(Find::Image), w, cx);
            let f = s.finder.as_ref().unwrap();
            f.input
                .update(cx, |i, cx| i.set_value(image.display().to_string(), w, cx));
            f.destination
                .update(cx, |i, cx| i.set_value(dest.display().to_string(), w, cx));
            w.focus(&s.focus, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        save(app, w, cx, root, "mail-image");
        app.update(cx, |s, cx| s.command(Cmd::Discover(Find::Search), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        let scan = s
            .finder
            .as_ref()
            .unwrap()
            .disk
            .as_ref()
            .unwrap_or_else(|| panic!("{}", s.message));
        assert_eq!(scan.files.len(), 1);
        assert!(!scan.entire);
        save(app, w, cx, root, "mail-image-locations");
        app.update(cx, |s, cx| s.command(Cmd::Discover(Find::Entire), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        let scan = s.finder.as_ref().unwrap().disk.as_ref().unwrap();
        assert_eq!(scan.files.len(), 2);
        assert_ne!(scan.files[0].file_reference, scan.files[1].file_reference);
        resize(w, cx, 820., 500.);
        app.update(cx, |s, cx| s.command(Cmd::Discover(Find::Toggle(0)), w, cx));
    })
    .unwrap();
    cx.background_executor()
        .timer(std::time::Duration::from_millis(170))
        .await;
    cx.update(|w, cx| {
        save(app, w, cx, root, "mail-image-all");
        app.update(cx, |s, cx| {
            s.command(Cmd::Discover(Find::Add), w, cx);
            s.command(Cmd::Cancel, w, cx);
            assert!(s.origins.is_empty() && s.finder.as_ref().unwrap().checked.contains(&0));
        });
        save(app, w, cx, root, "mail-image-retry");
        app.update(cx, |s, cx| s.command(Cmd::Discover(Find::Add), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(s.finder.is_none(), "{}", s.message);
        assert_eq!(s.paths.len(), 1);
        let o = &s.origins[&s.paths[0]];
        assert!(o.manifest_path.exists());
        assert!(o.file_path.ends_with("Archives/example.eml"));
        resize(w, cx, 1280., WINDOW_HEIGHT);
        save(app, w, cx, root, "mail-image-added");
        app.update(cx, |s, cx| {
            s.command(Cmd::Discover(Find::Image), w, cx);
            let f = s.finder.as_ref().unwrap();
            f.input
                .update(cx, |i, cx| i.set_value(image.display().to_string(), w, cx));
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| app.update(cx, |s, cx| s.command(Cmd::Discover(Find::Entire), w, cx)))
        .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let f = app.read(cx).finder.as_ref().unwrap();
        assert!(f.existing.len() == 1 && f.existing.contains(&0));
        save(app, w, cx, root, "mail-image-existing");
        app.update(cx, |s, cx| s.command(Cmd::Discover(Find::Close), w, cx));
        app.update(cx, |s, cx| s.command(Cmd::Open, w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    press(app, cx, "ctrl-i").await;
    cx.update(|w,cx|{
        let s=app.read(cx);
        assert!(s.view().report.is_some(),"{}",s.message);
        let source=&s.case.as_ref().unwrap().info.sources[0];
        let o=source.image_origin.as_ref().unwrap();
        assert_eq!(source.sha256.to_lowercase(),o.extracted_sha256.to_lowercase());
        assert_eq!(source.rows,1);
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(),1);
        save(app,w,cx,root,"mail-image-origin");
        println!("PASS image default 1 entire 2 cancel retry 1 extracted mail and verified manifest, file reference and SHA-256");
    }).unwrap();
    press(app, cx, "escape").await;
}
pub(super) async fn intake_mail(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    let dir =
        PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join("Review mail");
    let nested = dir.join("보관함");
    let missing = dir.join("Missing.eml");
    std::fs::create_dir_all(&nested).unwrap();
    let partial = nested.join("Partial.mbox");
    std::fs::copy(std::env::var_os("FORENSIC_PARTIAL").unwrap(), &partial).unwrap();
    let other = nested.join("Headers.eml");
    std::fs::copy(std::env::var_os("FORENSIC_DUPLICATE_DATE").unwrap(), &other).unwrap();
    let cmd = |c: Cmd, w: &mut Window, cx: &mut App| app.update(cx, |s, cx| s.command(c, w, cx));
    let (original, selected) = cx
        .update(|w, cx| {
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    text: "poster".into(),
                    ..Default::default()
                }),
            );
            perform(app, w, cx, Op::Select(1));
            let selected = app.read(cx).view().message().unwrap().id.clone();
            let paths = app.read(cx).paths.clone();
            cmd(Cmd::Settings, w, cx);
            resize(w, cx, 820., 500.);
            w.focus(&app.read(cx).focus.clone(), cx);
            (paths, selected)
        })
        .unwrap();
    press(app, cx, "ctrl-shift-o").await;
    let input = cx
        .update(|w, cx| {
            let input = app.read(cx).finder.as_ref().unwrap().input.clone();
            input.update(cx, |i, cx| i.replace_all(dir.display().to_string(), w, cx));
            input
        })
        .unwrap();
    cx.update(|w, cx| {
        cmd(Cmd::Discover(Find::Recurse), w, cx);
        save(app, w, cx, root, "mail-find-folder");
        cmd(Cmd::Discover(Find::Search), w, cx);
        cmd(Cmd::Cancel, w, cx);
        assert!(app.read(cx).message.contains("취소"));
        assert_eq!(app.read(cx).paths, original);
        cmd(Cmd::Discover(Find::Search), w, cx);
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert!(
            app.read(cx)
                .finder
                .as_ref()
                .unwrap()
                .scan
                .as_ref()
                .unwrap()
                .hits
                .is_empty()
        );
        save(app, w, cx, root, "mail-find-empty");
        input.update(cx, |e, cx| {
            e.replace_all(dir.join("Missing").display().to_string(), w, cx)
        });
    })
    .unwrap();
    cx.update(|w, cx| cmd(Cmd::Discover(Find::Search), w, cx))
        .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert_eq!(
            app.read(cx)
                .finder
                .as_ref()
                .unwrap()
                .scan
                .as_ref()
                .unwrap()
                .issues
                .len(),
            1
        );
        save(app, w, cx, root, "mail-find-access");
        app.update(cx, |s, _| {
            let f = s.finder.as_mut().unwrap();
            f.scan = None;
            f.outlook = Some(view_logic::OutlookLocations {
                targets: vec![
                    view_logic::SearchTarget {
                        path: dir.clone(),
                        recurse: true,
                        is_file: false,
                    },
                    view_logic::SearchTarget {
                        path: nested.clone(),
                        recurse: false,
                        is_file: false,
                    },
                ],
                has_new_outlook: true,
            });
        });
        cmd(Cmd::Discover(Find::Scope(2)), w, cx);
        save(app, w, cx, root, "mail-find-outlook");
        cmd(Cmd::Discover(Find::Local), w, cx);
        cmd(Cmd::Discover(Find::Recurse), w, cx);
        input.update(cx, |e, cx| e.replace_all(dir.display().to_string(), w, cx));
    })
    .unwrap();
    cx.update(|w, cx| {
        w.focus(&app.read(cx).focus.clone(), cx);
    })
    .unwrap();
    press(app, cx, "ctrl-l").await;
    cx.update(|w, cx| {
        assert!(input.read(cx).focus_handle(cx).is_focused(w));
        assert_eq!(input.read(cx).value().as_ref(), dir.to_str().unwrap());
    })
    .unwrap();
    press(app, cx, "enter").await;
    cx.update(|w, cx| {
        let state = app.read(cx);
        let f = state.finder.as_ref().unwrap();
        assert!(f.scan.is_some(), "scan error {}", state.message);
        assert_eq!(f.scan.as_ref().unwrap().hits.len(), 2);
        assert!(f.checked.is_empty());
        cmd(Cmd::Discover(Find::All), w, cx);
        cmd(Cmd::Discover(Find::All), w, cx);
    })
    .unwrap();
    pointer_click(app, cx, 33., 232.).await;
    // The hidden window receives no frame ticks while GPUI animates the check mark.
    for _ in 0..16 {
        cx.update(|w, cx| {
            let _ = w.draw(cx);
        })
        .unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
    }
    cx.update(|w, cx| {
        assert!(app.read(cx).finder.as_ref().unwrap().checked.contains(&1));
        save(app, w, cx, root, "mail-find-files");
    })
    .unwrap();
    pointer_click(app, cx, 732., 460. - forensic_ui::caption::COMPACT_HEIGHT).await;
    cx.update(|w, cx| {
        let a = app.read(cx);
        assert!(
            a.finder.is_none()
                && a.settings
                && a.discovered.contains(&partial)
                && !a.paths.contains(&other)
        );
        assert_eq!(a.paths[..2], original);
        cmd(Cmd::Discover(Find::Open), w, cx);
    })
    .unwrap();
    for i in 0..50 {
        std::fs::copy(&other, nested.join(format!("Archive-{i:02}.eml"))).unwrap();
    }
    cx.update(|w, cx| {
        let path = app.read(cx).finder.as_ref().unwrap().input.clone();
        path.update(cx, |p, cx| p.replace_all(dir.display().to_string(), w, cx));
    })
    .unwrap();
    cx.update(|w, cx| cmd(Cmd::Discover(Find::Search), w, cx))
        .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let f = app.read(cx).finder.as_ref().unwrap();
        assert_eq!(f.scan.as_ref().unwrap().hits.len(), 52);
        assert!(f.existing.contains(&51));
        cmd(Cmd::Discover(Find::Toggle(0)), w, cx);
        cmd(Cmd::Discover(Find::Page(50)), w, cx);
        cmd(Cmd::Discover(Find::Toggle(51)), w, cx);
        cmd(Cmd::Discover(Find::Toggle(50)), w, cx);
        assert_eq!(app.read(cx).finder.as_ref().unwrap().checked.len(), 2);
        save(app, w, cx, root, "mail-find-page");
        cmd(Cmd::Discover(Find::Page(0)), w, cx);
        assert!(app.read(cx).finder.as_ref().unwrap().checked.contains(&0));
        cmd(Cmd::Discover(Find::All), w, cx);
        assert_eq!(app.read(cx).finder.as_ref().unwrap().checked.len(), 51);
    })
    .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        assert_eq!(app.read(cx).paths.len(), 3);
        resize(w, cx, 1280., WINDOW_HEIGHT);
        save(app, w, cx, root, "mail-intake-added");
        cmd(Cmd::Open, w, cx);
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let a = app.read(cx);
        let p = a.pending.as_ref().unwrap();
        assert_eq!(p.info.total, 25);
        assert!(p.info.issues > 0 && p.info.skipped.is_empty());
        save(app, w, cx, root, "mail-intake-issues");
    })
    .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        app.update(cx, |s, cx| {
            s.merge_mail(vec![missing.clone()], false, w, cx)
        });
        cmd(Cmd::Open, w, cx);
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let a = app.read(cx);
        assert_eq!(a.pending.as_ref().unwrap().info.skipped.len(), 1);
        assert_eq!(a.case.as_ref().unwrap().info.total, 24);
        save(app, w, cx, root, "mail-intake-partial");
        cmd(Cmd::Review(Review::Resume), w, cx);
        let a = app.read(cx);
        assert!(a.pending.is_none() && !a.settings);
        assert_eq!(a.view().message().unwrap().id, selected);
        cmd(Cmd::Theme(!app.read(cx).dark), w, cx);
        app.update(cx, |s, cx| {
            s.paths = vec![missing.clone()];
            s.command(Cmd::Settings, w, cx);
            s.command(Cmd::Open, w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert!(app.read(cx).pending.as_ref().unwrap().empty_mail());
        resize(w, cx, 820., 500.);
        save(app, w, cx, root, "mail-intake-empty");
        cmd(Cmd::Review(Review::Edit), w, cx);
        cmd(Cmd::Theme(!app.read(cx).dark), w, cx);
        app.update(cx, |s, cx| {
            s.paths = original;
            s.paths.push(partial.clone());
            s.paths.push(missing.clone());
            s.command(Cmd::Open, w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let pending = app.read(cx).pending.as_ref().unwrap().session.clone();
        cmd(Cmd::Review(Review::Use), w, cx);
        let a = app.read(cx);
        assert!(Arc::ptr_eq(&pending, &a.case.as_ref().unwrap().session));
        assert!(!a.settings && a.paths.len() == 3 && !a.paths.contains(&missing));
        assert_eq!(a.view().query.text, "poster");
        assert_eq!(a.view().message().unwrap().id, selected);
        resize(w, cx, 1280., WINDOW_HEIGHT);
    })
    .unwrap();
    println!(
        "PASS mail discovery cancellation, recursion, mouse, paging, duplicates, explicit subset, staged issues, zero, rejection, reuse and selection"
    );
}

pub(super) async fn related(
    app: &Entity<Desktop>,
    nt: bool,
    cx: &mut AsyncWindowContext,
    root: &Path,
) {
    if nt {
        let before = cx
            .update(|w, cx| {
                perform(
                    app,
                    w,
                    cx,
                    Op::Query(Query {
                        usn: Some(38944),
                        ..Default::default()
                    }),
                );
                perform(app, w, cx, Op::Tab(Tab::Hex));
                w.focus(&app.read(cx).focus.clone(), cx);
                let v = app.read(cx).view();
                assert_eq!(v.record().unwrap().usn, 38944);
                (v.query.clone(), v.evidence.as_ref().unwrap().hex())
            })
            .unwrap();
        press(app, cx, "ctrl-r").await;
        cx.update(|w, cx| {
            assert!(
                app.read(cx).view().query.nearby.is_some(),
                "{}",
                app.read(cx).message
            );
            assert_eq!(
                app.read(cx).view().evidence.as_ref().unwrap().offset(),
                0x985c
            );
            save(app, w, cx, root, "ntfs-nearby");
            perform(app, w, cx, Op::Nearby(1));
            let v = app.read(cx).view();
            assert_eq!(v.count(), 3);
            assert_eq!(v.nt.as_ref().unwrap().distinct_files, Some(2));
            assert_eq!(v.selected, Some(2));
            perform(app, w, cx, Op::Select(1));
            perform(app, w, cx, Op::Tab(Tab::Overview));
            resize(w, cx, 820., 500.);
            save(app, w, cx, root, "ntfs-nearby-short");
            resize(w, cx, 1280., WINDOW_HEIGHT);
        })
        .unwrap();
        press(app, cx, "escape").await;
        cx.update(|w, cx| {
            let v = app.read(cx).view();
            assert_eq!(v.query, before.0);
            assert_eq!(v.tab, Tab::Hex);
            assert_eq!(v.evidence.as_ref().unwrap().hex(), before.1);
            assert_eq!(v.evidence.as_ref().unwrap().offset(), 0x985c);
            perform(app, w, cx, Op::History);
            let row = app.read(cx).view().active;
            perform(app, w, cx, Op::Nearby(30));
            perform(app, w, cx, Op::Parent);
            assert_eq!(app.read(cx).view().active, row);
            assert!(app.read(cx).view().history.is_some());
        })
        .unwrap();
        press(app, cx, "ctrl-shift-r").await;
        cx.update(|w, cx| {
            let v = app.read(cx).view();
            assert!(v.comparison.is_some(), "{}", app.read(cx).message);
            save(app, w, cx, root, "ntfs-compare");
        })
        .unwrap();
        pointer_click(app, cx, 109., 389.).await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().active.0, 1, "parent row click"))
            .unwrap();
        press(app, cx, "up").await;
        press(app, cx, "left").await;
        cx.update(|w, cx| {
            assert_eq!(
                app.read(cx).view().evidence.as_ref().unwrap().offset(),
                0x97fc
            );
            save(app, w, cx, root, "ntfs-compare-before");
        })
        .unwrap();
        press(app, cx, "escape").await;
        press(app, cx, "right").await;
        cx.update(|w, cx| {
            assert_eq!(
                app.read(cx).view().evidence.as_ref().unwrap().offset(),
                0x985c
            );
            resize(w, cx, 820., 500.);
            save(app, w, cx, root, "ntfs-compare-after");
        })
        .unwrap();
        press(app, cx, "escape").await;
        press(app, cx, "down").await;
        cx.update(|w, cx| {
            assert_eq!(app.read(cx).view().active.0, 1);
            save(app, w, cx, root, "ntfs-compare-parent");
        })
        .unwrap();
        press(app, cx, "escape").await;
        cx.update(|w,cx|{
            resize(w,cx,1280.,WINDOW_HEIGHT);
            let v=app.read(cx).view();
            assert_eq!(v.active,(2,1));
            assert!(v.history.is_some());
            assert_eq!(v.evidence.as_ref().unwrap().offset(),0x985c);
            perform(app, w, cx, Op::Back);
            perform(app, w, cx, Op::Query(Query::default()));
            println!("PASS ntfs comparison name bytes 0x97FC and 0x985C, both sides, parent and history return");
        })
        .unwrap();
        println!("PASS ntfs related time window, file count, history, filters and 0x985C return");
        return;
    }
    let id = cx
        .update(|w, cx| {
            let source = PathBuf::from(std::env::var_os("FORENSIC_DUPLICATE_DATE").unwrap());
            let folder = source.parent().unwrap().join("Conversation");
            let folder = if folder.is_dir() {
                folder
            } else {
                PathBuf::from(std::env::var_os("FORENSIC_MAIL_FIXTURES").unwrap())
                    .join("conversation-history")
            };
            let paths = ["01-original.eml", "02-change.eml", "03-follow-up.eml"]
                .map(|n| folder.join(n))
                .to_vec();
            let case = Case::open(Product::Mail, &paths, &Cancel::default()).unwrap();
            let source = case.info.sources[1].id.clone();
            app.update(cx, |s, cx| {
                s.paths = paths;
                s.input.update(cx, |i, cx| i.set_value("", w, cx));
                s.accept(case, None, w, cx);
                w.focus(&s.focus, cx);
            });
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    source: Some(source),
                    ..Default::default()
                }),
            );
            let v = app.read(cx).view();
            assert_eq!(v.count(), 1);
            v.message().unwrap().id.clone()
        })
        .unwrap();
    press(app, cx, "ctrl-r").await;
    let t = cx
        .update(|w, cx| {
            let t = app.read(cx).view().thread.clone().expect("conversation");
            assert_eq!(t.status, "Changed");
            assert_eq!(t.members.len(), 3);
            assert!(t.links.iter().any(|l| l.related.is_none()));
            save(app, w, cx, root, "mail-conversation");
            t
        })
        .unwrap();
    pointer_click(app, cx, 1217., 295.).await;
    cx.update(|w, cx| {
        let earlier = t.earlier.as_ref().unwrap();
        let field = earlier
            .fields
            .iter()
            .find(|f| f.name == "Reply-To")
            .unwrap();
        let span = field.range.as_ref().unwrap();
        assert_eq!(app.read(cx).view().tab, Tab::Hex, "click previous Reply-To");
        assert_eq!(app.read(cx).view().message().unwrap().id, earlier.id);
        let e = app.read(cx).view().evidence.as_ref().unwrap();
        assert_eq!(e.offset(), span.offset);
        assert!(String::from_utf8_lossy(e.selected()).contains("case+original@example.com"));
        save(app, w, cx, root, "mail-earlier-header");
    })
    .unwrap();
    press(app, cx, "escape").await;
    let offset = cx
        .update(|w, cx| {
            assert!(app.read(cx).focus.is_focused(w));
            assert_eq!(app.read(cx).view().message().unwrap().id, id);
            resize(w, cx, 820., 500.);
            let _ = w.draw(cx);
            app.read(cx).details.set_offset(point(px(0.), px(-900.)));
            save(app, w, cx, root, "mail-references");
            let offset = app.read(cx).details.offset();
            assert!(offset.y < px(0.));
            offset
        })
        .unwrap();
    pointer_click(app, cx, 761., 323.).await;
    press(app, cx, "ctrl-r").await;
    cx.update(|w, cx| {
        assert_ne!(app.read(cx).view().message().unwrap().id, id);
        assert_eq!(
            app.read(cx).view().thread.as_ref().unwrap().status,
            "Unchanged"
        );
        save(app, w, cx, root, "mail-followup");
    })
    .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        let _ = w.draw(cx);
        let s = app.read(cx);
        assert!(s.focus.is_focused(w));
        assert_eq!(s.view().message().unwrap().id, id);
        assert_eq!(s.details.offset(), offset);
        assert_eq!(s.view().tab, Tab::Conversation);
        assert_eq!(s.view().count(), 1);
        assert!(s.view().parent.is_none());
        resize(w, cx, 1280., WINDOW_HEIGHT);
    })
    .unwrap();
    println!(
        "PASS mail related references, changed and unchanged Reply-To, earlier header, scroll and source return"
    );
}

pub(super) fn store_tree(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, root: &Path) {
    // The screenshot contains only synthetic folder paths. The PST and OST queries run separately.
    perform(
        app,
        w,
        cx,
        Op::Query(Query {
            text: "empty-sample".into(),
            ..Default::default()
        }),
    );
    app.update(cx, |s, _| {
        let c = s.case.as_mut().unwrap();
        assert_eq!(c.view.count(), 0);
        let info = Arc::make_mut(&mut c.info);
        info.sources[0].path = PathBuf::from("Sample.pst");
        let source = info.sources[0].id.clone();
        info.folders = [
            (1, None, "/개인 폴더"),
            (2, Some(1), "/개인 폴더/받은 편지함"),
            (3, Some(1), "/개인 폴더/보낸 편지함"),
            (4, Some(2), "/개인 폴더/받은 편지함/계약서"),
            (5, Some(2), "/개인 폴더/받은 편지함/회의 자료와 정산 내역"),
            (6, Some(4), "/개인 폴더/받은 편지함/계약서/2026년"),
        ]
        .map(|(node_id, parent_node_id, path)| view_logic::MailFolder {
            source_id: source.clone(),
            node_id,
            parent_node_id,
            name: path.rsplit('/').next().unwrap().to_owned(),
            path: path.to_owned(),
        })
        .to_vec();
        c.view.query.source = Some(source);
        c.view.query.folder = Some(4);
        c.view.query.include_children = true;
    });
    save(app, w, cx, root, "mail-folders");
    resize(w, cx, 820., 500.);
    app.update(cx, |s, cx| s.command(Cmd::ToggleFolders, w, cx));
    save(app, w, cx, root, "mail-folders-narrow");
    app.update(cx, |s, cx| s.command(Cmd::ToggleFolders, w, cx));
    resize(w, cx, 1280., WINDOW_HEIGHT);
}
pub(super) async fn language(
    app: &Entity<Desktop>,
    nt: bool,
    cx: &mut AsyncWindowContext,
    root: &Path,
) {
    let prefix = if nt { "ntfs" } else { "mail" };
    let snapshot = |s: &Desktop, cx: &App| {
        let v = s.view();
        (
            v.query.clone(),
            v.tab,
            v.selected,
            v.active,
            v.record()
                .map(|r| (r.name().to_owned(), r.pos, r.date(), r.path())),
            v.message()
                .map(|m| (m.id.clone(), m.name.clone(), m.date.clone())),
            v.evidence
                .as_ref()
                .map(|e| (e.offset(), e.selected().to_vec())),
            s.output.read(cx).value().to_string(),
            s.paths.clone(),
            s.input.read(cx).value().to_string(),
        )
    };
    let before = cx
        .update(|w, cx| {
            resize(w, cx, 1280., 784.);
            app.update(cx, |s, cx| s.command(Cmd::Resume, w, cx));
            perform(app, w, cx, Op::Query(Query::default()));
            perform(app, w, cx, Op::Select(if nt { 2 } else { 0 }));
            perform(app, w, cx, Op::Tab(if nt { Tab::Hex } else { Tab::Body }));
            app.update(cx, |s, cx| {
                let dest =
                    PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join("설정");
                std::fs::create_dir_all(&dest).unwrap();
                s.output
                    .update(cx, |f, cx| f.set_value(dest.display().to_string(), w, cx));
                w.focus(&s.focus, cx);
            });
            let state = snapshot(app.read(cx), cx);
            assert!(state.7.ends_with("설정"));
            assert!(if nt {
                state.4.is_some() && state.6.is_some()
            } else {
                state.5.is_some()
            });
            state
        })
        .unwrap();
    for key in ["alt-v", "end", "up", "up", "enter"] {
        press(app, cx, key).await;
    }
    cx.update(|w, cx| {
        assert!(forensic_locale::english());
        assert_eq!(snapshot(app.read(cx), cx), before);
        save(app, w, cx, root, &format!("{prefix}-english"));
        resize(w, cx, 820., 500.);
        save(app, w, cx, root, &format!("{prefix}-english-small"));
        resize(w, cx, 1280., 784.);
    })
    .unwrap();
    press(app, cx, "alt-v").await;
    cx.update(|w, cx| save(app, w, cx, root, &format!("{prefix}-english-menu")))
        .unwrap();
    press(app, cx, "escape").await;
    press(app, cx, "ctrl-shift-f").await;
    cx.update(|w, cx| {
        save(app, w, cx, root, &format!("{prefix}-english-advanced"));
        app.update(cx, |s, cx| {
            s.command(Cmd::Criteria(crate::criteria::Change::Calendar(4)), w, cx)
        });
        assert!(app.read(cx).draft.is_some());
        save(app, w, cx, root, &format!("{prefix}-english-calendar"));
    })
    .unwrap();
    press(app, cx, "escape").await;
    press(app, cx, "escape").await;
    press(app, cx, "f1").await;
    cx.update(|w, cx| {
        assert!(app.read(cx).guide.is_some());
        save(app, w, cx, root, &format!("{prefix}-english-help"));
    })
    .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w,cx|{
        app.update(cx,|s,cx|s.command(Cmd::Settings,w,cx));
        assert!(app.read(cx).settings);
        resize(w,cx,900.,570.);
        save(app,w,cx,root,&format!("{prefix}-english-settings"));
        app.update(cx, |s,cx|{
            s.command(Cmd::Language(0),w,cx);
            s.command(Cmd::Resume,w,cx);
        });
        assert!(!forensic_locale::english());
        assert_eq!(snapshot(app.read(cx),cx),before);
        println!("PASS English {prefix} via keyboard and back without changing source, record, query, bytes or destination");
    }).unwrap();
    settings_navigation(app, cx, root, prefix).await;
    cx.update(|_, cx| assert_eq!(snapshot(app.read(cx), cx), before))
        .unwrap();
    println!(
        "PASS {prefix} settings button, Ctrl+comma, arrows/Tab/Space/Enter, theme selection at two sizes and return with case intact"
    );
}

async fn settings_navigation(
    app: &Entity<Desktop>,
    cx: &mut AsyncWindowContext,
    root: &Path,
    prefix: &str,
) {
    let original = cx
        .update(|w, cx| {
            resize(w, cx, 1280., 784.);
            let s = app.read(cx);
            assert!(!s.settings && s.case.is_some());
            let dark = s.dark;
            w.focus(&s.focus.clone(), cx);
            dark
        })
        .unwrap();
    let check = |cx: &mut AsyncWindowContext, dark: bool| {
        cx.update(|_, cx| {
            let s = app.read(cx);
            assert!(s.settings && s.menu.is_none());
            assert_eq!(s.dark, dark);
            let bg = forensic_ui::Palette::current(cx).bg;
            assert!(if dark { bg < 0x404040 } else { bg > 0xbbbbbb });
        })
        .unwrap();
    };
    pointer_click(app, cx, 1196., 23.).await;
    check(cx, original);
    for (x, dark) in [(67., true), (155., false), (155., false)] {
        pointer_click(app, cx, x, 129.).await;
        check(cx, dark);
    }
    cx.update(|w, cx| save(app, w, cx, root, &format!("{prefix}-settings-light")))
        .unwrap();
    for (key, dark) in [
        ("left", true),
        ("right", false),
        ("shift-tab", false),
        ("space", true),
        ("tab", true),
        ("enter", false),
    ] {
        press(app, cx, key).await;
        check(cx, dark);
    }
    pointer_click(app, cx, 1196., 23.).await;
    cx.update(|_, cx| assert!(!app.read(cx).settings)).unwrap();
    press(app, cx, "ctrl-,").await;
    check(cx, false);
    cx.update(|w, cx| resize(w, cx, 820., 500.)).unwrap();
    for (x, dark) in [(60., true), (60., true), (135., false), (60., true)] {
        pointer_click(app, cx, x, 119.).await;
        check(cx, dark);
    }
    cx.update(|w, cx| save(app, w, cx, root, &format!("{prefix}-settings-dark")))
        .unwrap();
    if !original {
        pointer_click(app, cx, 135., 119.).await;
    }
    check(cx, original);
    press(app, cx, "escape").await;
    cx.update(|_, cx| assert!(!app.read(cx).settings)).unwrap();
}

pub(super) async fn indices(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    use view_logic::IndexMode::*;
    let folder = PathBuf::from(std::env::var_os("FORENSIC_SNAPSHOT_FIXTURE").unwrap());
    let out = PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join("Indices");
    std::fs::create_dir(&out).unwrap();
    cx.update(|w, cx| {
        resize(w, cx, 820., 500.);
        app.update(cx, |s, cx| {
            s.paths = vec![folder.join("$J"), folder.join("$MFT")];
            s.sync_sources(w, cx);
            s.command(Cmd::Settings, w, cx);
            s.command(Cmd::Index(IndexAction::Show), w, cx);
            s.command(Cmd::Index(IndexAction::Mode(Sequential)), w, cx);
            s.index_folder.update(cx, |e, cx| {
                e.set_value(out.join("missing").display().to_string(), w, cx)
            });
        });
        app.update(cx, |s, cx| s.command(Cmd::Index(IndexAction::Apply), w, cx));
        assert!(app.read(cx).index_before.is_some() && !app.read(cx).message.is_empty());
        save(app, w, cx, root, "index-invalid");
        app.update(cx, |s, cx| {
            s.command(Cmd::Index(IndexAction::Close), w, cx);
            assert!(s.index_plan(cx).folder.is_none());
            s.command(Cmd::Index(IndexAction::Show), w, cx);
            s.command(Cmd::Index(IndexAction::Mode(Sequential)), w, cx);
        });
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| {
            s.index_folder
                .update(cx, |e, cx| e.set_value(out.display().to_string(), w, cx));
            s.command(Cmd::Index(IndexAction::Reuse), w, cx);
        });
        save(app, w, cx, root, "index-mode");
        app.update(cx, |s, cx| {
            s.command(Cmd::Index(IndexAction::Apply), w, cx);
            s.command(Cmd::Open, w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    let original = cx
        .update(|w, cx| {
            let s = app.read(cx);
            let case = s.case.as_ref().unwrap();
            assert_eq!(
                case.index_run.as_ref().unwrap().0.mode,
                Sequential,
                "{}",
                s.message
            );
            assert_eq!(case.info.sources.len(), 2);
            assert_eq!(case.info.total, 393);
            let session = case.session.clone();
            assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
            app.update(cx, |s, cx| {
                s.command(Cmd::Settings, w, cx);
                s.command(Cmd::Open, w, cx);
            });
            session
        })
        .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let case = app.read(cx).case.as_ref().unwrap();
        assert!(case.index_run.as_ref().unwrap().1);
        assert!(std::sync::Arc::ptr_eq(&original, &case.session));
        app.update(cx, |s, cx| {
            s.command(Cmd::Settings, w, cx);
            s.command(Cmd::Index(IndexAction::Show), w, cx);
        });
        save(app, w, cx, root, "index-reuse");
        app.update(cx, |s, cx| {
            s.command(Cmd::Index(IndexAction::Mode(Parallel)), w, cx);
            s.command(Cmd::Index(IndexAction::Apply), w, cx);
            s.command(Cmd::Open, w, cx);
            s.command(Cmd::Cancel, w, cx);
            assert!(std::sync::Arc::ptr_eq(
                &original,
                &s.case.as_ref().unwrap().session
            ));
            s.command(Cmd::Open, w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    press(app, cx, "ctrl-i").await;
    cx.update(|w,cx|{
        let s=app.read(cx);
        let case=s.case.as_ref().unwrap();
        assert_eq!(case.index_run.as_ref().unwrap().0.mode,Parallel,"{}",s.message);
        assert!(!case.index_run.as_ref().unwrap().1 && !std::sync::Arc::ptr_eq(&original,&case.session));
        assert_eq!(case.info.total,393);
        assert!(case.view.report.is_some());
        save(app,w,cx,root,"index-fresh");
        println!("PASS index plan sequential retained session verified SHA-256 for both files, parallel cancel and fresh pair");
    }).unwrap();
    press(app, cx, "escape").await;
}

pub(super) async fn logs(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    use log_tool::Inspect::*;
    use view_logic::Analysis::*;
    let journal = PathBuf::from(std::env::var_os("FORENSIC_SNAPSHOT_FIXTURE").unwrap())
        .parent()
        .unwrap()
        .join("$J");
    let tx = journal.with_file_name("$LogFile");
    let set_path = |s: &mut Desktop, path: &Path, w: &mut Window, cx: &mut Context<Desktop>| {
        s.logs.as_ref().unwrap().path.update(cx, |f, cx| {
            f.set_value(path.to_string_lossy().into_owned(), w, cx)
        });
    };
    cx.update(|w, cx| {
        app.update(cx, |s, cx| {
            s.command(Cmd::Logs(Start), w, cx);
            set_path(s, &tx, w, cx);
        });
        save(app, w, cx, root, "tx-start");
        app.update(cx, |s, cx| s.command(Cmd::Logs(Run), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        let s = app.read(cx);
        let r = s
            .logs
            .as_ref()
            .unwrap()
            .current()
            .unwrap_or_else(|| panic!("{}", s.message));
        assert_eq!(r.page.total, 2);
        save(app, w, cx, root, "tx-record");
    })
    .unwrap();
    press(app, cx, "down").await;
    press(app, cx, "enter").await;
    cx.update(|w, cx| {
        let r = app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert!(r.hex && r.row == 1);
        assert_eq!(r.bytes.as_ref().unwrap().offset(), 35 * 4096 + 64);
        resize(w, cx, 820., 500.);
        save(app, w, cx, root, "tx-hex");
        app.update(cx, |s, cx| {
            set_path(s, &tx.with_file_name("missing.log"), w, cx);
            s.command(Cmd::Logs(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let t = app.read(cx).logs.as_ref().unwrap();
        assert!(t.error && t.current().unwrap().row == 1);
        save(app, w, cx, root, "tx-fail");
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| s.command(Cmd::Logs(Headers(true)), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let r = app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert_eq!(r.spans.len(), 2);
        assert_eq!(r.fields[2].1, "−3.0000000초");
        save(app, w, cx, root, "tx-times");
        for (i, (name, at, ticks)) in [
            ("tx-undo", 0x23098, 133537680030000000u64),
            ("tx-redo", 0x23090, 133537680000000000u64),
        ]
        .into_iter()
        .enumerate()
        {
            app.update(cx, |s, cx| s.command(Cmd::Logs(Time(i)), w, cx));
            let e = app
                .read(cx)
                .logs
                .as_ref()
                .unwrap()
                .current()
                .unwrap()
                .bytes
                .as_ref()
                .unwrap();
            assert_eq!(e.offset(), at);
            assert_eq!(e.selected(), ticks.to_le_bytes());
            if i == 1 {
                resize(w, cx, 820., 500.);
            }
            save(app, w, cx, root, name);
        }
        app.update(cx, |s, cx| s.command(Cmd::Logs(Time(usize::MAX)), w, cx));
        let e = app
            .read(cx)
            .logs
            .as_ref()
            .unwrap()
            .current()
            .unwrap()
            .bytes
            .as_ref()
            .unwrap();
        assert_eq!(e.offset(), 35 * 4096 + 64);
        println!("PASS timestamp lead Undo 0x23098 Redo 0x23090 delta -3s and matching LSN");
        app.update(cx, |s, cx| s.command(Cmd::Logs(Headers(false)), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| {
            s.command(Cmd::Logs(Select(1)), w, cx);
            s.command(Cmd::Logs(Hex(true)), w, cx);
        });
        app.update(cx, |s, cx| {
            if !s.dark {
                s.dark = true;
                design::apply(true, w, cx);
            }
            s.command(Cmd::Logs(Mode(JournalFragments)), w, cx);
            set_path(s, &journal, w, cx);
            s.command(Cmd::Logs(Run), w, cx);
            s.command(Cmd::Logs(Cancel), w, cx);
            assert!(s.busy.is_none() && s.logs.as_ref().unwrap().current().is_none());
            s.command(Cmd::Logs(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        let r = s
            .logs
            .as_ref()
            .unwrap()
            .current()
            .unwrap_or_else(|| panic!("{}", s.message));
        assert_eq!(r.page.total, 392);
        save(app, w, cx, root, "usn-carve");
        app.update(cx, |s, cx| s.command(Cmd::Logs(Page(100)), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert_eq!(
            app.read(cx)
                .logs
                .as_ref()
                .unwrap()
                .current()
                .unwrap()
                .query
                .start,
            100
        );
        resize(w, cx, 820., 500.);
        save(app, w, cx, root, "usn-page");
        app.update(cx, |s, cx| {
            s.command(Cmd::Logs(Mode(JournalTime)), w, cx);
            set_path(s, &tx.with_file_name("Clock.usn"), w, cx);
            s.command(Cmd::Logs(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        let s = app.read(cx);
        let r = s
            .logs
            .as_ref()
            .unwrap()
            .current()
            .unwrap_or_else(|| panic!("{}", s.message));
        assert_eq!(r.page.total, 1);
        assert_eq!(r.fields[2].1, "−60.0000000초");
        save(app, w, cx, root, "usn-times");
        for (i, (name, at, ticks)) in [
            ("usn-earlier", 32, 133537681200000000u64),
            ("usn-later", 112, 133537680600000000u64),
        ]
        .into_iter()
        .enumerate()
        {
            app.update(cx, |s, cx| s.command(Cmd::Logs(Time(i)), w, cx));
            let e = app
                .read(cx)
                .logs
                .as_ref()
                .unwrap()
                .current()
                .unwrap()
                .bytes
                .as_ref()
                .unwrap();
            assert_eq!(e.offset(), at);
            assert_eq!(e.selected(), ticks.to_le_bytes());
            if i == 1 {
                resize(w, cx, 820., 500.);
            }
            save(app, w, cx, root, name);
        }
        app.update(cx, |s, cx| {
            s.command(Cmd::Logs(Mode(JournalFragments)), w, cx)
        });
        assert_eq!(
            app.read(cx)
                .logs
                .as_ref()
                .unwrap()
                .current()
                .unwrap()
                .query
                .start,
            100
        );
        println!(
            "PASS journal lead 60s accepted 59s rejected FILETIME 0x20 0x70 and page restored"
        );
        app.update(cx, |s, cx| {
            s.command(Cmd::Logs(Mode(LogPages)), w, cx);
            set_path(s, &tx, w, cx);
            s.command(Cmd::Logs(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        let r = app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert_eq!((r.page.total, r.index.header_count), (2, 2));
        save(app, w, cx, root, "log-pages");
        app.update(cx, |s, cx| s.command(Cmd::Logs(Headers(true)), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let r = app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert_eq!(r.bytes.as_ref().unwrap().offset(), 34 * 4096 + 64);
        save(app, w, cx, root, "log-headers");
        resize(w, cx, 820., 500.);
        app.update(cx, |s, cx| s.command(Cmd::Logs(Info), w, cx));
        save(app, w, cx, root, "log-info");
        app.update(cx, |s, cx| {
            s.command(Cmd::Logs(Mode(Tracker)), w, cx);
            set_path(s, &tx.with_file_name("Tracker.db"), w, cx);
            s.command(Cmd::Logs(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        let r = s
            .logs
            .as_ref()
            .unwrap()
            .current()
            .unwrap_or_else(|| panic!("{}", s.message));
        assert_eq!(r.page.total, 203);
        assert!(r.bytes.is_none());
        save(app, w, cx, root, "tracker-narrow");
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| s.command(Cmd::Logs(Picker(2)), w, cx));
        save(app, w, cx, root, "tracker-columns");
        app.update(cx, |s, cx| s.command(Cmd::Logs(Column(1)), w, cx));
    })
    .unwrap();
    for action in [Page(100), Select(2), SortValue, SortValue] {
        settle(app, cx).await;
        cx.update(|w, cx| app.update(cx, |s, cx| s.command(Cmd::Logs(action), w, cx)))
            .unwrap();
    }
    settle(app, cx).await;
    cx.update(|w, cx| {
        let r = app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert_eq!((r.query.start, r.row, r.query.order), (100, 0, -1));
        assert_eq!(r.page.rows[0].title, "103");
        save(app, w, cx, root, "tracker-order");
        app.update(cx, |s, cx| s.command(Cmd::Logs(Table(1)), w, cx));
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let r = app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert!(r.fields[1].1.is_empty());
        assert_eq!(r.page.rows[0].types[1], "BLOB");
        save(app, w, cx, root, "tracker-table");
        app.update(cx, |s, cx| {
            set_path(s, &tx.with_file_name("Tracker.csv"), w, cx);
            s.command(Cmd::Logs(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w,cx|{
        let r=app.read(cx).logs.as_ref().unwrap().current().unwrap();
        assert_eq!(r.page.total,2);
        assert_eq!(r.fields[2].0,"Path (열 3)");
        let raw = r.fields[3].1.clone();
        assert_eq!(view_logic::tracker_display("TEXT", &raw), "notes ↵ archive");
        save(app,w,cx,root,"tracker-csv");
        app.update(cx, |s,cx|s.command(Cmd::Copy(raw),w,cx));
        assert_eq!(cx.global::<crate::readout::SelectionProbe>().0,"notes\narchive");
        println!("PASS Tracker DB, CSV, typed values, retained sort on page 2, table and column selection");
        resize(w,cx,820.,500.);
        app.update(cx, |s, cx| s.command(Cmd::Logs(Mode(Transactions)), w, cx));
        assert_eq!(
            app.read(cx).logs.as_ref().unwrap().current().unwrap().row,
            1
        );
    })
    .unwrap();
    press(app, cx, "escape").await;
    press(app, cx, "escape").await;
    cx.update(|_, cx| {
        assert!(app.read(cx).logs.is_none());
        assert_eq!(app.read(cx).view().mft_row().unwrap().name(), "검토 자료");
    })
    .unwrap();
    println!(
        "PASS physical log transaction headers, error recovery, carving cancellation, second page, RCRD and return"
    );
}

pub(super) async fn html_preview(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    let sample = PathBuf::from(std::env::var_os("FORENSIC_PARTIAL").unwrap())
        .with_file_name("Link-check.eml");
    let second =
        PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join("Copy.eml");
    std::fs::copy(&sample, &second).unwrap();
    let id = cx
        .update(|w, cx| {
            let case = Case::open(
                Product::Mail,
                std::slice::from_ref(&sample),
                &Cancel::default(),
            )
            .unwrap();
            app.update(cx, |s, cx| {
                s.activate(case, w, cx);
            });
            assert_eq!(app.read(cx).view().detail.as_ref().unwrap().html_parts, 1);
            perform(app, w, cx, Op::Html(Some(0)));
            let v = app.read(cx).view();
            let html = v.html.as_ref().unwrap();
            assert!(html.active && !html.limited && html.images == 1);
            assert_eq!(html.blocks.len(), 3);
            assert!(
                html.blocks
                    .iter()
                    .all(|b| !b.text.contains("hidden marker") && !b.text.contains("color:"))
            );
            assert_eq!(html.links.len(), 1);
            let link = &html.links[0];
            assert!(link.domain_mismatch);
            assert_eq!(
                &link.target,
                "https://files.example.org/booth/map?day=14&lang=en"
            );
            let id = v.message().unwrap().id.clone();
            let key = view_logic::InvestigationKey {
                kind: "Url".into(),
                value: link.key.clone(),
            };
            save(app, w, cx, root, "mail-html");
            resize(w, cx, 820., 500.);
            let _ = w.draw(cx);
            app.read(cx).details.set_offset(point(px(0.), px(-800.)));
            save(app, w, cx, root, "mail-link-warning");
            perform(app, w, cx, Op::Trace(key));
            assert_eq!(app.read(cx).view().count(), 1);
            resize(w, cx, 1280., WINDOW_HEIGHT);
            save(app, w, cx, root, "mail-exact-url");
            id
        })
        .unwrap();
    press(app, cx, "escape").await;
    cx.update(|_, cx| assert!(app.read(cx).view().html.is_some()))
        .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        assert!(app.read(cx).view().html.is_none());
        perform(
            app,
            w,
            cx,
            Op::Trace(view_logic::InvestigationKey {
                kind: "RecordId".into(),
                value: id.clone(),
            }),
        );
        assert_eq!(app.read(cx).view().message().unwrap().id, id);
        let paths = [sample, second];
        let mut pair = Case::open(Product::Mail, &paths, &Cancel::default()).unwrap();
        assert_eq!(pair.view.count(), 2);
        let first = pair.view.message().unwrap().id.clone();
        pair.update(Op::Bookmark).unwrap();
        let mut reload = Case::open(Product::Mail, &paths, &Cancel::default()).unwrap();
        reload
            .update(Op::Query(Query {
                bookmarks: true,
                ..Default::default()
            }))
            .unwrap();
        assert_eq!(reload.view.count(), 1);
        assert_eq!(reload.view.message().unwrap().id, first);
        reload.update(Op::Bookmark).unwrap();
    })
    .unwrap();
    println!(
        "PASS HTML blocks, no active content, address mismatch, URL and record ID, duplicate Message-ID bookmarks"
    );
}

pub(super) async fn investigate(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    let fixtures =
        PathBuf::from(std::env::var_os("FORENSIC_MAIL_FIXTURES").unwrap()).join("readme-demo");
    let paths = ["Inbox.mbox", "Sent.mbox"].map(|f| fixtures.join(f));
    let marks = PathBuf::from(std::env::var_os("FORENSIC_TEST_MARKS").unwrap());
    assert!(marks.starts_with(PathBuf::from(
        std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()
    )));
    let id = cx
        .update(|w, cx| {
            resize(w, cx, 1280., WINDOW_HEIGHT);
            let case = Case::open(Product::Mail, &paths, &Cancel::default()).unwrap();
            app.update(cx, |s, cx| {
                if !s.dark {
                    s.command(Cmd::Theme(!s.dark), w, cx);
                }
                s.activate(case, w, cx);
            });
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    text: "poster".into(),
                    ..Default::default()
                }),
            );
            let index = app
                .read(cx)
                .view()
                .messages
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .position(|m| m.name.contains("poster and booth"))
                .unwrap();
            perform(app, w, cx, Op::Select(index));
            perform(app, w, cx, Op::Tab(Tab::Clues));
            let view = app.read(cx).view();
            let from = &view.observations.as_ref().unwrap()[0];
            let id = view.message().unwrap().id.clone();
            let range = from.range.clone().unwrap();
            assert_eq!(range.offset, 65);
            save(app, w, cx, root, "mail-observations");
            perform(
                app,
                w,
                cx,
                Op::Original(range.offset, range.length as usize),
            );
            assert_eq!(app.read(cx).view().evidence.as_ref().unwrap().offset(), 65);
            save(app, w, cx, root, "mail-observed-raw");
            id
        })
        .unwrap();
    press(app, cx, "escape").await;
    for kind in ["Address", "Host", "MessageId", "AttachmentSha256"] {
        cx.update(|w, cx| {
            let v = app.read(cx).view();
            assert_eq!(v.tab, Tab::Clues);
            let key = v
                .observations
                .as_ref()
                .unwrap()
                .iter()
                .filter_map(|o| o.key.as_ref())
                .find(|k| k.kind == kind)
                .unwrap()
                .clone();
            perform(app, w, cx, Op::Trace(key));
            let v = app.read(cx).view();
            assert!(v.messages.as_ref().unwrap().rows.iter().any(|m| m.id == id));
            if kind == "Address" {
                save(app, w, cx, root, "mail-exact-address");
            }
            if kind == "AttachmentSha256" {
                resize(w, cx, 820., 500.);
                app.update(cx, |s, cx| s.command(Cmd::Theme(!s.dark), w, cx));
                save(app, w, cx, root, "mail-exact-hash");
            }
        })
        .unwrap();
        press(app, cx, "escape").await;
    }
    cx.update(|w, cx| {
        let v = app.read(cx).view();
        assert_eq!(v.message().unwrap().id, id);
        assert_eq!(v.query.text, "poster");
        assert!(app.read(cx).positions.is_empty());
        save(app, w, cx, root, "mail-observations-narrow");
    })
    .unwrap();
    press(app, cx, "ctrl-b").await;
    cx.update(|w, cx| {
        assert!(app.read(cx).view().message().unwrap().bookmarked);
        let case = Case::open(Product::Mail, &paths, &Cancel::default()).unwrap();
        app.update(cx, |s, cx| s.activate(case, w, cx));
        perform(
            app,
            w,
            cx,
            Op::Query(Query {
                bookmarks: true,
                ..Default::default()
            }),
        );
        assert_eq!(app.read(cx).view().count(), 1);
        assert_eq!(app.read(cx).view().message().unwrap().id, id);
        resize(w, cx, 1280., WINDOW_HEIGHT);
        save(app, w, cx, root, "mail-bookmarked");
    })
    .unwrap();
    press(app, cx, "ctrl-b").await;
    cx.update(|w, cx| {
        assert_eq!(app.read(cx).view().count(), 0);
        save(app, w, cx, root, "mail-marks-empty");
        assert_eq!(
            std::fs::read_dir(marks.join("Bookmarks")).unwrap().count(),
            0
        );
        if app.read(cx).dark {
            app.update(cx, |s, cx| s.command(Cmd::Theme(!s.dark), w, cx));
        }
    })
    .unwrap();
    use surface::BatchAction::*;
    let destination = marks.parent().unwrap().join("검수 결과");
    std::fs::create_dir(&destination).unwrap();
    let before = cx
        .update(|w, cx| {
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    text: "poster".into(),
                    limit: 1,
                    sort: "date-".into(),
                    ..Default::default()
                }),
            );
            let v = app.read(cx).view();
            assert_eq!((v.count(), v.len()), (3, 1));
            let before = v.message().unwrap().id.clone();
            app.update(cx, |s, cx| {
                s.command(Cmd::Batch(Show), w, cx);
                s.batch
                    .as_ref()
                    .unwrap()
                    .input
                    .update(cx, |i, cx| i.set_value("relative", w, cx));
                s.command(Cmd::Batch(Run), w, cx);
            });
            before
        })
        .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert!(
            app.read(cx).message.contains("전체 경로"),
            "{}",
            app.read(cx).message
        );
        resize(w, cx, 820., 500.);
        save(app, w, cx, root, "mail-batch-error");
        app.update(cx, |s, cx| {
            s.batch.as_ref().unwrap().input.update(cx, |i, cx| {
                i.set_value(destination.to_string_lossy().into_owned(), w, cx)
            });
            s.command(Cmd::Batch(Kind("pst")), w, cx);
            s.command(Cmd::Batch(Run), w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        assert!(
            app.read(cx).message.contains("PST"),
            "{}",
            app.read(cx).message
        );
        assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 0);
        app.update(cx, |s, cx| s.command(Cmd::Batch(Kind("csv")), w, cx));
        save(app, w, cx, root, "mail-batch");
    })
    .unwrap();
    press(app, cx, "ctrl-enter").await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        let r = s
            .view()
            .exported
            .as_ref()
            .unwrap_or_else(|| panic!("{}", s.message));
        println!("PASS batch receipt {}", r.job_id);
        assert_eq!((r.messages, r.files), (3, 1));
        let csv = std::fs::read_to_string(r.package_directory.join("messages.csv")).unwrap();
        assert_eq!(csv.lines().count(), 4);
        assert!(csv.lines().nth(1).unwrap().contains(&before));
        save(app, w, cx, root, "mail-batch-done");
    })
    .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(s.batch.is_none() && s.view().exported.is_none());
        assert_eq!(s.view().message().unwrap().id, before);
        assert_eq!(s.view().query.limit, 1);
        let mut case = s.case.clone().unwrap();
        case.update(Op::ExportResults(destination, "messages"))
            .unwrap();
        let r = case.view.exported.as_ref().unwrap();
        println!("PASS batch receipt {}", r.job_id);
        assert_eq!((r.messages, r.files), (3, 3));
        resize(w, cx, 1280., WINDOW_HEIGHT);
    })
    .unwrap();
    println!(
        "PASS mail batch 3 hits, 1 visible, CSV and message bytes, invalid path and type, return"
    );
    println!(
        "PASS mail observations, exact search, raw, return, isolated bookmark persistence and removal"
    );
}

pub(super) async fn reports(
    app: &Entity<Desktop>,
    nt: bool,
    cx: &mut AsyncWindowContext,
    root: &Path,
) {
    let prefix = if nt { "ntfs" } else { "mail" };
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        if !nt {
            let paths = vec![
                PathBuf::from(std::env::var_os("FORENSIC_PARTIAL").unwrap()),
                PathBuf::from(std::env::var_os("FORENSIC_DUPLICATE_DATE").unwrap()),
            ];
            let case = Case::open(Product::Mail, &paths, &Cancel::default()).unwrap();
            app.update(cx, |s, cx| {
                s.paths = paths;
                s.accept(case, None, w, cx);
                s.input.update(cx, |i, cx| i.set_value("", w, cx));
            });
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    source: Some(
                        app.read(cx).case.as_ref().unwrap().info.sources[0]
                            .id
                            .clone(),
                    ),
                    ..Default::default()
                }),
            );
        }
        w.focus(&app.read(cx).focus.clone(), cx);
    })
    .unwrap();
    press(app, cx, "ctrl-i").await;
    cx.update(|w, cx| {
        let r = app
            .read(cx)
            .view()
            .report
            .as_ref()
            .expect("Ctrl+I opens sources");
        assert_eq!(r.source, 0);
        save(app, w, cx, root, &format!("{prefix}-sources"));
    })
    .unwrap();
    if nt {
        press(app, cx, "down").await;
        cx.update(|w, cx| {
            assert_eq!(app.read(cx).view().report.as_ref().unwrap().source, 1);
            resize(w, cx, 820., 500.);
            save(app, w, cx, root, "ntfs-source-mft");
        })
        .unwrap();
    } else {
        cx.update(|w, cx| {
            let report = app.read(cx).view().report.clone().unwrap();
            assert!(report.problems.iter().any(|i| i.record_id.is_none()));
            let i = report
                .problems
                .iter()
                .position(|i| i.can_open)
                .expect("partial MIME message");
            app.read(cx).details.set_offset(point(px(0.), px(-1300.)));
            save(app, w, cx, root, "mail-problems");
            perform(app, w, cx, Op::IssueMail(i));
            let v = app.read(cx).view();
            assert_eq!(v.tab, Tab::Headers);
            assert_eq!(
                &v.message().unwrap().id,
                report.problems[i].record_id.as_ref().unwrap()
            );
            save(app, w, cx, root, "mail-issue-message");
        })
        .unwrap();
        press(app, cx, "escape").await;
    }
    press(app, cx, "f1").await;
    press(app, cx, "down").await;
    cx.update(|w, cx| {
        assert_eq!(app.read(cx).guide.as_ref().unwrap().topic, 1);
        save(
            app,
            w,
            cx,
            root,
            if nt {
                "ntfs-source-guide"
            } else {
                "mail-guide"
            },
        );
    })
    .unwrap();
    if nt {
        press(app, cx, "down").await;
        press(app, cx, "down").await;
        cx.update(|w, cx| save(app, w, cx, root, "ntfs-guide"))
            .unwrap();
    }
    press(app, cx, "escape").await;
    cx.update(|_, cx| assert!(app.read(cx).view().report.is_some()))
        .unwrap();
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        let v = app.read(cx).view();
        assert!(v.report.is_none() && v.parent.is_none());
        if nt {
            assert_eq!(v.evidence.as_ref().unwrap().offset(), 0x985c);
        } else {
            assert_eq!(v.message().unwrap().name, "Partial message example");
        }
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| s.command(Cmd::Settings, w, cx));
    })
    .unwrap();
    press(app, cx, "ctrl-i").await;
    press(app, cx, "escape").await;
    cx.update(|w, cx| {
        assert!(app.read(cx).settings);
        app.update(cx, |s, cx| s.command(Cmd::Resume, w, cx));
    })
    .unwrap();
    println!("PASS {prefix} source report, guide navigation, return to investigation and settings");
}

fn motion_probe(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, dir: &Path, prefix: &str) {
    use std::time::{Duration, Instant};
    let allowed = app.read(cx).allowed;
    app.update(cx, |s, cx| s.command(Cmd::Menu(2), w, cx));
    // Only this hidden rendering probe samples the enabled policy independently of the host.
    cx.set_reduce_motion(false);
    let start = Instant::now();
    app.update(cx, |s, cx| {
        s.motion.start(Cue::Menu, false);
        cx.notify()
    });
    let _ = w.draw(cx);
    let first = start.elapsed();
    let moving = w.render_to_image().unwrap();
    moving
        .save(dir.join(format!("{prefix}-motion.png")))
        .unwrap();
    println!(
        "{prefix}-motion {:?} scale {}",
        moving.dimensions(),
        w.scale_factor()
    );
    app.update(cx, |s, cx| {
        assert!(
            !s.motion
                .sample(start + Duration::from_secs(1), false)
                .active()
        );
        cx.notify();
    });
    let _ = w.draw(cx);
    let still = w.render_to_image().unwrap();
    cx.set_reduce_motion(true);
    app.update(cx, |s, cx| {
        s.motion.start(Cue::Menu, cx.reduce_motion());
        cx.notify()
    });
    let _ = w.draw(cx);
    let reduced = w.render_to_image().unwrap();
    let changes = |a: &image::RgbaImage, b: &image::RgbaImage| {
        a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count()
    };
    let changed = changes(&moving, &still);
    assert!(changed > 0);
    let delta = changes(&still, &reduced);
    if delta > 0 {
        let bounds = still
            .enumerate_pixels()
            .filter(|(x, y, p)| reduced.get_pixel(*x, *y) != *p)
            .fold((u32::MAX, u32::MAX, 0, 0), |(l, t, r, b), (x, y, _)| {
                (l.min(x), t.min(y), r.max(x), b.max(y))
            });
        println!("Motion difference bbox={bounds:?}");
    }
    assert_eq!(delta, 0);
    save(app, w, cx, dir, &format!("{prefix}-reduced"));
    app.update(cx, |s, cx| s.command(Cmd::Dismiss, w, cx));
    assert!(app.read(cx).menu.is_none());
    println!(
        "PASS {prefix} motion system_allowed={allowed} first_draw_us={} changed_pixels={changed} reduced_delta={delta} close=immediate",
        first.as_micros()
    );
}
