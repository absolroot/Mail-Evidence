//! English README scenes, measured in the hidden app window with synthetic samples only.
use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static TARGETS: RefCell<Option<HashMap<String,Bounds<Pixels>>>> = const { RefCell::new(None) };
}

pub(crate) fn target(d: Div, cmd: &Cmd) -> Div {
    if !TARGETS.with(|t| t.borrow().is_some()) {
        return d;
    }
    let key = match cmd {
        Cmd::Find => "input".into(),
        Cmd::Search => "search".into(),
        Cmd::Clear => "reset".into(),
        Cmd::Run(Op::Query(q)) if q.anomalies => "anomalies".into(),
        Cmd::Run(
            a @ (Op::History
            | Op::Activity(..)
            | Op::Select(_)
            | Op::Tab(_)
            | Op::Attachment(_)
            | Op::Finding(_)
            | Op::Inspect
            | Op::Back
            | Op::Compare
            | Op::Original(..)
            | Op::Parent),
        ) => format!("{a:?}"),
        _ => return d,
    };
    // A paint-only child tracks the bounds after flex layout and scrolling.
    d.child(
        canvas(
            move |bounds, _, _| {
                TARGETS.with(|t| {
                    if let Some(map) = t.borrow_mut().as_mut() {
                        map.insert(key.clone(), bounds);
                    }
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    )
}

struct Recorder<'a> {
    app: &'a Entity<Desktop>,
    root: &'a Path,
    timeline: String,
}

impl Recorder<'_> {
    fn shot(&mut self, cx: &mut AsyncWindowContext, name: &str, point: Option<(f32, f32)>) {
        cx.update(|w, cx| {
            assert!(forensic_locale::english() && self.app.read(cx).dark);
            TARGETS.with(|t| *t.borrow_mut() = Some(HashMap::new()));
            save(self.app, w, cx, self.root, name);
        })
        .unwrap();
        self.timeline.push_str(name);
        if let Some((x, y)) = point {
            self.timeline.push_str(&format!(" {x:.7} {y:.7}"));
        }
        self.timeline.push('\n');
    }
    fn read<T>(&self, cx: &mut AsyncWindowContext, f: impl FnOnce(&View) -> T) -> T {
        cx.update(|_, cx| f(self.app.read(cx).view())).unwrap()
    }
    async fn click(&mut self, cx: &mut AsyncWindowContext, name: &str, target: &str) {
        let b = TARGETS.with(|t| {
            let t = t.borrow();
            let map = t.as_ref().unwrap();
            *map.get(target)
                .unwrap_or_else(|| panic!("{name}: missing {target} in {:?}", map.keys()))
        });
        let (x, y) = (f32::from(b.center().x), f32::from(b.center().y));
        let (width, height, caption) = cx
            .update(|w, _| {
                (
                    f32::from(w.viewport_size().width),
                    f32::from(w.viewport_size().height),
                    forensic_ui::caption::height(w),
                )
            })
            .unwrap();
        assert!(
            x > 0. && x < width && y > caption && y < height,
            "{target} outside {width}x{height} at {x},{y}"
        );
        pointer_click(self.app, cx, x, y - caption).await;
        self.shot(cx, name, Some((x / width, y / height)));
    }
    async fn action(&mut self, cx: &mut AsyncWindowContext, name: &str, op: Op) {
        self.click(cx, name, &format!("{op:?}")).await;
    }
    async fn search(&mut self, cx: &mut AsyncWindowContext, term: &str) {
        // Hidden windows inherit the desktop cursor position until the first pointer event.
        cx.update(|w, cx| {
            let _ = w.draw(cx);
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: point(w.viewport_size().width * 0.5, px(18.)),
                    ..Default::default()
                }),
                cx,
            );
        })
        .unwrap();
        self.shot(cx, "start", None);
        self.click(cx, "focus", "input").await;
        for (index, suffix) in [(2, "typing"), (term.len(), "query")] {
            cx.update(|w, cx| {
                self.app.update(cx, |s, cx| {
                    s.input.update(cx, |i, cx| {
                        assert!(i.focus_handle(cx).is_focused(w));
                        i.set_value(&term[..index], w, cx)
                    });
                })
            })
            .unwrap();
            self.shot(cx, suffix, None);
        }
        self.click(cx, "matches", "search").await;
        assert_eq!(self.read(cx, |v| v.query.text.clone()), term);
    }
    async fn ntfs(&mut self, cx: &mut AsyncWindowContext) {
        self.search(cx, "report").await;
        assert_eq!(self.read(cx, View::count), 29);
        let index = self.read(cx, |v| {
            v.nt.as_ref()
                .unwrap()
                .rows
                .iter()
                .position(|r| r.usn == 38944)
                .unwrap()
        });
        self.action(cx, "record", Op::Select(index)).await;
        assert_eq!(self.read(cx, |v| v.record().unwrap().pos), 0x9820);
        self.action(cx, "fields", Op::Tab(Tab::Fields)).await;
        assert_eq!(self.read(cx, |v| v.tab), Tab::Fields);
        self.action(cx, "json", Op::Tab(Tab::Json)).await;
        assert_eq!(self.read(cx, |v| v.tab), Tab::Json);
        self.action(cx, "overview", Op::Tab(Tab::Overview)).await;
        self.action(cx, "history", Op::History).await;
        assert_eq!(self.read(cx, |v| v.active), (2, 1));
        self.action(cx, "created", Op::Activity(0, 0)).await;
        assert_eq!(self.read(cx, |v| v.active), (0, 0));
        self.action(cx, "previous", Op::Activity(2, 0)).await;
        assert_eq!(self.read(cx, |v| v.evidence.as_ref().unwrap().base), 0x97c0);
        self.action(cx, "renamed", Op::Activity(2, 1)).await;
        assert_eq!(
            self.read(cx, |v| v.evidence.as_ref().unwrap().offset()),
            0x985c
        );
        self.action(cx, "compare", Op::Compare).await;
        assert!(self.read(cx, |v| v.comparison.is_some()));
        self.action(cx, "restored", Op::Parent).await;
        assert_eq!(self.read(cx, |v| v.active), (2, 1));
        self.action(cx, "results", Op::Back).await;
        assert!(self.read(cx, |v| v.history.is_none()
            && v.query.text == "report"
            && v.record().unwrap().usn == 38944));
    }
    async fn mail(&mut self, cx: &mut AsyncWindowContext) {
        self.search(cx, "poster").await;
        assert_eq!(self.read(cx, View::count), 3);
        let row = self.read(cx, |v| {
            v.messages
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .position(|m| m.name.contains("poster and booth map"))
                .unwrap()
        });
        self.action(cx, "message", Op::Select(row)).await;
        self.action(cx, "files", Op::Tab(Tab::Attachments)).await;
        let file = self.read(cx, |v| {
            v.detail
                .as_ref()
                .unwrap()
                .attachments
                .iter()
                .position(|a| a.name == "market-stall-map.png")
                .unwrap()
        });
        self.action(cx, "map", Op::Attachment(file)).await;
        assert!(
            cx.update(|_, cx| self.app.read(cx).image.is_some())
                .unwrap()
        );
        self.action(cx, "headers", Op::Tab(Tab::Headers)).await;
        let range = self.read(cx, |v| {
            v.detail
                .as_ref()
                .unwrap()
                .headers
                .iter()
                .find(|h| h.name.eq_ignore_ascii_case("subject"))
                .unwrap()
                .range
                .clone()
                .unwrap()
        });
        self.action(
            cx,
            "subject",
            Op::Original(range.offset, range.length as usize),
        )
        .await;
        assert!(self.read(cx, |v| {
            v.evidence
                .as_ref()
                .unwrap()
                .selected()
                .starts_with(b"Subject:")
        }));
        self.action(cx, "details", Op::Back).await;
        assert_eq!(self.read(cx, |v| v.tab), Tab::Headers);
        self.action(cx, "body", Op::Tab(Tab::Body)).await;
        self.click(cx, "all", "reset").await;
        self.click(cx, "flagged", "anomalies").await;
        assert!(self.read(cx, |v| v.query.anomalies));
        let row = self.read(cx, |v| {
            v.messages
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .position(|m| m.name.contains("Updated Harbor"))
                .unwrap()
        });
        self.action(cx, "artwork", Op::Select(row)).await;
        self.action(cx, "findings", Op::Tab(Tab::Findings)).await;
        let i = self.read(cx, |v| {
            v.detail
                .as_ref()
                .unwrap()
                .findings
                .iter()
                .position(|f| f.value == "invalid-idat.png")
                .unwrap()
        });
        self.action(cx, "length", Op::Finding(i)).await;
        self.action(cx, "hex", Op::Inspect).await;
        assert_eq!(
            self.read(cx, |v| v.evidence.as_ref().unwrap().hex()),
            "00 00 20 08"
        );
        self.action(cx, "return", Op::Back).await;
        assert_eq!(self.read(cx, |v| v.tab), Tab::Findings);
    }
}

pub(super) async fn record(
    app: &Entity<Desktop>,
    nt: bool,
    cx: &mut AsyncWindowContext,
    root: &Path,
) {
    let mut demo = Recorder {
        app,
        root,
        timeline: String::new(),
    };
    if nt {
        demo.ntfs(cx).await;
    } else {
        demo.mail(cx).await;
    }
    std::fs::write(root.join("steps.txt"), demo.timeline).unwrap();
    println!("PASS README en-US");
    cx.update(|_, cx| cx.quit()).unwrap();
}
