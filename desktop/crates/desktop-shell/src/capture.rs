use super::*;
mod caption;
pub(crate) mod demo;
mod recovery;
mod screens;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::Path;
use view_logic::Query;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut i32) -> i32;
}
fn resize(w: &mut Window, cx: &mut App, width: f32, height: f32) {
    let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(&*w).unwrap().as_raw() else {
        unreachable!()
    };
    let scale = w.scale_factor();
    let goal = (
        (width * scale).round() as i32,
        (height * scale).round() as i32,
    );
    let (mut x, mut y) = goal;
    let mut rect = [0; 4];
    // Hidden windows do not receive a normal first resize on Windows.
    unsafe {
        for _ in 0..2 {
            assert_ne!(SetWindowPos(h.hwnd.get(), 0, 0, 0, x, y, 22), 0);
            assert_ne!(GetClientRect(h.hwnd.get(), rect.as_mut_ptr()), 0);
            x += goal.0 - rect[2];
            y += goal.1 - rect[3];
        }
    }
    w.bounds_changed(cx);
}
fn save(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, root: &Path, name: &str) {
    app.update(cx, |s, cx| {
        s.motion.finish();
        cx.notify()
    });
    let _ = w.draw(cx);
    let _ = w.draw(cx);
    let im = w.render_to_image().unwrap();
    im.save(root.join(format!("{name}.png"))).unwrap();
    println!("{name} {:?} scale {}", im.dimensions(), w.scale_factor());
}
fn perform(app: &Entity<Desktop>, window: &mut Window, cx: &mut App, action: Op) {
    app.update(cx, |s, cx| {
        let mut case = s.case.clone().unwrap();
        case.update(action.clone()).unwrap();
        if let Op::Query(q) = &action {
            s.input
                .update(cx, |i, cx| i.set_value(q.text.clone(), window, cx));
        }
        s.accept(case, Some(&action), window, cx);
        cx.notify();
    });
}
pub fn run(product: Product, paths: Vec<PathBuf>, dst: String) {
    let root = PathBuf::from(dst);
    std::fs::create_dir_all(&root).unwrap();
    let readme = std::env::var("FORENSIC_README").as_deref() == Ok("1");
    if readme {
        forensic_locale::set_english(true);
    }
    let case = Case::open(product, &paths, &Cancel::default()).unwrap();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_global(readout::SelectionProbe(String::new()));
            let options = WindowOptions {
                show: false,
                focus: false,
                ..forensic_ui::caption::options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                let app = cx.new(|cx| Desktop::new(product, paths, window, cx));
                cx.set_reduce_motion(true);
                let handle = app.clone();
                window.defer(cx, move |w, cx| {
                    let app = handle;
                    let nt = product == Product::Ntfs;
                    let prefix = if nt { "ntfs" } else { "mail" };
                    if readme {
                        resize(w,cx,1280.,784.);
                        app.update(cx, |s,cx|s.accept(case,None,w,cx));
                        w.spawn(cx, async move |cx| demo::record(&app,nt,cx,&root).await).detach();
                        return;
                    }
                    if nt && let Some(temp) = std::env::var_os("FORENSIC_ICON_FIXTURES") {
                        shell_icons::verify_icons(Path::new(&temp));
                    }
                    resize(w, cx, 1280., WINDOW_HEIGHT);
                    app.update(cx, |s, _| s.paths.clear());
                    assert!(app.read(cx).dark && forensic_ui::Palette::current(cx).bg < 0x404040);
                    save(&app, w, cx, &root, &format!("{prefix}-empty"));
                    app.update(cx, |s, _| {
                        s.paths = case.info.sources.iter().map(|f| f.path.clone()).collect()
                    });
                    save(&app, w, cx, &root, &format!("{prefix}-intake"));
                    app.update(cx, |s, cx| s.accept(case, None, w, cx));
                    screens::audit(&app, w, cx, &root);
                    for mode in ["dark", "light"] {
                        if mode == "light" {
                            app.update(cx, |s, cx| s.command(Cmd::Theme(!s.dark), w, cx));
                        }
                        if nt {
                            perform(
                                &app,
                                w,
                                cx,
                                Op::Query(Query {
                                    text: "report".into(),
                                    ..Query::default()
                                }),
                            );
                            let index = app
                                .read(cx)
                                .view()
                                .nt
                                .as_ref()
                                .unwrap()
                                .rows
                                .iter()
                                .position(|r| r.usn == 38944)
                                .unwrap();
                            perform(&app, w, cx, Op::Select(index));
                            assert_eq!(app.read(cx).view().count(), 29);
                            save(&app, w, cx, &root, &format!("ntfs-{mode}"));
                            app.update(cx, |s, _| s.compact = true);
                            save(&app, w, cx, &root, &format!("compact-{mode}"));
                            app.update(cx, |s, _| {
                                s.compact = false;
                                s.filters = true;
                            });
                            let mut filter = app.read(cx).view().query.clone();
                            filter.usn = Some(38944);
                            filter.reasons = 0x3000;
                            app.update(cx, |s, cx| {
                                s.usn
                                    .update(cx, |input, cx| input.set_value("38944", w, cx))
                            });
                            perform(&app, w, cx, Op::Query(filter));
                            assert_eq!(app.read(cx).view().count(), 1);
                            save(&app, w, cx, &root, &format!("filter-{mode}"));
                            app.update(cx, |s, cx| {
                                s.filters = false;
                                s.usn.update(cx, |input, cx| input.set_value("", w, cx));
                            });
                            perform(
                                &app,
                                w,
                                cx,
                                Op::Query(Query {
                                    text: "report".into(),
                                    ..Query::default()
                                }),
                            );
                            perform(&app, w, cx, Op::Select(index));
                            let mut sorted = app.read(cx).view().query.clone();
                            sorted.limit = 5;
                            sorted.order("usn");
                            perform(&app, w, cx, Op::Query(sorted));
                            assert_eq!(app.read(cx).view().query.start, 25);
                            assert_eq!(app.read(cx).view().record().unwrap().pos, 0x9820);
                            perform(
                                &app,
                                w,
                                cx,
                                Op::Query(Query {
                                    text: "report".into(),
                                    ..Query::default()
                                }),
                            );
                            perform(&app, w, cx, Op::History);
                            perform(&app, w, cx, Op::Activity(2, 0));
                            assert_eq!(app.read(cx).view().evidence.as_ref().unwrap().base, 0x97c0);
                            perform(&app, w, cx, Op::Activity(2, 1));
                            assert_eq!(
                                app.read(cx).view().evidence.as_ref().unwrap().offset(),
                                0x985c
                            );
                            if mode == "dark" {
                                perform(&app, w, cx, Op::Activity(0, 0));
                                save(&app, w, cx, &root, "ntfs-single");
                                perform(&app, w, cx, Op::Activity(2, 1));
                            }
                            save(&app, w, cx, &root, &format!("history-{mode}"));
                            theme_samples(&app, w, cx, &root, mode);
                            menu_test(&app, w, cx, &root, prefix, mode);
                            if mode == "light" {
                                resize(w, cx, 900., 570.);
                                save(&app, w, cx, &root, "history-narrow");
                                check_bottom(&app, w, cx, &root, "history-bottom");
                                resize(w, cx, 1280., WINDOW_HEIGHT);
                            }
                            perform(&app, w, cx, Op::Back);
                            assert_eq!(app.read(cx).view().record().unwrap().pos, 0x9820);
                            assert_eq!(app.read(cx).view().tab, Tab::Overview);
                            assert_eq!(app.read(cx).view().query.text, "report");
                        } else {
                            perform(
                                &app,
                                w,
                                cx,
                                Op::Query(Query {
                                    text: "poster".into(),
                                    ..Query::default()
                                }),
                            );
                            assert_eq!(app.read(cx).view().count(), 3);
                            let index = app
                                .read(cx)
                                .view()
                                .messages
                                .as_ref()
                                .unwrap()
                                .rows
                                .iter()
                                .position(|m| m.name.contains("poster and booth map"))
                                .unwrap();
                            perform(&app, w, cx, Op::Select(index));
                            perform(&app, w, cx, Op::Tab(Tab::Attachments));
                            let n = app
                                .read(cx)
                                .view()
                                .detail
                                .as_ref()
                                .unwrap()
                                .attachments
                                .iter()
                                .position(|a| a.name == "market-stall-map.png")
                                .unwrap();
                            perform(&app, w, cx, Op::Attachment(n));
                            assert!(app.read(cx).image.is_some());
                            save(&app, w, cx, &root, &format!("preview-{mode}"));
                            perform(&app, w, cx, Op::Inspect);
                            perform(&app, w, cx, Op::Jump(33490, 9));
                            assert_eq!(
                                app.read(cx).view().evidence.as_ref().unwrap().offset(),
                                33490
                            );
                            perform(&app, w, cx, Op::Back);
                            assert_eq!(
                                app.read(cx).view().file().unwrap().name,
                                "market-stall-map.png"
                            );
                            perform(&app, w, cx, Op::Tab(Tab::Headers));
                            let range = app
                                .read(cx)
                                .view()
                                .detail
                                .as_ref()
                                .unwrap()
                                .headers
                                .iter()
                                .find(|h| h.name.eq_ignore_ascii_case("subject"))
                                .unwrap()
                                .range
                                .clone()
                                .unwrap();
                            perform(
                                &app,
                                w,
                                cx,
                                Op::Original(range.offset, range.length as usize),
                            );
                            assert!(
                                app.read(cx)
                                    .view()
                                    .evidence
                                    .as_ref()
                                    .unwrap()
                                    .selected()
                                    .starts_with(b"Subject:")
                            );
                            save(&app, w, cx, &root, &format!("mail-header-{mode}"));
                            perform(&app, w, cx, Op::Back);
                            assert_eq!(app.read(cx).view().tab, Tab::Headers);
                            perform(
                                &app,
                                w,
                                cx,
                                Op::Query(Query {
                                    anomalies: true,
                                    ..Query::default()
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
                                .position(|m| m.name.contains("Updated Harbor"))
                                .unwrap();
                            perform(&app, w, cx, Op::Select(index));
                            let i = app
                                .read(cx)
                                .view()
                                .detail
                                .as_ref()
                                .unwrap()
                                .findings
                                .iter()
                                .position(|f| f.value == "invalid-idat.png")
                                .unwrap();
                            if mode == "dark" {
                                perform(&app, w, cx, Op::Tab(Tab::Attachments));
                                let bad = app
                                    .read(cx)
                                    .view()
                                    .detail
                                    .as_ref()
                                    .unwrap()
                                    .attachments
                                    .iter()
                                    .position(|a| a.name == "invalid-idat.png")
                                    .unwrap();
                                perform(&app, w, cx, Op::Attachment(bad));
                                let issue=app.read(cx).view().preview_issue.clone();
                                assert!(!issue.is_empty());
                                perform(&app,w,cx,Op::Inspect);
                                let expected=app.read(cx).view().evidence.as_ref().unwrap().bytes.clone();
                                perform(&app,w,cx,Op::Back);
                                assert_eq!(issue,app.read(cx).view().preview_issue);
                                save(&app,w,cx,&root,"mail-bad-preview");
                                let out=PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join("sample-attachment.bin");
                                perform(&app,w,cx,Op::Save(out.clone(),true));
                                assert_eq!(std::fs::read(out).unwrap(),expected);
                                println!("PASS failed preview, hex, return and saved attachment bytes={}",expected.len());
                                perform(&app, w, cx, Op::Tab(Tab::Findings));
                            }
                            perform(&app, w, cx, Op::Finding(i));
                            save(&app, w, cx, &root, &format!("mail-{mode}"));
                            perform(&app, w, cx, Op::Inspect);
                            assert_eq!(
                                app.read(cx).view().evidence.as_ref().unwrap().hex(),
                                "00 00 20 08"
                            );
                            save(&app, w, cx, &root, &format!("attachment-hex-{mode}"));
                            menu_test(&app, w, cx, &root, prefix, mode);
                            if mode == "light" {
                                resize(w, cx, 900., 570.);
                                save(&app, w, cx, &root, "attachment-hex-narrow");
                                check_bottom(&app, w, cx, &root, "attachment-hex-bottom");
                                resize(w, cx, 1280., WINDOW_HEIGHT);
                            }
                            perform(&app, w, cx, Op::Back);
                            let v = app.read(cx).view();
                            assert_eq!(v.finding, i);
                            assert_eq!(v.tab, Tab::Findings);
                            assert_eq!(v.evidence.as_ref().unwrap().offset(), 0x21);
                        }
                    }
                    resize(w, cx, 900., 570.);
                    save(&app, w, cx, &root, &format!("{prefix}-narrow"));
                    w.spawn(cx, async move |cx| {
                        keyboard(app.clone(), nt, cx).await;
                        pointer(app.clone(), nt, cx).await;
                        screens::recover(&app, nt, cx).await;
                        screens::locations(&app,nt,cx,&root).await;
                        screens::advanced(&app,nt,cx,&root).await;
                        if !nt {screens::intake_mail(&app,cx,&root).await;}
                        screens::related(&app,nt,cx,&root).await;
                        if nt {
                            cx.update(|w, cx| linked(&app, w, cx, &root)).unwrap();
                        }
                        screens::reports(&app,nt,cx,&root).await;
                        if !nt {
                            screens::investigate(&app,cx,&root).await;
                            screens::html_preview(&app,cx,&root).await;
                            cx.update(|w, cx| additional_mail(&app, w, cx, &root))
                                .unwrap();
                        }
                        if !nt { screens::disk_mail(&app,cx,&root).await; }
                        if nt { standalone_mft(&app,cx,&root).await; screens::logs(&app,cx,&root).await; screens::indices(&app,cx,&root).await; }
                        screens::language(&app,nt,cx,&root).await;
                        recovery::verify(&app,cx,&root,prefix).await;
                        caption::verify(&app,cx,&root,prefix).await;
                    })
                    .detach();
                });
                app
            })
            .unwrap();
        });
}

