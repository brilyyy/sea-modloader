//! The machine code of a hook: the jump written over a function, and the trampoline.

use iced_x86::{Decoder, DecoderOptions, Encoder, FlowControl};

/// The length of [`jump`]: what a hook overwrites at least.
pub const PATCH: usize = 14;

/// `jmp [rip+0]` followed by the destination, preserving every register.
pub fn jump(to: usize) -> [u8; PATCH] {
    let mut bytes = [0; PATCH];
    bytes[..2].copy_from_slice(&[0xff, 0x25]);
    bytes[6..].copy_from_slice(&to.to_le_bytes());
    bytes
}

/// The instructions of `bytes` (at `site`) that a jump overwrites, re-encoded to run at `dest`,
/// then a jump back. Refuses branches and returns.
pub fn trampoline(bytes: &[u8], site: usize, dest: usize) -> Result<Vec<u8>, &'static str> {
    let mut decoder = Decoder::with_ip(64, bytes, site as u64, DecoderOptions::NONE);
    let mut encoder = Encoder::new(64);
    let mut ip = dest as u64;
    while decoder.position() < PATCH {
        let inst = decoder.decode();
        if inst.is_invalid() || inst.flow_control() != FlowControl::Next {
            return Err("unsupported prologue");
        }
        ip += encoder
            .encode(&inst, ip)
            .map_err(|_| "relocation out of range")? as u64;
    }
    let mut code = encoder.take_buffer();
    code.extend(jump(site + decoder.position()));
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_rip_target_and_resumes_at_instruction_boundary() {
        let mut bytes = [0x90; 16];
        bytes[9..].copy_from_slice(&[0x48, 0x8b, 0x05, 4, 0, 0, 0]);
        let code = trampoline(&bytes, 0x1000, 0x2000).unwrap();
        let mut decoder = Decoder::with_ip(64, &code[9..], 0x2009, 0);
        assert_eq!(decoder.decode().ip_rel_memory_address(), 0x1014);
        assert_eq!(&code[16..], jump(0x1010));
        assert!(trampoline(&bytes[..13], 0x1000, 0x2000).is_err());
        bytes[0] = 0xc3;
        assert!(trampoline(&bytes, 0x1000, 0x2000).is_err());
    }
}
