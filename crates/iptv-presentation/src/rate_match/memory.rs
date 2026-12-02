//! The display modes remembered for one display: accepted after a trial,
//! unusable after two unanswered ones. Keyed by the display's identity and
//! by size and rate, never by mode id. The app keeps them in a local file
//! of their own (not the settings, so not in backups), and only for a
//! display that may keep them ([`super::Display::lasting`]).

use std::collections::{BTreeMap, BTreeSet};

use super::rate::{ModeKey, Rate, SetupMode};

/// How many trials of a mode may go unanswered before it is unusable.
pub const UNANSWERED_LIMIT: u8 = 2;

/// The modes remembered for the display `identity`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// The display they were remembered on (its product info); `None` for
    /// one without, which is never stored.
    pub identity: Option<String>,
    /// The modes the display supported then, with their HDR types:
    /// another list is another setup (new HDMI settings, another TV behind
    /// the same name).
    pub modes: Vec<SetupMode>,
    accepted: BTreeSet<ModeKey>,
    unusable: BTreeSet<ModeKey>,
    unanswered: BTreeMap<ModeKey, u8>,
}

/// The first line of the stored form.
/// Version 2 adds each setup mode's HDR types; a version 1 file is not
/// read (its modes are tried again).
const HEADER: &str = "patina-rate-match 2";

/// One setup mode in the stored form: width, height, rate × 1001, and its
/// HDR types as bits (`-` where the platform did not say).
fn mode_text(mode: &SetupMode) -> String {
    let hdr = mode
        .hdr
        .map_or_else(|| "-".to_owned(), |bits| bits.to_string());
    let key = mode.key;
    format!("{} {} {} {hdr}", key.width, key.height, key.rate.units())
}

fn mode_of(text: &str) -> Option<SetupMode> {
    let mut fields = text.split(' ');
    let key = ModeKey {
        width: fields.next()?.parse().ok()?,
        height: fields.next()?.parse().ok()?,
        rate: Rate::from_units(fields.next()?.parse().ok()?)?,
    };
    let hdr = match fields.next()? {
        "-" => None,
        bits => Some(bits.parse().ok()?),
    };
    fields.next().is_none().then_some(SetupMode { key, hdr })
}

impl Memory {
    /// Nothing remembered, for the display `identity`.
    pub fn new(identity: Option<String>) -> Self {
        Self {
            identity,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.accepted.is_empty() && self.unusable.is_empty() && self.unanswered.is_empty()
    }

    /// Whether `mode` was kept after a trial.
    pub fn accepted(&self, mode: ModeKey) -> bool {
        self.accepted.contains(&mode)
    }

    /// Whether `mode` went unanswered too often to be tried again.
    pub fn unusable(&self, mode: ModeKey) -> bool {
        self.unusable.contains(&mode)
    }

    /// The viewer kept `mode`.
    pub fn accept(&mut self, mode: ModeKey) {
        self.accepted.insert(mode);
        self.unanswered.remove(&mode);
        self.unusable.remove(&mode);
    }

    /// The viewer reverted `mode` themselves: its next use is a trial again.
    pub fn forget(&mut self, mode: ModeKey) {
        self.accepted.remove(&mode);
    }

    /// A trial of `mode` went unanswered; the second makes it unusable.
    pub fn unanswered(&mut self, mode: ModeKey) {
        self.accepted.remove(&mode);
        let count = self.unanswered.entry(mode).or_insert(0);
        *count = count.saturating_add(1);
        if *count >= UNANSWERED_LIMIT {
            self.unanswered.remove(&mode);
            self.unusable.insert(mode);
        }
    }

    /// Forgets every mode (the setting was turned off).
    pub fn clear(&mut self) {
        self.accepted.clear();
        self.unusable.clear();
        self.unanswered.clear();
    }

    /// The stored form: a header, the identity, then one line per mode.
    /// `None` for a display without an identity, which is never stored.
    pub fn encode(&self) -> Option<String> {
        let identity = self.identity.as_deref()?;
        let modes: Vec<_> = self.modes.iter().map(mode_text).collect();
        let mut text = format!("{HEADER}\n{}\nmodes {}\n", clean(identity), modes.join(";"));
        let line = |text: &mut String, kind: &str, mode: &ModeKey, count: u8| {
            text.push_str(&format!(
                "{kind} {} {} {} {count}\n",
                mode.width,
                mode.height,
                mode.rate.units()
            ));
        };
        for mode in &self.accepted {
            line(&mut text, "accepted", mode, 0);
        }
        for mode in &self.unusable {
            line(&mut text, "unusable", mode, 0);
        }
        for (mode, count) in &self.unanswered {
            line(&mut text, "unanswered", mode, *count);
        }
        Some(text)
    }

    /// The stored form read back; `None` for text that is not one (another
    /// version, a damaged file). A line that cannot be read is left out.
    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let identity = lines.next().filter(|i| !i.is_empty())?.to_owned();
        let mut memory = Self::new(Some(identity));
        let modes = lines.next()?.strip_prefix("modes ")?;
        memory.modes = if modes.is_empty() {
            Vec::new()
        } else {
            modes.split(';').map(mode_of).collect::<Option<_>>()?
        };
        for line in lines {
            let fields: Vec<_> = line.split(' ').collect();
            let [kind, width, height, units, count] = fields[..] else {
                continue;
            };
            let (Ok(width), Ok(height), Some(rate), Ok(count)) = (
                width.parse(),
                height.parse(),
                units.parse().ok().and_then(Rate::from_units),
                count.parse::<u8>(),
            ) else {
                continue;
            };
            let mode = ModeKey {
                width,
                height,
                rate,
            };
            match kind {
                "accepted" => {
                    memory.accepted.insert(mode);
                }
                "unusable" => {
                    memory.unusable.insert(mode);
                }
                "unanswered" if count > 0 => {
                    memory
                        .unanswered
                        .insert(mode, count.min(UNANSWERED_LIMIT - 1));
                }
                _ => {}
            }
        }
        Some(memory)
    }
}

/// An identity on one line.
fn clean(identity: &str) -> String {
    identity.replace(['\n', '\r'], " ")
}
