//! Touchscreen gestures. GPUI turns fingers into taps, pans, long presses and drags;
//! this maps them onto the app: swipe sideways to go back and forward, hold for the
//! right-click menu, and drag the controls that were written for a mouse.
use gpui_kit::*;
use std::cell::{Cell, RefCell};

/// How far a finger has to travel for a swipe.
pub const SWIPE: f32 = 80.;

thread_local! {
    static PAN: RefCell<Pan> = RefCell::default();
    /// a finger is dragging a control as if it were the mouse
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swipe {
    Left,
    Right,
    Up,
    Down,
}

/// One finger's pan, from touching the screen to letting go. The momentum that GPUI
/// adds afterwards is not part of it.
#[derive(Clone, Copy, Default)]
pub struct Pan {
    travel: Point<f32>,
    live: bool,
}

impl Pan {
    /// Follows the pan and returns the swipe it was once the finger lifts.
    pub fn follow(&mut self, ev: &ScrollEvent) -> Option<Swipe> {
        if ev.touch_phase == TouchPhase::Started {
            *self = Self { live: true, ..Self::default() };
        }
        if !self.live {
            return None;
        }
        let step = pan_step(ev);
        self.travel = point(self.travel.x + step.x, self.travel.y + step.y);
        match ev.touch_phase {
            TouchPhase::Started | TouchPhase::Moved => None,
            TouchPhase::Cancelled => {
                self.live = false;
                None
            }
            TouchPhase::Ended => {
                self.live = false;
                swipe_of(self.travel)
            }
        }
    }
}

fn swipe_of(travel: Point<f32>) -> Option<Swipe> {
    let Point { x, y } = travel;
    if x.abs() >= SWIPE && x.abs() > 2. * y.abs() {
        Some(if x > 0. { Swipe::Right } else { Swipe::Left })
    } else if y.abs() >= SWIPE && y.abs() > 2. * x.abs() {
        Some(if y > 0. { Swipe::Down } else { Swipe::Up })
    } else {
        None
    }
}

/// How far this step of a pan moved. Fingers always report pixels.
pub fn pan_step(ev: &ScrollEvent) -> Point<f32> {
    match ev.delta {
        ScrollDelta::Pixels(d) => point(d.x.into(), d.y.into()),
        ScrollDelta::Lines(_) => Point::default(),
    }
}

pub fn is_sideways(ev: &ScrollEvent) -> bool {
    let step = pan_step(ev);
    ev.source == ScrollSource::Touch && step.x.abs() > step.y.abs()
}

/// Swiping a page right goes back, left goes forward. A sideways pan is kept from the
/// scroll area around it, which would otherwise scroll down by it.
pub fn swipe_page(ev: &ScrollEvent, window: &mut Window, cx: &mut App) {
    if ev.source != ScrollSource::Touch {
        return;
    }
    let swipe = PAN.with(|pan| pan.borrow_mut().follow(ev));
    if is_sideways(ev) {
        cx.stop_propagation();
    }
    match swipe {
        Some(Swipe::Right) => super::app::go_back(window, cx),
        Some(Swipe::Left) => super::app::go_forward(window, cx),
        _ => {}
    }
}

/// The first child of a scroll area: sees a pan after everything in the area and
/// before the area itself.
pub fn swipe_layer() -> impl IntoElement {
    canvas(
        // the visible area: the layer's own bounds scroll away with the content
        |_, window, _| window.insert_hitbox(window.content_mask().bounds, HitboxBehavior::Normal),
        |_, hitbox, window, _| {
            window.on_mouse_event(move |ev: &ScrollEvent, phase, window, cx| {
                if phase.bubble() && hitbox.should_handle_scroll(window) {
                    swipe_page(ev, window, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Lets a finger drag its parent the way the mouse does, instead of panning the page.
/// The window needs a [`drag_forwarder`].
pub fn drag_as_mouse() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |_, hitbox, window, _| {
            window.on_mouse_event(move |ev: &TouchDragEvent, phase, window, cx| {
                if !phase.bubble() || ev.phase != TouchPhase::Started || !hitbox.should_handle_scroll(window) {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                DRAGGING.set(true);
                let position = ev.position;
                window.defer(cx, move |window, cx| {
                    // the mouse gets there before it presses
                    window.dispatch_event(mouse_move(position, None), cx);
                    window.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() }),
                        cx,
                    );
                });
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Whether the mouse events being handled come from a finger dragging a control.
pub fn dragging() -> bool {
    DRAGGING.get()
}

/// Turns the rest of a drag started on a [`drag_as_mouse`] control into mouse events.
/// It belongs to the window, since the control may move or go away meanwhile.
/// It also ends the text selection a tap left open: the mouse does that by moving on,
/// and scrolling would extend it.
pub fn drag_forwarder() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|ev: &TouchDragEvent, phase, window, cx| {
                if !phase.capture() {
                    return;
                }
                if ev.phase == TouchPhase::Started {
                    gpui_kit::base::TextSelection::end(window, cx);
                }
                if !dragging() {
                    return;
                }
                let position = ev.position;
                match ev.phase {
                    TouchPhase::Started => {}
                    TouchPhase::Moved => window.defer(cx, move |window, cx| {
                        window.dispatch_event(mouse_move(position, Some(MouseButton::Left)), cx);
                    }),
                    TouchPhase::Ended | TouchPhase::Cancelled => window.defer(cx, move |window, cx| {
                        window.dispatch_event(
                            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() }),
                            cx,
                        );
                        DRAGGING.set(false);
                    }),
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Holding a finger on something opens its right-click menu, unless it handles the
/// long press itself. The first child of the window's root, so it is asked last.
pub fn hold_for_menu() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|ev: &LongPressEvent, phase, window, cx| {
                if !phase.bubble() || ev.phase != TouchPhase::Started || window.default_prevented() {
                    return;
                }
                window.prevent_default();
                let position = ev.start_position;
                window.defer(cx, move |window, cx| {
                    let button = MouseButton::Right;
                    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position, click_count: 1, ..Default::default() }), cx);
                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position, click_count: 1, ..Default::default() }), cx);
                });
            });
        },
    )
    .absolute()
    .size_0()
}