async fn press(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, key: &'static str) {
    cx.update(|w, cx| {
        let _ = w.draw(cx);
        w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
    })
    .unwrap();
    settle(app, cx).await;
}
async fn settle(app: &Entity<Desktop>, cx: &mut AsyncWindowContext) {
    for _ in 0..300 {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(10))
            .await;
        if !cx.update(|_, cx| app.read(cx).busy.is_some()).unwrap() {
            return;
        }
    }
    panic!("key processing timeout");
}

async fn keyboard(app: Entity<Desktop>, nt: bool, cx: &mut AsyncWindowContext) {
    cx.update(|w, cx| {
        let focus = app.read(cx).focus.clone();
        w.focus(&focus, cx);
    })
    .unwrap();
    if nt {
        press(&app, cx, "ctrl-f").await;
        press(&app, cx, "ctrl-a").await;
        for key in ["q", "q", "q", "z", "z", "z"] {
            press(&app, cx, key).await;
        }
        press(&app, cx, "enter").await;
        cx.update(|_, cx| {
            assert_eq!(app.read(cx).view().count(), 0);
            assert!(app.read(cx).view().evidence.is_none());
        })
        .unwrap();
        press(&app, cx, "ctrl-f").await;
        press(&app, cx, "ctrl-a").await;
        for key in ["r", "e", "p", "o", "r", "t"] {
            press(&app, cx, key).await;
        }
        cx.update(|_, cx| assert_eq!(app.read(cx).input.read(cx).value().as_str(), "report"))
            .unwrap();
        press(&app, cx, "enter").await;
        cx.update(|w, cx| {
            let s = app.read(cx);
            assert_eq!(s.view().count(), 29);
            assert!(s.focus.is_focused(w));
        })
        .unwrap();
        press(&app, cx, "up").await;
        press(&app, cx, "down").await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().record().unwrap().usn, 38944))
            .unwrap();
        press(&app, cx, "enter").await;
        press(&app, cx, "ctrl-g").await;
        for key in ["3", "8", "9", "4", "4"] {
            press(&app, cx, key).await;
        }
        press(&app, cx, "enter").await;
        cx.update(|_, cx| {
            let e = app.read(cx).view().evidence.as_ref().unwrap();
            assert_eq!((e.offset(), e.length), (38944, 1));
        })
        .unwrap();
        press(&app, cx, "left").await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().evidence.as_ref().unwrap().base, 0x97c0))
            .unwrap();
        press(&app, cx, "right").await;
        cx.update(|_, cx| {
            assert_eq!(
                app.read(cx).view().evidence.as_ref().unwrap().offset(),
                0x985c
            )
        })
        .unwrap();
        press(&app, cx, "escape").await;
        cx.update(|_, cx| {
            let v = app.read(cx).view();
            assert_eq!(v.record().unwrap().usn, 38944);
            assert_eq!(v.tab, Tab::Overview);
            assert!(v.history.is_none());
        })
        .unwrap();
    } else {
        press(&app, cx, "enter").await;
        cx.update(|_, cx| {
            let v = app.read(cx).view();
            assert_eq!(v.tab, Tab::Hex);
            assert_eq!(v.evidence.as_ref().unwrap().hex(), "00 00 20 08");
        })
        .unwrap();
        press(&app, cx, "escape").await;
        cx.update(|_, cx| {
            let v = app.read(cx).view();
            assert_eq!(v.tab, Tab::Findings);
            assert_eq!(v.finding().unwrap().value, "invalid-idat.png");
        })
        .unwrap();
    }
    println!("PASS keyboard round trip");
}

