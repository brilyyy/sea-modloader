//! DXBC uses MD5 rounds with a different last block.

use std::sync::LazyLock;

fn round(state: &mut [u32; 4], block: &[u8; 64]) {
    static K: LazyLock<[u32; 64]> = LazyLock::new(|| {
        std::array::from_fn(|i| (((i + 1) as f64).sin().abs() * 4294967296.) as u32)
    });
    let shifts = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    let [mut a, mut b, mut c, mut d] = *state;
    for i in 0..64 {
        let (f, g) = match i {
            0..16 => ((b & c) | (!b & d), i),
            16..32 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            32..48 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), 7 * i % 16),
        };
        let word = u32::from_le_bytes(block.as_chunks::<4>().0[g]);
        let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(word);
        (a, b, c, d) = (
            d,
            b.wrapping_add(sum.rotate_left(shifts[i / 16][i % 4])),
            b,
            c,
        );
    }
    for (x, y) in state.iter_mut().zip([a, b, c, d]) {
        *x = x.wrapping_add(y);
    }
}

/// DXBC checksum of the bytes after the magic and checksum (offset 20).
pub fn checksum(data: &[u8]) -> [u8; 16] {
    let mut state = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    let (blocks, rest) = data.as_chunks();
    for block in blocks {
        round(&mut state, block);
    }
    let n = data.len() as u32;
    let mut last = [0; 64];
    let start = if rest.len() < 56 { 4 } else { 0 };
    last[start..start + rest.len()].copy_from_slice(rest);
    last[start + rest.len()] = 0x80;
    if start == 0 {
        round(&mut state, &last);
        last.fill(0);
    }
    last[..4].copy_from_slice(&(n << 3).to_le_bytes());
    last[60..].copy_from_slice(&(n << 1 | 1).to_le_bytes());
    round(&mut state, &last);
    state
        .map(u32::to_le_bytes)
        .as_flattened()
        .try_into()
        .unwrap()
}
