use super::*;
use windows_sys::Win32::{
    Foundation::POINT, Graphics::Gdi::ClientToScreen, UI::WindowsAndMessaging::*,
};

async fn hit(cx: &mut AsyncWindowContext, x: f32, y: f32, expected: u32) -> (isize, isize) {
    let (hwnd, coords) = cx
        .update(|w, cx| {
            let _ = w.draw(cx);
            let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(&*w).unwrap().as_raw()
            else {
                unreachable!()
            };
            let hwnd = raw.hwnd.get();
            let position = point(px(x), px(y));
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    ..Default::default()
                }),
                cx,
            );
            let _ = w.draw(cx);
            let mut screen = POINT {
                x: (x * w.scale_factor()).round() as i32,
                y: (y * w.scale_factor()).round() as i32,
            };
            assert_ne!(unsafe { ClientToScreen(hwnd as _, &mut screen) }, 0);
            (
                hwnd,
                ((screen.y as u16 as isize) << 16) | (screen.x as u16 as isize),
            )
        })
        .unwrap();
    // Let the UI thread serve Windows' non-client hit test outside the GPUI update.
    let actual = cx
        .background_executor()
        .spawn(async move {
            let mut result = 0;
            let sent = unsafe {
                SendMessageTimeoutW(
                    hwnd as _,
                    WM_NCHITTEST,
                    0,
                    coords,
                    SMTO_ABORTIFHUNG,
                    4000,
                    &mut result,
                )
            };
            assert_ne!(sent, 0);
            result as u32
        })
        .await;
    assert_eq!(actual, expected, "native hit at ({x},{y})");
    (hwnd, coords)
}
pub(super) async fn verify(
    app: &Entity<Desktop>,
    cx: &mut AsyncWindowContext,
    root: &Path,
    prefix: &'static str,
) {
    for (width, height) in [(1280., WINDOW_HEIGHT), (820., 500.)] {
        cx.update(|w, cx| {
            app.update(cx, |s, cx| {
                s.command(Cmd::Close, w, cx);
                s.show_source_help = false;
                s.message.clear();
            });
            resize(w, cx, width, height);
        })
        .unwrap();
        let bar = cx.update(|w, _| forensic_ui::caption::height(w)).unwrap();
        let center = (bar - 1.) / 2.;
        hit(cx, 198., center, HTCAPTION).await;
        for (dx, role) in [(115., HTMINBUTTON), (69., HTMAXBUTTON), (23., HTCLOSE)] {
            for y in [9., center, bar - 3.] {
                hit(cx, width - dx, y, role).await;
            }
            hit(cx, width - dx, bar + 5., HTCLIENT).await;
        }
        let (hwnd, coords) = hit(cx, width - 23., center, HTCLOSE).await;
        println!(
            "PASS {prefix} caption {width} native HTCAPTION HTMINBUTTON HTMAXBUTTON HTCLIENT HTCLOSE top+center+bottom height={bar}"
        );
        if width == 820. {
            cx.update(|w, cx| {
                save(app, w, cx, root, &format!("{prefix}-caption-close"));
                cx.on_window_closed(move |cx, _| {
                    if cx.windows().is_empty() {
                        println!("PASS {prefix} native caption close");
                        cx.quit();
                    }
                })
                .detach();
            })
            .unwrap();
            for msg in [WM_NCLBUTTONDOWN, WM_NCLBUTTONUP] {
                assert_ne!(
                    unsafe { PostMessageW(hwnd as _, msg, HTCLOSE as usize, coords) },
                    0
                );
            }
        }
    }
}
