//! Read-only window facts (`Kit`) for views that do not take whole `Ui`.

use nsh_core::prelude::Signal;

use crate::{Input, theme::Theme};

/// Read-only presentation facts for a window.
#[derive(Clone, Copy)]
pub(crate) struct Kit {
    theme: Signal<Theme>,
    input: Signal<Input>,
}

impl Kit {
    pub(crate) fn new(theme: Signal<Theme>, input: Signal<Input>) -> Self {
        Self { theme, input }
    }

    pub(crate) fn with_theme<R>(self, read: impl FnOnce(&Theme) -> R) -> R {
        self.theme.with(read)
    }

    pub(crate) fn keys_shown(self) -> bool {
        self.input.get().key_hints()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::create_root;
    use nsh_core::prelude::signal;

    #[test]
    fn kit_reads_theme_and_input_facts() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let (owner, ()) = create_root(|| {
            let theme = signal(Theme::default());
            let input = signal(Input::Keys);
            let kit = Kit::new(theme, input);
            assert!(kit.keys_shown());
            assert_eq!(
                kit.with_theme(|t| t.background.panel),
                Theme::default().background.panel
            );
            input.set(Input::Touch);
            assert!(!kit.keys_shown());
        });
        owner.dispose();
    }
}