// Pointer landmarks are relative to the workspace directly below the caption.
async fn pointer_click(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, x: f32, y: f32) {
    cx.update(|w, cx| {
        let _ = w.draw(cx);
        let position = point(px(x), px(y + forensic_ui::caption::height(w)));
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    settle(app, cx).await;
}
async fn pointer(app: Entity<Desktop>, nt: bool, cx: &mut AsyncWindowContext) {
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        let _ = w.draw(cx);
    })
    .unwrap();
    pointer_click(&app, cx, 1253., 23.).await;
    cx.update(|_, cx| assert_eq!(app.read(cx).menu.as_ref().unwrap().which, 0))
        .unwrap();
    pointer_click(&app, cx, 441., 90.).await;
    cx.update(|_, cx| assert!(app.read(cx).menu.is_none()))
        .unwrap();
    for flip in [true, false] {
        pointer_click(&app, cx, 1253., 23.).await;
        pointer_click(&app, cx, 1210., 66.).await;
        pointer_click(&app, cx, 1120., if nt { 169. } else { 109. }).await;
        cx.update(|_, cx| {
            let d = app.read(cx);
            assert_eq!(d.compact, flip);
            assert!(d.menu.is_none());
        })
        .unwrap();
    }
    if nt {
        for full in [false, true] {
            pointer_click(&app, cx, 1100., 23.).await;
            cx.update(|_, cx| assert_eq!(app.read(cx).full_paths, full))
                .unwrap();
            pointer_click(&app, cx, 1253., 23.).await;
            pointer_click(&app, cx, 1210., 66.).await;
            pointer_click(&app, cx, 1100., 109.).await;
            cx.update(|_, cx| assert_eq!(app.read(cx).full_paths, !full))
                .unwrap();
            if !full {
                pointer_click(&app, cx, 1100., 23.).await;
            }
        }
        pointer_click(&app, cx, 1100., 23.).await;
        cx.update(|_, cx| assert!(app.read(cx).full_paths)).unwrap();
    }
    println!("PASS menu clicks, dismissal and view toggles");
    if nt {
        pointer_click(&app, cx, 230., 243.).await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().record().unwrap().usn, 38848))
            .unwrap();
        pointer_click(&app, cx, 230., 214.).await;
        pointer_click(&app, cx, 916., 138.).await;
        cx.update(|_, cx| assert!(app.read(cx).view().history.is_some()))
            .unwrap();
        pointer_click(&app, cx, 830., 145.).await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().record().unwrap().usn, 38848))
            .unwrap();
        pointer_click(&app, cx, 830., 175.).await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().record().unwrap().usn, 38944))
            .unwrap();
        pointer_click(&app, cx, 102., 81.).await;
        cx.update(|_, cx| {
            let view = app.read(cx).view();
            assert!(view.history.is_none());
            assert_eq!(view.record().unwrap().usn, 38944);
        })
        .unwrap();
    } else {
        pointer_click(&app, cx, 760., 213.).await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().finding, 0))
            .unwrap();
        pointer_click(&app, cx, 760., 245.).await;
        pointer_click(&app, cx, 1184., 616.).await;
        cx.update(|_, cx| assert_eq!(app.read(cx).view().tab, Tab::Hex))
            .unwrap();
        pointer_click(&app, cx, 612., 197.).await;
        cx.update(|_, cx| {
            let view = app.read(cx).view();
            assert_eq!(view.tab, Tab::Findings);
            assert_eq!(view.finding().unwrap().value, "invalid-idat.png");
        })
        .unwrap();
    }
    println!("PASS mouse round trip");
}

