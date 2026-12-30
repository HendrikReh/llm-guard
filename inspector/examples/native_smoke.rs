//! Run explicitly on a Mac with a desktop session. No real profile or provider.
// The binary owns its headless tests. Avoid registering them a second time
// under the example's module path when Cargo builds all test harnesses.
#![cfg(not(test))]

#[path = "../src/main.rs"]
#[allow(dead_code)] // Reuse the production view without invoking the CLI entry point.
mod app;
#[path = "../tests/support/mod.rs"]
mod support;

use app::init_app;
use gpui_kit::{
    assets::Assets,
    component::WindowExt,
    prelude::*,
    px, size,
    test::{TestQueryExt, TestWindowExt},
    Bounds, WindowBounds, WindowOptions,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};

fn main() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("profiles.yaml");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(&config, format!(
        "schema_version: 1\ndefault_provider: noop\nproviders:\n  - name: noop\n  - name: desk\n    provider: ollama\n    endpoint: http://{}\n    model: smoke\n    max_retries: 0\n",
        listener.local_addr().unwrap()
    )).unwrap();
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        init_app(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1000.), px(750.)),
                cx,
            ))),
            ..Default::default()
        };
        let (handle, _) = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| app::Inspector::new(None, config, window, cx))
        })
        .unwrap();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let expected = handle
                .update(cx, |_, window, cx| {
                    window.render_frame(cx);
                    window.click("ask", cx);
                    assert!(window.has_active_dialog(cx));
                    assert!(window.try_find("review-json").is_none());
                    window.click("cancel-review", cx);
                    window.click("providers", cx);
                    window.click(("profile", 1usize), cx);
                    window.click("save-profile", cx);
                    window.click("inspect", cx);
                    window.click("ask", cx);
                    window.click("review-content", cx);
                    window.press("cmd-a", cx);
                    window.input("Reviewed", cx);
                    window.click("include-scan-details", cx);
                    window.click("review-json", cx);
                    let body = window
                        .find_by_label("Exact JSON request body")
                        .value()
                        .unwrap()
                        .to_owned();
                    assert!(body.contains("Reviewed") && !body.contains("top_findings"));
                    window.click("confirm-review", cx);
                    body
                })
                .unwrap();
            let (mut socket, actual, listener) = cx
                .background_spawn(async move {
                    let (socket, actual) = support::receive(&listener, None);
                    (socket, actual, listener)
                })
                .await;
            assert_eq!(actual, expected);
            socket
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
            drop(socket);
            for _ in 0..100 {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let done = handle
                    .update(cx, |_, window, cx| {
                        window.render_frame(cx);
                        let Some(message) = window.try_find("review-message") else {
                            return false;
                        };
                        assert!(message
                            .label()
                            .unwrap()
                            .contains("local score is unchanged"));
                        window.click("ask", cx);
                        window.click("confirm-review", cx);
                        true
                    }).unwrap();
                if !done { continue; }
                let (mut second, _) = cx.background_spawn(async move {
                    support::receive(&listener, None)
                }).await;
                // Keep the response pending while clicking Cancel and editing.
                handle.update(cx, |_, window, cx| {
                    window.click("stop-review", cx);
                    assert!(window.find("review-message").label().unwrap().contains("cancelled"));
                    window.click("prompt-editor", cx);
                    window.press("cmd-a", cx);
                    window.input("Fresh prompt", cx);
                    window.click("scan", cx);
                    assert_eq!(window.find_by_label("Prompt to scan").value(), Some("Fresh prompt"));
                    assert!(window.try_find("review-message").is_none());
                }).unwrap();
                cx.background_spawn(async move {
                    assert_eq!(second.read(&mut [0]).unwrap(), 0, "cancel must close the connection");
                }).await;
                dir.close().unwrap();
                println!("Native Inspector selection, preview bytes, failure, cancellation and editing passed.");
                cx.update(|cx| cx.quit());
                return;
            }
            panic!("review did not finish");
        }).detach();
    });
}