fn mouse_move(position: Point<Pixels>, pressed_button: Option<MouseButton>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, modifiers: Modifiers::default() })
}

#[cfg(test)]
mod tests {
    use super::{Pan, Swipe};
    use gpui_kit::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point, px};

    fn pan(steps: &[(f32, f32)], end: TouchPhase) -> (Pan, Option<Swipe>) {
        let mut pan = Pan::default();
        for (i, &(x, y)) in steps.iter().enumerate() {
            let phase = if i == 0 { TouchPhase::Started } else { TouchPhase::Moved };
            assert_eq!(pan.follow(&step(x, y, phase)), None, "a swipe only counts once the finger lifts");
        }
        let swipe = pan.follow(&step(0., 0., end));
        (pan, swipe)
    }

    fn step(x: f32, y: f32, touch_phase: TouchPhase) -> ScrollEvent {
        ScrollEvent { delta: ScrollDelta::Pixels(point(px(x), px(y))), touch_phase, source: ScrollSource::Touch, ..Default::default() }
    }

    #[::core::prelude::v1::test]
    fn a_long_straight_pan_is_a_swipe() {
        assert_eq!(pan(&[(50., 0.), (50., 5.)], TouchPhase::Ended).1, Some(Swipe::Right));
        assert_eq!(pan(&[(-50., 0.), (-50., 5.)], TouchPhase::Ended).1, Some(Swipe::Left));
        assert_eq!(pan(&[(0., -90.)], TouchPhase::Ended).1, Some(Swipe::Up));
        assert_eq!(pan(&[(0., 90.)], TouchPhase::Ended).1, Some(Swipe::Down));
    }

    #[::core::prelude::v1::test]
    fn short_diagonal_reversed_and_cancelled_pans_are_not() {
        assert_eq!(pan(&[(40., 0.)], TouchPhase::Ended).1, None);
        assert_eq!(pan(&[(100., 0.), (0., 80.)], TouchPhase::Ended).1, None);
        assert_eq!(pan(&[(100., 0.), (-90., 0.)], TouchPhase::Ended).1, None);
        assert_eq!(pan(&[(200., 0.)], TouchPhase::Cancelled).1, None);
    }

    #[::core::prelude::v1::test]
    fn momentum_after_the_finger_lifts_is_ignored() {
        let (mut pan, _) = pan(&[(40., 0.)], TouchPhase::Ended);
        assert_eq!(pan.follow(&step(300., 0., TouchPhase::Moved)), None);
        assert_eq!(pan.follow(&step(0., 0., TouchPhase::Ended)), None);
    }
}