fn selection(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, dest: &Path, nt: bool) {
    use crate::readout::SelectionProbe;
    let (x, y, expected, keyboard, prefix) = if nt {
        (972., 299., "검토", "\\검토", "path")
    } else {
        (693., 305., "Tue", "Tue", "header")
    };
    let y = y + forensic_ui::caption::height(w);
    let a = point(px(x), px(y));
    let b = point(px(x + if nt { 34. } else { 24. }), px(y));
    let drag = |w: &mut Window, cx: &mut App, end: Point<Pixels>| {
        let _ = w.draw(cx);
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: a,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position: a,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        let _ = w.draw(cx);
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: end,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
            cx,
        );
        let _ = w.draw(cx);
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position: end,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        let _ = w.draw(cx);
    };
    drag(w, cx, b);
    let part = base::TextSelection::selected_text(w, cx);
    save(app, w, cx, dest, &format!("{prefix}-drag"));
    assert!(
        part.contains(expected) && part.chars().count() <= 7,
        "drag selection {part:?}"
    );
    w.dispatch_keystroke(Keystroke::parse("ctrl-c").unwrap(), cx);
    assert_eq!(cx.global::<SelectionProbe>().0, part);
    cx.global_mut::<SelectionProbe>().0.clear();
    drag(w, cx, a);
    for key in ["home", "shift-right", "shift-right", "shift-right"] {
        w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
        let _ = w.draw(cx);
    }
    save(app, w, cx, dest, &format!("{prefix}-shift"));
    w.dispatch_keystroke(Keystroke::parse("ctrl-c").unwrap(), cx);
    assert_eq!(cx.global::<SelectionProbe>().0, keyboard);
    w.dispatch_keystroke(Keystroke::parse("ctrl-a").unwrap(), cx);
    let _ = w.draw(cx);
    w.dispatch_keystroke(Keystroke::parse("ctrl-c").unwrap(), cx);
    let full = if nt {
        r"\검토 자료\report-final.docx"
    } else {
        "Tue, 17 Nov 2026 12:01:00 +0000"
    };
    assert_eq!(cx.global::<SelectionProbe>().0, full);
    println!("PASS {prefix} copy payload via private sink");
    w.focus(&app.read(cx).focus.clone(), cx);
    base::TextSelection::clear(w, cx);
    println!("PASS {prefix} partial selection mouse and keyboard");
}

