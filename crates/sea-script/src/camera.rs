//! `ctx.game.camera`: the factors of each mod, and the one word the game's camera hook reads.

use crate::vm::Vm;
use mlua::{Table, Value};

/// The keys of `ctx.game.camera`, in the order of the factors.
const KEYS: [&str; 3] = ["distance", "height", "fov"];
const MIN: f64 = 0.5;
const MAX: f64 = 2.0;

/// What one mod asks for.
pub(crate) type Camera = [Option<f32>; 3];

// Three factors in one word, so the game reads a consistent set without a lock: 21 bits each, in
// millionths, 0 for unset.
const BITS: u32 = 21;
const UNIT: f32 = 1e6;

/// Per factor, the first mod that sets it wins.
pub(crate) fn pack(mods: impl Iterator<Item = Camera>) -> u64 {
    let mut first = Camera::default();
    for camera in mods {
        for (to, from) in first.iter_mut().zip(camera) {
            *to = to.or(from);
        }
    }
    first.iter().enumerate().fold(0, |word, (at, factor)| {
        let factor = factor.map_or(0, |f| (f * UNIT).round() as u64);
        word | factor << (BITS * at as u32)
    })
}

/// `None` if no mod sets anything.
pub(crate) fn unpack(word: u64) -> Option<[f32; 3]> {
    (word != 0).then(|| {
        std::array::from_fn(
            |at| match (word >> (BITS * at as u32)) & ((1 << BITS) - 1) {
                0 => 1.0,
                millionths => millionths as f32 / UNIT,
            },
        )
    })
}

fn error(message: String) -> mlua::Error {
    mlua::Error::runtime(format!("game.camera: {message}"))
}

pub(crate) fn parse(values: &Table) -> mlua::Result<Camera> {
    let mut camera = Camera::default();
    for pair in values.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let key = match &key {
            Value::String(key) => key.to_string_lossy(),
            other => other.type_name().into(),
        };
        let at = KEYS.iter().position(|&known| known == key);
        let at = at.ok_or_else(|| error(format!("unknown key {key:?}")))?;
        let factor = match value {
            Value::Integer(n) => Some(n as f64),
            Value::Number(n) => Some(n),
            _ => None,
        };
        // Also refuses NaN.
        let factor = factor
            .filter(|f| (MIN..=MAX).contains(f))
            .ok_or_else(|| error(format!("{key} must be a number from {MIN} to {MAX}")))?;
        camera[at] = Some(factor as f32);
    }
    Ok(camera)
}

impl Vm {
    /// Adds `ctx.game.camera`.
    pub(crate) fn camera_call(&self, game: &Table) -> mlua::Result<()> {
        let camera = self.camera.clone();
        let dirty = self.dirty.clone();
        game.set(
            "camera",
            self.lua.create_function(move |_, values: Option<Table>| {
                // Checked whole before anything changes.
                let next = values.as_ref().map(parse).transpose()?.unwrap_or_default();
                if camera.replace(next) != next {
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

    #[test]
    fn first_mod_per_factor() {
        assert_eq!(unpack(pack([Camera::default()].into_iter())), None);
        let word = pack(
            [
                [Some(1.5), None, None],
                [Some(0.5), None, Some(2.0)],
                [None, Some(0.8), Some(0.5)],
            ]
            .into_iter(),
        );
        assert_eq!(unpack(word), Some([1.5, 0.8, 2.0]));
        assert_eq!(
            unpack(pack([[None, Some(0.5), None]].into_iter())),
            Some([1.0, 0.5, 1.0])
        );
    }
}
