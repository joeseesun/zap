//! Cross-feature root operations for the first-run / add-playlist wizard.

use nsh_core::prelude::Owner;

use crate::Ui;
use crate::stores::window::WindowStores;

pub(crate) fn open_first_run(ui: Ui) {
    if let Some(store) = WindowStores::of(ui.owner).wizard {
        store.open_first_run();
    }
}

pub(crate) fn open_add(ui: Ui) {
    if let Some(store) = WindowStores::of(ui.owner).wizard {
        store.open_add();
    }
}

pub(crate) fn is_open() -> bool {
    WindowStores::of(Owner::current())
        .wizard
        .is_some_and(|store| store.is_open())
}

pub(crate) fn is_open_untracked(owner: Owner) -> bool {
    WindowStores::of(owner)
        .wizard
        .is_some_and(|store| store.is_open_untracked())
}