async fn standalone_mft(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, root: &Path) {
    let folder = PathBuf::from(std::env::var_os("FORENSIC_SNAPSHOT_FIXTURE").unwrap());
    cx.update(|w, cx| {
        resize(w, cx, 1280., WINDOW_HEIGHT);
        app.update(cx, |s, cx| {
            s.command(Cmd::Settings, w, cx);
            if !s.dark {
                s.command(Cmd::Theme(!s.dark), w, cx);
            }
            s.paths = vec![folder.join("$J"), folder.join("$MFT")];
            s.command(Cmd::Remove(0), w, cx);
            assert_eq!(s.paths[1], folder.join("$MFT"));
            w.focus(&s.focus, cx);
        });
        save(app, w, cx, root, "mft-intake");
    })
    .unwrap();
    press(app, cx, "enter").await;
    cx.update(|_, cx| {
        let s = app.read(cx);
        assert!(
            !s.settings && s.view().count() == 3,
            "MFT open failed: {}",
            s.message
        );
    })
    .unwrap();
    press(app, cx, "down").await;
    cx.update(|w, cx| {
        assert_eq!(app.read(cx).view().mft_row().unwrap().name(), "검토 자료");
        save(app, w, cx, root, "mft-overview");
        perform(app, w, cx, Op::Tab(Tab::Fields));
        save(app, w, cx, root, "mft-fields");
    })
    .unwrap();
    press(app, cx, "enter").await;
    cx.update(|w, cx| {
        let v = app.read(cx).view();
        assert_eq!(v.tab, Tab::Hex);
        assert_eq!(v.evidence.as_ref().unwrap().offset(), 0x2438);
        save(app, w, cx, root, "mft-hex");
        perform(app, w, cx, Op::Jump(0x243a, 2));
        let mut q = app.read(cx).view().query.clone();
        q.order("name");
        q.limit = 1;
        perform(app, w, cx, Op::Query(q));
        let v = app.read(cx).view();
        assert_eq!(v.tab, Tab::Hex);
        assert_eq!(v.evidence.as_ref().unwrap().offset(), 0x243a);
        perform(app, w, cx, Op::Tab(Tab::Json));
        resize(w, cx, 820., 500.);
        app.update(cx, |s, cx| s.command(Cmd::Theme(!s.dark), w, cx));
        let mut page = app.read(cx).view().query.clone();
        page.limit = 200;
        perform(app, w, cx, Op::Query(page));
        save(app, w, cx, root, "mft-json");
        perform(app, w, cx, Op::Tab(Tab::Overview));
        save(app, w, cx, root, "mft-narrow");
        perform(app, w, cx, Op::Report(0, 0));
        perform(app, w, cx, Op::Parent);
        assert_eq!(app.read(cx).view().mft_row().unwrap().name(), "검토 자료");
    })
    .unwrap();
    println!("PASS standalone MFT slots, names, sort, page, offset and report return");
}

