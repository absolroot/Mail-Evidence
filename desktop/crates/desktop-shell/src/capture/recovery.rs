use super::*;

async fn open(app: &Entity<Desktop>, cx: &mut AsyncWindowContext, path: &Path) {
    cx.update(|w, cx| app.update(cx, |s, cx| s.open_arguments(vec![path.to_owned()], w, cx)))
        .unwrap();
    settle(app, cx).await;
}

async fn close(app: &Entity<Desktop>, cx: &mut AsyncWindowContext) {
    press(app, cx, "ctrl-w").await;
    cx.update(|_, cx| {
        let s = app.read(cx);
        assert!(s.settings && s.paths.is_empty() && s.case.is_none() && s.json.is_none());
        assert!(s.input.read(cx).value().is_empty() && s.jump.read(cx).value().is_empty());
        assert!(s.origins.is_empty() && s.discovered.is_empty());
    })
    .unwrap();
}

fn selection(s: &Desktop) -> (u64, Vec<u8>) {
    let e = s.view().evidence.as_ref().unwrap();
    (e.offset(), e.selected().to_vec())
}

pub(super) async fn verify(
    app: &Entity<Desktop>,
    cx: &mut AsyncWindowContext,
    root: &Path,
    prefix: &str,
) {
    let nt = prefix == "ntfs";
    let temp = PathBuf::from(std::env::var_os("FORENSIC_ICON_FIXTURES").unwrap()).join("recovery");
    std::fs::create_dir_all(&temp).unwrap();
    let extension = if nt { "csv" } else { "eml" };
    let taken = temp.join(format!("existing.{extension}"));
    let retry = temp.join(format!("retry.{extension}"));
    std::fs::write(&taken, b"original").unwrap();
    let before = cx
        .update(|w, cx| {
            resize(w, cx, 1280., 784.);
            if !nt {
                let offset = app
                    .read(cx)
                    .view()
                    .message()
                    .unwrap()
                    .original
                    .as_ref()
                    .unwrap()
                    .offset;
                perform(app, w, cx, Op::Original(offset, 4));
            }
            let before = selection(app.read(cx));
            app.update(cx, |s, cx| {
                s.jump
                    .update(cx, |f, cx| f.set_value("0x7FFFFFFF+4", w, cx));
                s.command(Cmd::Jump, w, cx);
            });
            before
        })
        .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(
            s.invalid == Some(Invalid::Offset) && !s.message.is_empty(),
            "{}",
            s.message
        );
        assert_eq!(before, selection(s));
        save(app, w, cx, root, &format!("{prefix}-outside"));
        app.update(cx, |s, cx| {
            s.jump.update(cx, |f, cx| {
                f.set_value(format!("0x{:X}+{}", before.0, before.1.len()), w, cx)
            });
            s.command(Cmd::Jump, w, cx);
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert_eq!(selection(s), before);
        assert!(s.message.is_empty() && s.invalid.is_none(), "{}", s.message);
        app.update(cx, |s, cx| {
            s.work(Some(Op::Save(taken.clone(), false)), w, cx)
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert_eq!(std::fs::read(&taken).unwrap(), b"original");
        assert!(s.message.contains("같은 이름"), "{}", s.message);
        assert_eq!(selection(s), before);
        save(app, w, cx, root, &format!("{prefix}-exists"));
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(300.), px(771.)),
                ..Default::default()
            }),
            cx,
        );
        let _ = w.draw(cx);
    })
    .unwrap();
    cx.background_executor()
        .timer(std::time::Duration::from_millis(900))
        .await;
    cx.update(|w, cx| {
        save(app, w, cx, root, &format!("{prefix}-tooltip"));
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(550.), px(60.)),
                ..Default::default()
            }),
            cx,
        );
        app.update(cx, |s, cx| {
            s.work(Some(Op::Save(retry.clone(), false)), w, cx)
        });
    })
    .unwrap();
    settle(app, cx).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(s.message.contains("저장했습니다"), "{}", s.message);
        assert_eq!(selection(s), before);
        assert!(retry.metadata().unwrap().len() > 0);
        assert_eq!(std::fs::read(&taken).unwrap(), b"original");
        w.focus(&s.focus.clone(), cx);
    })
    .unwrap();
    close(app, cx).await;
    cx.update(|w, cx| save(app, w, cx, root, &format!("{prefix}-closed")))
        .unwrap();
    let missing = temp.join(if nt { "Missing.usn" } else { "Missing.eml" });
    open(app, cx, &missing).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(s.settings && s.case.is_none() && (s.pending.is_some() || !s.message.is_empty()));
        save(app, w, cx, root, &format!("{prefix}-arg-error"));
        if app.read(cx).pending.is_some() {
            app.update(cx, |s, cx| s.command(Cmd::Review(Review::Edit), w, cx));
        }
        app.update(cx, |s, cx| s.command(Cmd::Close, w, cx));
    })
    .unwrap();
    let good = if nt {
        PathBuf::from(std::env::var_os("FORENSIC_SNAPSHOT_FIXTURE").unwrap()).join("$J")
    } else {
        let file = temp.join("설정.eml");
        std::fs::write(&file,b"From: A <a@example.com>\r\nTo: B <b@example.com>\r\nDate: Fri, 2 Jan 2026 10:20:00 +0000\r\nMessage-ID: <empty@example.com>\r\nSubject: Empty body\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n").unwrap();
        file
    };
    open(app, cx, &good).await;
    cx.update(|w, cx| {
        let s = app.read(cx);
        assert!(
            s.case.is_some() && !s.settings && s.pending.is_none(),
            "{}",
            s.message
        );
        assert_eq!(s.case.as_ref().unwrap().info.sources.len(), 1);
        assert_eq!(s.paths[0], good);
        assert!(s.view().query.text.is_empty());
        save(app, w, cx, root, &format!("{prefix}-arg"));
        if nt {
            perform(
                app,
                w,
                cx,
                Op::Query(Query {
                    usn: Some(38944),
                    ..Query::default()
                }),
            );
            perform(app, w, cx, Op::Select(0));
            let r = app.read(cx).view().record().unwrap();
            assert_eq!(&*r.resolved.basis, "상위 폴더 미상");
            assert!(r.resolved.snapshot.is_empty() && !r.resolved.notes.is_empty());
            save(app, w, cx, root, "ntfs-no-parent");
        } else {
            perform(app, w, cx, Op::Select(0));
            perform(app, w, cx, Op::Tab(Tab::Body));
            let detail = app.read(cx).view().detail.as_ref().unwrap();
            assert!(detail.body.is_empty());
            resize(w, cx, 820., 500.);
            save(app, w, cx, root, "mail-body-empty");
            perform(app, w, cx, Op::Tab(Tab::Findings));
            app.update(cx, |s, cx| {
                let v = &mut s.case.as_mut().unwrap().view;
                let detail = Arc::make_mut(v.detail.as_mut().unwrap());
                assert!(detail.findings.is_empty());
                detail.unavailable = "LinkDomainMismatch, AttachmentBoundaryMismatch".into();
                cx.notify();
            });
            save(app, w, cx, root, "mail-limited");
        }
    })
    .unwrap();
    println!(
        "PASS {prefix} recovery offsets, no clobber and retry, close, missing then valid startup argument"
    );
}
