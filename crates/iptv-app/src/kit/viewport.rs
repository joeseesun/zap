//! The size of the window the calling view renders in. NSH's `window()` is
//! the main window's size everywhere, so layout reads [`size`] instead: a
//! [player window](crate::playback::player_windows) provides its own.
//!
//! The size is found through the reactive owner: whatever is made under a
//! player window (its views, computed values, effects, listeners and timers)
//! gets that window's. Code run under an owner outside it, such as an
//! app-owned task, gets the main window's.

use nsh_core::prelude::*;

#[derive(Clone, Copy)]
struct Viewport(Signal<Size<Points>>);

/// Makes what the current owner renders from now on lay out in a window of
/// its own, `initial` until its content is measured. The caller sets the
/// signal from its root view's layout.
pub fn provide(initial: Size<Points>) -> Signal<Size<Points>> {
    let size = signal(initial);
    provide_context(Viewport(size));
    size
}

/// The current window's size in points (reactive).
pub fn size() -> Size<Points> {
    use_context::<Viewport>().map_or_else(window, |viewport| viewport.0.get())
}