fn verify_detached(
    app: &Entity<Desktop>,
    cx: &mut App,
    root: &Path,
    name: &str,
    width: f32,
    height: f32,
) {
    let case = app.read(cx).case.clone().unwrap();
    let selected = case.view.evidence.clone().unwrap();
    let original = selected.offset();
    let hex = selected.hex();
    let was = cx.windows().len();
    let (handle, child) = Desktop::evidence_window(case, true, cx).unwrap();
    handle
        .update(cx, |_, w, cx| {
            resize(w, cx, width, height);
            let copy = child.read(cx).view().evidence.as_ref().unwrap();
            assert_eq!(copy.offset(), original);
            assert_eq!(copy.hex(), hex);
            assert_eq!(copy.origin, selected.origin);
            save(&child, w, cx, root, name);
            let _ = w.draw(cx);
            w.dispatch_keystroke(Keystroke::parse("ctrl-c").unwrap(), cx);
            assert_eq!(cx.global::<readout::SelectionProbe>().0, hex);
            cx.global_mut::<readout::SelectionProbe>().0.clear();
            w.dispatch_keystroke(Keystroke::parse("ctrl-g").unwrap(), cx);
            assert!(child.read(cx).jump.read(cx).focus_handle(cx).is_focused(w));
            child.update(cx, |s, cx| s.command(Cmd::Byte(0), w, cx));
            let moved = child.read(cx).view().evidence.as_ref().unwrap();
            assert_eq!(moved.offset(), selected.base);
            assert_eq!(moved.length, 1);
            let _ = w.draw(cx);
            w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
        })
        .unwrap();
    let unchanged = app.read(cx).view().evidence.as_ref().unwrap();
    assert_eq!(unchanged.offset(), original);
    assert_eq!(unchanged.hex(), hex);
    assert_eq!(cx.windows().len(), was);
    println!(
        "PASS detached {name} separate window and cursor 0x{original:X} {} bytes, Esc return",
        selected.length
    );
}
fn linked(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, dest: &Path) {
    let folder =
        PathBuf::from(std::env::var_os("FORENSIC_SNAPSHOT_FIXTURE").expect("linked fixture"));
    let paths = vec![folder.join("$J"), folder.join("$MFT")];
    let case = Case::open(Product::Ntfs, &paths, &Cancel::default()).unwrap();
    app.update(cx, |s, cx| {
        s.paths = paths;
        s.settings = true;
        s.case = None;
        s.command(Cmd::Theme(!s.dark), w, cx);
    });
    save(app, w, cx, dest, "linked-intake");
    app.update(cx, |s, cx| s.accept(case, None, w, cx));
    perform(
        app,
        w,
        cx,
        Op::Query(Query {
            text: "report".into(),
            ..Default::default()
        }),
    );
    perform(app, w, cx, Op::Select(1));
    assert_eq!(
        app.read(cx).view().record().unwrap().path(),
        r"\검토 자료\report-final.docx"
    );
    save(app, w, cx, dest, "linked-overview");
    selection(app, w, cx, dest, true);
    perform(app, w, cx, Op::Mft(0));
    let evidence = app.read(cx).view().evidence.as_ref().unwrap();
    assert_eq!(evidence.offset(), 0x2438);
    assert_eq!(evidence.hex(), "30 00 00 00");
    assert!(app.read(cx).jump.read(cx).value().is_empty());
    save(app, w, cx, dest, "linked-hex");
    verify_detached(app, cx, dest, "ntfs-window-mft", 820., 500.);
    perform(app, w, cx, Op::Back);
    let view = app.read(cx).view();
    assert_eq!(view.evidence.as_ref().unwrap().offset(), 0x985c);
    assert_eq!(view.tab, Tab::Overview);
    println!("PASS linked MFT attribute and journal return");
    perform(app, w, cx, Op::Tab(Tab::Hex));
    verify_detached(app, cx, dest, "ntfs-window-journal", 900., 746.);
    perform(app, w, cx, Op::Tab(Tab::Overview));
}

