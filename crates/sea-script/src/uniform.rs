//! `ctx.game.uniform`: what each mod asks for, and the one word the game's uniform hooks read.

use crate::vm::Vm;
use mlua::{Table, Value};

/// The highest badge id: the respect badge. 0 is none.
const MAX_ID: i64 = 100;

/// Sleeve badge ids and the UEFA armband. `None` leaves the game's choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uniform {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub uefa_armband: Option<bool>,
}

// One word, so the game reads a consistent set without a lock. Each field is its value plus one,
// 0 for unset: left in bits 0..8, right in 8..16, the armband in 16..18.

/// Per key, the first mod that sets it wins.
pub(crate) fn pack(mods: impl Iterator<Item = Uniform>) -> u32 {
    let mut first = Uniform::default();
    for uniform in mods {
        first.left = first.left.or(uniform.left);
        first.right = first.right.or(uniform.right);
        first.uefa_armband = first.uefa_armband.or(uniform.uefa_armband);
    }
    let field = |value: Option<u8>| value.map_or(0, |v| u32::from(v) + 1);
    field(first.left) | field(first.right) << 8 | field(first.uefa_armband.map(u8::from)) << 16
}

pub(crate) fn unpack(word: u32) -> Uniform {
    let field = |shift: u32| ((word >> shift) as u8).checked_sub(1);
    Uniform {
        left: field(0),
        right: field(8),
        uefa_armband: field(16).map(|v| v != 0),
    }
}

fn error(message: String) -> mlua::Error {
    mlua::Error::runtime(format!("game.uniform: {message}"))
}

pub(crate) fn parse(values: &Table) -> mlua::Result<Uniform> {
    let mut uniform = Uniform::default();
    for pair in values.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let key = match &key {
            Value::String(key) => key.to_string_lossy(),
            other => other.type_name().into(),
        };
        let id = || {
            let id = match value {
                Value::Integer(n) => Some(n as f64),
                Value::Number(n) => Some(n),
                _ => None,
            };
            // Also refuses NaN.
            id.filter(|n| n.fract() == 0.0 && (0.0..=MAX_ID as f64).contains(n))
                .map(|n| Some(n as u8))
                .ok_or_else(|| error(format!("{key} must be a whole number from 0 to {MAX_ID}")))
        };
        match key.as_str() {
            "left" => uniform.left = id()?,
            "right" => uniform.right = id()?,
            "uefa_armband" => match value {
                Value::Boolean(on) => uniform.uefa_armband = Some(on),
                _ => return Err(error(format!("{key} must be true or false"))),
            },
            _ => return Err(error(format!("unknown key {key:?}"))),
        }
    }
    Ok(uniform)
}

impl Vm {
    /// Adds `ctx.game.uniform`.
    pub(crate) fn uniform_call(&self, game: &Table) -> mlua::Result<()> {
        let uniform = self.uniform.clone();
        let dirty = self.dirty.clone();
        game.set(
            "uniform",
            self.lua.create_function(move |_, values: Option<Table>| {
                // Checked whole before anything changes.
                let next = values.as_ref().map(parse).transpose()?.unwrap_or_default();
                if uniform.replace(next) != next {
                    dirty.set(true);
                }
                Ok(())
            })?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(left: Option<u8>, right: Option<u8>, uefa_armband: Option<bool>) -> Uniform {
        Uniform {
            left,
            right,
            uefa_armband,
        }
    }

    #[test]
    fn pack_and_unpack() {
        assert_eq!(pack([Uniform::default()].into_iter()), 0);
        assert_eq!(unpack(0), Uniform::default());
        for one in [
            set(Some(0), None, None),
            set(None, Some(100), None),
            set(None, None, Some(false)),
            set(Some(100), Some(0), Some(true)),
        ] {
            assert_eq!(unpack(pack([one].into_iter())), one);
        }
    }

    #[test]
    fn first_mod_per_key() {
        let mods = [
            set(Some(0), None, None),
            set(Some(5), Some(6), Some(false)),
            set(None, Some(7), Some(true)),
        ];
        assert_eq!(
            unpack(pack(mods.into_iter())),
            set(Some(0), Some(6), Some(false))
        );
    }
}
