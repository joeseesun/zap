//! A desktop keyboard's own guide keys (`iptv_nav::Profile::Keyboard`
//! binds them; a remote never sends them): Home back to now, Shift + Left
//! and Right an hour, Ctrl (Cmd) + Left and Right a day, Tab the groups.

use iptv_nav::Action;
use iptv_presentation::guide::moves::{DAY, HOUR};
use nsh_core::prelude::Owner;

use crate::root::guide::GuideCommand;

pub(crate) fn apply(owner: Owner, action: Action) {
    let view = crate::guide::lists::view(owner);
    let step = |minutes: i32| {
        crate::root::guide::command(
            owner,
            GuideCommand::StepTime {
                minutes,
                view: view.clone(),
            },
        )
    };
    match action {
        Action::JumpToNow => crate::root::guide::command(owner, GuideCommand::JumpToNow),
        Action::HourBack => step(-HOUR),
        Action::HourForward => step(HOUR),
        Action::DayBack => step(-DAY),
        Action::DayForward => step(DAY),
        Action::ToggleGroups => {
            crate::root::guide::command(owner, GuideCommand::ToggleGroups(view));
        }
        _ => {}
    }
}