fn additional_mail(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, dest: &Path) {
    let source = PathBuf::from(std::env::var_os("FORENSIC_DUPLICATE_DATE").unwrap());
    let open = |path: PathBuf, w: &mut Window, cx: &mut App| {
        let case = Case::open(
            Product::Mail,
            std::slice::from_ref(&path),
            &Cancel::default(),
        )
        .unwrap();
        app.update(cx, |s, cx| {
            s.paths = vec![path];
            s.input.update(cx, |i, cx| i.set_value("", w, cx));
            s.accept(case, None, w, cx);
        });
    };
    open(source, w, cx);
    perform(
        app,
        w,
        cx,
        Op::Query(Query {
            anomalies: true,
            ..Default::default()
        }),
    );
    let fields = app.read(cx).view().finding().unwrap().fields.clone();
    assert_eq!(fields.len(), 2);
    save(app, w, cx, dest, "duplicate-date");
    selection(app, w, cx, dest, false);
    for (i, field) in fields.iter().enumerate() {
        let span = field.range.as_ref().unwrap();
        perform(app, w, cx, Op::Original(span.offset, span.length as usize));
        assert!(
            app.read(cx)
                .view()
                .evidence
                .as_ref()
                .unwrap()
                .selected()
                .starts_with(b"Date:")
        );
        save(app, w, cx, dest, &format!("duplicate-header-{}", i + 1));
        perform(app, w, cx, Op::Back);
        assert_eq!(app.read(cx).view().tab, Tab::Findings);
    }
    println!("PASS EML duplicate header offsets and return");
    screens::store_tree(app, w, cx, dest);
    // Exercise external verification fixtures without writing any images or message text.
    let sources = PathBuf::from(std::env::var_os("FORENSIC_MAIL_FIXTURES").unwrap());
    for (file, format) in [
        ("poi-msg/simple_test_msg.msg", "Msg"),
        ("pst/libyal-outlook.pst", "Pst"),
        ("ost/pstextractortest.ost", "Ost"),
    ] {
        let path = sources.join(file);
        if !path.exists() {
            println!("SKIP {format} fixture missing");
            continue;
        }
        open(path, w, cx);
        perform(app, w, cx, Op::Tab(Tab::Headers));
        let _ = w.draw(cx);
        let v = app.read(cx).view();
        let index = v
            .messages
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|m| m.header_property.is_some());
        if let Some(i) = index {
            perform(app, w, cx, Op::Select(i));
            perform(app, w, cx, Op::Original(0, 1));
            let _ = w.draw(cx);
            assert!(matches!(
                app.read(cx).view().evidence.as_ref().unwrap().origin,
                view_logic::Origin::Property { .. }
            ));
            perform(app, w, cx, Op::Back);
            assert_eq!(app.read(cx).view().tab, Tab::Headers);
        }
        let stored = app
            .read(cx)
            .view()
            .detail
            .as_ref()
            .unwrap()
            .stored
            .iter()
            .position(|s| s.length.is_some_and(|n| n > 0));
        if let Some(i) = stored {
            perform(app, w, cx, Op::Property(i));
            let _ = w.draw(cx);
            assert!(matches!(
                app.read(cx).view().evidence.as_ref().unwrap().origin,
                view_logic::Origin::Property { field: Some(_), .. }
            ));
            perform(app, w, cx, Op::Back);
        }
        if format != "Msg" {
            let (source, folder) = {
                let v = app.read(cx).view();
                let m = v.message().unwrap();
                (m.source.clone(), m.folder_nid.unwrap())
            };
            let q = Query {
                source: Some(source.clone()),
                folder: Some(folder),
                ..Default::default()
            };
            perform(app, w, cx, Op::Query(q.clone()));
            let _ = w.draw(cx);
            let v = app.read(cx).view();
            let count = v.count();
            assert!(
                count > 0
                    && v.messages
                        .as_ref()
                        .unwrap()
                        .rows
                        .iter()
                        .all(|m| m.folder_nid == Some(folder) && m.source == source)
            );
            assert!(v.evidence.is_none() && v.tab == Tab::Body);
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    include_children: true,
                    ..q
                }),
            );
            assert!(app.read(cx).view().count() >= count);
            resize(w, cx, 820., 500.);
            app.update(cx, |s, cx| s.command(Cmd::ToggleFolders, w, cx));
            let _ = w.draw(cx);
            perform(app, w, cx, Op::Query(Query::default()));
            resize(w, cx, 1280., WINDOW_HEIGHT);
            let mut selected = app.read(cx).case.clone().unwrap();
            let dest = PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap())
                .join("검수 결과");
            let hits = selected.view.count();
            selected
                .update(Op::ExportResults(
                    dest,
                    if format == "Pst" { "pst" } else { "ost" },
                ))
                .unwrap();
            let receipt = selected.view.exported.unwrap();
            println!("PASS batch receipt {}", receipt.job_id);
            assert!(receipt.files >= hits && receipt.messages == hits);
            println!(
                "PASS {format} folder scope and descendants with {} verified export items",
                receipt.files
            );
        }
        println!(
            "PASS {format} header={} stored={}",
            index.is_some(),
            stored.is_some()
        );
    }
}

