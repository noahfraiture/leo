//! Native mouse input for desktop regressions that depend on WebKit hit testing.
use dioxus::desktop::{DesktopContext, wry::WebViewExtMacOS};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSPoint, NSProcessInfo};
use std::time::Duration;

/// Press and release in the test window without moving the system cursor or activating another app.
pub async fn click(desktop: &DesktopContext, [x, y]: [f64; 2]) -> Result<(), &'static str> {
    let web = desktop.webview.webview();
    let window = desktop.webview.ns_window();
    let y = if web.isFlipped() {
        y
    } else {
        web.bounds().size.height - y
    };
    let point = web.convertPoint_toView(NSPoint::new(x, y), None);
    let event = |kind, number, pressure| {
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, point, NSEventModifierFlags::empty(), NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(), None, number, 1, pressure,
        )
        .ok_or("could not create the desktop test mouse event")
    };
    web.mouseMoved(&*event(NSEventType::MouseMoved, 1, 0.0)?);
    web.mouseDown(&*event(NSEventType::LeftMouseDown, 2, 1.0)?);
    // Let several playing frames elapse between the user's press and release.
    tokio::time::sleep(Duration::from_millis(150)).await;
    web.mouseUp(&*event(NSEventType::LeftMouseUp, 3, 0.0)?);
    Ok(())
}
