//! The standard keys of an overlay page. Which physical key gives each one is the player's choice
//! in `[sea.overlay] remap` of `sea.toml`.

/// A way to move on a page. Keys of your own are bound with [`Host::bind`](crate::Host::bind).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    /// Turns the marked line off, or takes a value away.
    Off,
    /// Turns the marked line on.
    On,
}

impl Nav {
    pub const ALL: [Self; 8] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::PageUp,
        Self::PageDown,
        Self::Off,
        Self::On,
    ];

    /// The name it has in [`Event::Key`](crate::Event::Key) and [`Host::bind`](crate::Host::bind).
    pub fn key(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Off => "Minus",
            Self::On => "Home",
        }
    }

    pub fn from_key(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|nav| nav.key() == name)
    }
}
