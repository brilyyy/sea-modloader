//! Bytes of x64 code for [`Host::patch`](crate::Host::patch), [`Host::patch_call`](crate::Host::patch_call)
//! and [`Host::near`](crate::Host::near).

use crate::Error;

/// The four bytes that lead from the end of an instruction, `from_after`, to `to`.
pub fn rel32(from_after: usize, to: usize) -> Result<[u8; 4], Error> {
    let delta = to as isize - from_after as isize;
    let delta = i32::try_from(delta)
        .map_err(|_| Error(format!("{to:x} is out of reach of {from_after:x}")))?;
    Ok(delta.to_le_bytes())
}

/// `mov rax, imm64; jmp rax`: an absolute jump for a page within rel32 reach.
pub fn abs_jump(to: usize) -> [u8; 12] {
    let mut out = [0u8; 12];
    out[0] = 0x48;
    out[1] = 0xb8;
    out[2..10].copy_from_slice(&(to as u64).to_le_bytes());
    out[10] = 0xff;
    out[11] = 0xe0;
    out
}

/// `e9 rel32` plus NOPs to fill `len` bytes (at least 5).
pub fn jump_patch(site: usize, to: usize, len: usize) -> Result<Vec<u8>, Error> {
    if len < 5 {
        return Err(Error("jump patch shorter than five bytes".into()));
    }
    let mut out = vec![0x90; len];
    out[0] = 0xe9;
    out[1..5].copy_from_slice(&rel32(site + 5, to)?);
    Ok(out)
}

/// The target of a `call rel32` at `call_site`, from its five bytes.
pub fn call_target(call_site: usize, bytes: &[u8]) -> Option<usize> {
    (bytes.len() >= 5 && bytes[0] == 0xe8).then(|| {
        let rel = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
        call_site.wrapping_add(5).wrapping_add_signed(rel as isize)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_reach_and_stubs() {
        assert_eq!(rel32(0x1000, 0x1004).unwrap(), 4i32.to_le_bytes());
        assert!(rel32(0x1000, 0x2_0000_0000).is_err());
        assert_eq!(
            call_target(0x2000, &[0xe8, 0xfb, 0xff, 0xff, 0xff]),
            Some(0x2000)
        );
        assert_eq!(call_target(0x2000, &[0x90; 5]), None);
        let j = jump_patch(0x2000, 0x3000, 12).unwrap();
        assert_eq!(&j[..5], &[0xe9, 0xfb, 0x0f, 0x00, 0x00]);
        assert_eq!(&j[5..], &[0x90; 7]);
        let a = abs_jump(0x1_4000_1234);
        assert_eq!(&a[..2], &[0x48, 0xb8]);
        assert_eq!(&a[10..], &[0xff, 0xe0]);
    }
}
