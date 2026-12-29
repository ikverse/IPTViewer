//! Touch screens (2026-12-29): the window's finger events go to the screens' own touch code
//! (`iptviewer_ui::touch`) and never reach Slint; a real mouse brings the mouse look back.
//! Also Windows' touch keyboard, shown for a tap on a sign-in field.

use std::rc::Rc;
use std::time::Instant;

use iptviewer_ui::touch::{Phase, Touched};
use iptviewer_ui::Screens;
use slint::winit_030::winit::event::{ElementState, TouchPhase, WindowEvent};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::ComponentHandle;

/// Windows may move the mouse pointer itself around a touch: no mouse for this long after one.
const MOUSE_QUIET_MS: u128 = 500;

/// Call once, before the window shows.
pub fn listen(screens: &Rc<Screens>) {
    let weak = Rc::downgrade(screens);
    let clock = Instant::now();
    let mut last_touch: Option<Instant> = None;
    let mut pointer = None;
    let mut keyboard = false;
    screens.window().window().on_winit_window_event(move |window, event| {
        let Some(screens) = weak.upgrade() else { return EventResult::Propagate };
        let after_touch = |t: &Option<Instant>| t.is_some_and(|t| t.elapsed().as_millis() < MOUSE_QUIET_MS);
        match event {
            WindowEvent::Touch(t) => {
                last_touch = Some(Instant::now());
                let phase = match t.phase {
                    TouchPhase::Started => Phase::Started,
                    TouchPhase::Moved => Phase::Moved,
                    TouchPhase::Ended => Phase::Ended,
                    TouchPhase::Cancelled => Phase::Cancelled,
                };
                let at = t.location.to_logical::<f32>(window.scale_factor() as f64);
                match screens.touch(t.id, phase, at.x, at.y, clock.elapsed().as_secs_f64() * 1000.0) {
                    Touched::Field => {
                        keyboard = true;
                        touch_keyboard(crate::app::owner_of(window), true);
                    }
                    Touched::Elsewhere if keyboard => {
                        keyboard = false;
                        touch_keyboard(crate::app::owner_of(window), false);
                    }
                    _ => {}
                }
                EventResult::PreventDefault
            }
            WindowEvent::CursorMoved { position, .. } => {
                // only a pointer that really moved, and not by the touch
                let moved = pointer.replace(*position).is_some_and(|p| p != *position);
                if after_touch(&last_touch) {
                    return EventResult::PreventDefault;
                }
                if moved {
                    screens.mouse_used();
                }
                EventResult::Propagate
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::MouseWheel { .. } => {
                if after_touch(&last_touch) {
                    return EventResult::PreventDefault;
                }
                screens.mouse_used();
                EventResult::Propagate
            }
            _ => EventResult::Propagate,
        }
    });
}

/// Shows or hides Windows' touch keyboard; Windows itself shows none while a real keyboard is
/// attached and in use. Nothing happens when it refuses.
#[cfg(windows)]
fn touch_keyboard(hwnd: isize, show: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IInputPaneInterop;
    use windows::UI::ViewManagement::InputPane;
    if hwnd == 0 {
        return;
    }
    let r = (|| -> windows::core::Result<bool> {
        let interop = windows::core::factory::<InputPane, IInputPaneInterop>()?;
        let pane: InputPane = unsafe { interop.GetForWindow(HWND(hwnd as _))? };
        if show { pane.TryShow() } else { pane.TryHide() }
    })();
    if let Err(e) = r {
        crate::log::line(&format!("touch keyboard: {e}"));
    }
}

#[cfg(not(windows))]
fn touch_keyboard(_: isize, _: bool) {}
