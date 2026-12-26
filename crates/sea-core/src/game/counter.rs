//! The game hides counters such as the goals and the clock in obfuscated blocks.
#![forbid(unsafe_code)]

/// An obfuscated counter block: u64 hash, u32 seed, u32 index, u32 `copy[4]`. None if the hash is wrong.
pub fn decode(block: &[u8; 0x20]) -> Option<u32> {
    let word = |at: usize| u32::from_le_bytes(block[at..at + 4].try_into().unwrap());
    let hash = u64::from_le_bytes(block[..8].try_into().unwrap());
    let key = word(8).wrapping_mul(3);
    let mut out = word(16 + 4 * (word(12) as usize & 3)).to_le_bytes();
    for (i, byte) in (0..).zip(&mut out) {
        let k = (key.wrapping_add(4 * i) >> (8 * i)) as u8;
        *byte = byte.wrapping_add(k) ^ k.wrapping_mul(0x3f);
    }
    let fnv = out.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    (fnv == hash).then(|| u32::from_le_bytes(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(hex: &str) -> [u8; 0x20] {
        std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
    }

    // The game's own decoders (008c9190, 00a3c050) return these values in an emulator.
    const VECTORS: [(u32, &str); 5] = [
        (
            0,
            "f513ce9d7f76254d000000000000000000000000222222223333333344444444",
        ),
        (
            3,
            "86d003f4872220ed78563412010000001111111133ba06143333333344444444",
        ),
        (
            255,
            "7a66cc9164186169feffffff0200000011111111222222227fc2000044444444",
        ),
        (
            0x4561_0000,
            "938fb59c7f8ddb4befbeadde03000000111111112222222233333333a6884d85",
        ),
        (
            1,
            "6457984777ca2aad5555555507000000111111112222222233333333c1000000",
        ),
    ];

    #[test]
    fn decodes_and_rejects() {
        for (value, hex) in VECTORS {
            let good = block(hex);
            assert_eq!(decode(&good), Some(value), "{hex}");
            // Hash, seed, index (another copy) and the live copy.
            let copy = 16 + 4 * (good[12] as usize & 3);
            for at in [0, 7, 8, 12, copy, copy + 3] {
                let mut bad = good;
                bad[at] ^= 1;
                assert_eq!(decode(&bad), None, "{hex} byte {at}");
            }
        }
        assert_eq!(decode(&[0; 0x20]), None);
    }
}