fn theme_samples(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, root: &Path, mode: &str) {
    use gpui_kit::component::ThemeRegistry;
    let Some(dir) = std::env::var_os("FORENSIC_TEST_THEMES") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let out = root.join("themes");
    std::fs::create_dir_all(&out).unwrap();
    let dark = mode == "dark";
    let (day, night) = {
        let t = Theme::global(cx);
        (t.light_theme.clone(), t.dark_theme.clone())
    };
    for (file, light, night_name) in [
        ("default", "Default Light", "Default Dark"),
        ("hybrid", "Hybrid Light", "Hybrid Dark"),
        ("catppuccin", "Catppuccin Latte", "Catppuccin Mocha"),
        ("macos-classic", "macOS Classic Light", "macOS Classic Dark"),
    ] {
        let registry = ThemeRegistry::global_mut(cx);
        registry
            .load_themes_from_str(
                &std::fs::read_to_string(dir.join(format!("{file}.json"))).unwrap(),
            )
            .unwrap();
        let cfg = registry
            .themes()
            .get(if dark { night_name } else { light })
            .unwrap()
            .clone();
        Theme::update(cx, |t| t.apply_config(&cfg));
        let p = widgets::Palette::current(cx);
        println!(
            "theme {file} {mode} bg={:06x} surface={:06x} text={:06x} muted={:06x} accent={:06x} selected={:06x}",
            p.bg, p.paper, p.ink, p.muted, p.accent, p.sel
        );
        save(app, w, cx, &out, &format!("theme-{file}-{mode}"));
    }
    Theme::update(cx, |t| {
        t.light_theme = day;
        t.dark_theme = night;
    });
    design::apply(dark, w, cx);
}

fn menu_test(
    app: &Entity<Desktop>,
    w: &mut Window,
    cx: &mut App,
    dest: &Path,
    product: &str,
    mode: &str,
) {
    let selected = app.read(cx).view().evidence.as_ref().unwrap().offset();
    let focus = app.read(cx).focus.clone();
    w.focus(&focus, cx);
    let step = |key: &'static str, w: &mut Window, cx: &mut App| {
        let _ = w.draw(cx);
        w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
        let _ = w.draw(cx);
    };
    step("alt-f", w, cx);
    assert_eq!(app.read(cx).menu.as_ref().unwrap().which, 0);
    save(app, w, cx, dest, &format!("{product}-file-{mode}"));
    step("right", w, cx);
    assert_eq!(app.read(cx).menu.as_ref().unwrap().which, 1);
    step("down", w, cx);
    save(app, w, cx, dest, &format!("{product}-edit-{mode}"));
    step("right", w, cx);
    assert_eq!(app.read(cx).menu.as_ref().unwrap().which, 2);
    save(app, w, cx, dest, &format!("{product}-view-{mode}"));
    step("escape", w, cx);
    assert!(app.read(cx).menu.is_none() && focus.is_focused(w));
    step("alt-e", w, cx);
    step("down", w, cx);
    step("enter", w, cx);
    assert_eq!(
        cx.global::<readout::SelectionProbe>().0,
        format!("0x{selected:X}")
    );
    assert!(app.read(cx).menu.is_none());
    assert_eq!(
        app.read(cx).view().evidence.as_ref().unwrap().offset(),
        selected
    );
    step("f10", w, cx);
    step("left", w, cx);
    assert_eq!(app.read(cx).menu.as_ref().unwrap().which, 2);
    step("escape", w, cx);
    println!("PASS {product} menu {mode} shortcuts focus and offset");
}

fn check_bottom(app: &Entity<Desktop>, w: &mut Window, cx: &mut App, root: &Path, name: &str) {
    let scroll = app.read(cx).details.clone();
    let offset = app.read(cx).view().evidence.as_ref().unwrap().offset();
    let max = scroll.max_offset().y;
    scroll.set_offset(point(px(0.), -max));
    save(app, w, cx, root, name);
    assert!((f32::from(scroll.offset().y + max)).abs() < 1.);
    assert_eq!(
        app.read(cx).view().evidence.as_ref().unwrap().offset(),
        offset
    );
    scroll.set_offset(point(px(0.), px(0.)));
    println!("PASS {name} detail scroll with selection");
}
