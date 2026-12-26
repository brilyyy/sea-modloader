//! What `ctx.game.camera` does to the camera record InplayCamera::update fills (CAMERA.md).
#![forbid(unsafe_code)]

/// Up to the field of view: target at 0, position at 0xc, field of view in radians at 0x30.
pub const FRAME: usize = 0x34;
const TARGET: usize = 0;
const POSITION: usize = 0xc;
const FOV: usize = 0x30;

fn get(frame: &[u8; FRAME], at: usize) -> f32 {
    f32::from_le_bytes(frame[at..at + 4].try_into().unwrap())
}

/// `None` leaves the game's frame: a value that is not finite, or nothing to change.
pub fn adjust(frame: &[u8; FRAME], [distance, height, fov]: [f32; 3]) -> Option<[u8; FRAME]> {
    let mut next = *frame;
    let mut put = |at: usize, value: f32| {
        next[at..at + 4].copy_from_slice(&value.to_le_bytes());
        value.is_finite()
    };
    let mut finite = [distance, height, fov].iter().all(|f| f.is_finite());
    if distance != 1.0 || height != 1.0 {
        for (axis, factor) in [distance, distance * height, distance]
            .into_iter()
            .enumerate()
        {
            let target = get(frame, TARGET + axis * 4);
            let position = get(frame, POSITION + axis * 4);
            finite &= target.is_finite() && position.is_finite();
            finite &= put(POSITION + axis * 4, target + (position - target) * factor);
        }
    }
    if fov != 1.0 {
        let old = get(frame, FOV);
        finite &= old.is_finite();
        finite &= put(
            FOV,
            (old * fov).clamp(5f32.to_radians(), 100f32.to_radians()),
        );
    }
    (finite && next != *frame).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(target: [f32; 3], position: [f32; 3], fov: f32) -> [u8; FRAME] {
        let mut frame = [0xaa; FRAME];
        for (at, values) in [(TARGET, target), (POSITION, position)] {
            for (i, value) in values.into_iter().enumerate() {
                frame[at + i * 4..at + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        frame[FOV..].copy_from_slice(&fov.to_le_bytes());
        frame
    }

    #[test]
    fn factors() {
        let game = frame([10.0, 1.0, 2.0], [14.0, 21.0, 52.0], 0.3);
        assert_eq!(adjust(&game, [1.0; 3]), None);
        assert_eq!(
            adjust(&game, [1.5, 1.0, 1.0]),
            Some(frame([10.0, 1.0, 2.0], [16.0, 31.0, 77.0], 0.3))
        );
        assert_eq!(
            adjust(&game, [1.0, 0.5, 1.0]),
            Some(frame([10.0, 1.0, 2.0], [14.0, 11.0, 52.0], 0.3))
        );
        assert_eq!(
            adjust(&game, [2.0, 2.0, 2.0]),
            Some(frame([10.0, 1.0, 2.0], [18.0, 81.0, 102.0], 0.6))
        );
    }

    #[test]
    fn limits() {
        let wide = frame([0.0; 3], [1.0; 3], 1.5);
        let narrow = frame([0.0; 3], [1.0; 3], 0.1);
        let fov = |f: Option<[u8; FRAME]>| get(&f.unwrap(), FOV);
        assert_eq!(fov(adjust(&wide, [1.0, 1.0, 2.0])), 100f32.to_radians());
        assert_eq!(fov(adjust(&narrow, [1.0, 1.0, 0.5])), 5f32.to_radians());
        for bad in [f32::NAN, f32::INFINITY] {
            let factors = [1.5, 1.0, 2.0];
            assert_eq!(
                adjust(&frame([bad, 0.0, 0.0], [1.0; 3], 0.3), factors),
                None
            );
            assert_eq!(
                adjust(&frame([0.0; 3], [1.0, bad, 1.0], 0.3), factors),
                None
            );
            assert_eq!(adjust(&frame([0.0; 3], [1.0; 3], bad), factors), None);
            assert_eq!(adjust(&wide, [bad, 1.0, 1.0]), None);
        }
        // A result that overflows.
        assert_eq!(
            adjust(&frame([0.0; 3], [f32::MAX; 3], 0.3), [2.0, 1.0, 1.0]),
            None
        );
    }
}
