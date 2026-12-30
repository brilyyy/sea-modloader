//! The byte signatures of the game functions Sea hooks or calls, and where each must be.

use memchr::memmem;

/// The first bytes of one function, at its place in the known build.
pub struct Signature {
    pub name: &'static str,
    pub rva: usize,
    prefix: &'static [u8],
    // Some signatures mask one four-byte displacement.
    suffix: Option<&'static [u8]>,
}

impl Signature {
    pub fn len(&self) -> usize {
        self.prefix.len() + self.suffix.map_or(0, |s| 4 + s.len())
    }

    pub fn matches(&self, bytes: &[u8]) -> impl Iterator<Item = usize> {
        memmem::find_iter(bytes, self.prefix).filter(|&i| {
            self.suffix.is_none_or(|s| {
                let start = i + self.prefix.len() + 4;
                bytes.get(start..start + s.len()) == Some(s)
            })
        })
    }
}

// docs/INTERNALS.md.
pub const CPK: &[Signature] = &[
Signature { name: "cpk_find", rva: 0x015a2b44, prefix: b"\x40\x55\x53\x56\x57\x41\x54\x41\x56\x41\x57\x48\x8d\x6c\x24\xe9\x48\x81\xec\xa0\x00\x00\x00\x48\x8b\x05", suffix: Some(b"\x48\x33\xc4") },
Signature { name: "cpk_query", rva: 0x015a2894, prefix: b"\x48\x89\x5c\x24\x08\x48\x89\x6c\x24\x10\x48\x89\x74\x24\x18\x57\x48\x83\xec\x40\x49\x8b\xf9\x49\x8b\xd8\x48\x8b\xf2\x48\x8b\xe9", suffix: None },
Signature { name: "cpk_tryBinding", rva: 0x015a4b60, prefix: b"\x48\x89\x5c\x24\x18\x55\x56\x57\x41\x54\x41\x55\x41\x56\x41\x57\x48\x8d\xac\x24\x40\xfe\xff\xff\x48\x81\xec\xc0\x02\x00\x00", suffix: None },
Signature { name: "cpk_lookup", rva: 0x015ab7bc, prefix: b"\x48\x89\x5c\x24\x08\x48\x89\x74\x24\x10\x57\x48\x83\xec\x60\x49\x8b\xf0\x48\x8b\xda\x48\x8b\xf9\xe8", suffix: Some(b"\x85\xc0") },
Signature { name: "cpk_open", rva: 0x015ad32c, prefix: b"\x48\x8b\xc4\x48\x89\x58\x10\x48\x89\x68\x18\x48\x89\x70\x20\x57\x41\x54\x41\x55\x41\x56\x41\x57\x48\x83\xec\x50\x4d\x8b\xe9", suffix: None },
Signature { name: "cpk_openNative", rva: 0x015ad7bc, prefix: b"\x40\x53\x55\x56\x57\x41\x54\x41\x56\x41\x57\x48\x81\xec\x70\x04\x00\x00\x48\x8b\x05", suffix: Some(b"\x48\x33\xc4") },
Signature { name: "cpk_seek", rva: 0x015ad95c, prefix: b"\x48\x89\x5c\x24\x08\x57\x48\x83\xec\x30\x48\x8b\xc2\x49\x8b\xd8\x48\xc1\xe8\x20\x4c\x8d\x44\x24\x20\x89\x44\x24\x20\xff\x15", suffix: Some(b"") },
Signature { name: "cpk_read", rva: 0x015ad5a4, prefix: b"\x48\x89\x5c\x24\x08\x48\x89\x74\x24\x10\x57\x48\x83\xec\x30\x48\x83\x61\x10\x00\x49\x8b\xf1\x48\x8b\x44\x24\x60", suffix: None },
Signature { name: "cpk_fileSize", rva: 0x015b0c84, prefix: b"\x48\x8b\x41\x08\x48\x89\x02\x33\xc0\xc3\xcc\xcc\x48\x89\x5c\x24\x08\x57", suffix: None },
Signature { name: "cpk_readMemory", rva: 0x015b0c90, prefix: b"\x48\x89\x5c\x24\x08\x57\x48\x83\xec\x20\x48\x83\x61\x10\x00\x4c\x8b\xd2\x48\x8b\x54\x24\x50\x4d\x8b\xd9", suffix: None },
Signature { name: "cpk_prepare", rva: 0x015a7f24, prefix: b"\x48\x8b\xc4\x48\x89\x58\x08\x48\x89\x70\x10\x4c\x89\x60\x18\x4c\x89\x68\x20\x55\x41\x56\x41\x57\x48\x8d\x68\xa9\x48\x81\xec\x90\x00\x00\x00", suffix: None },
Signature { name: "cpk_load", rva: 0x015a7bb0, prefix: b"\x48\x89\x5c\x24\x10\x4c\x89\x4c\x24\x20\x55\x56\x57\x41\x54\x41\x55\x41\x56\x41\x57\x48\x81\xec\x80\x00\x00\x00\x48\x8d\x71\x1c", suffix: None },
];

// docs/INTERNALS.md. Checked only when the hooks are installed.
pub const MATCH: &[Signature] = &[
    Signature { name: "copy_team", rva: 0x00b158d0, prefix: b"\x48\x89\x5c\x24\x08\x48\x89\x6c\x24\x10\x48\x89\x74\x24\x18\x48\x89\x7c\x24\x20\x41\x56\x48\x83\xec\x20\x48\x8b\xfa\x48\x8b\xd9\x48\x3b\xca\x74\x18\x8b\x02\x33\x01\x25\xff\x3f\x00\x00\x31\x01\x8b\x01\x33\x02\x25\xff\x3f\x00\x00\x33\x02\x89\x01", suffix: None },
    Signature { name: "copy_stadium_settings", rva: 0x014c07b0, prefix: b"\x8b\x02\x4c\x8d\x4a\x10\x89\x01\x4c\x8d\x41\x10\x8b\x42\x04\x89\x41\x04\x8b\x42\x08\x89\x41\x08\x8b\x42\x0c\x89\x41\x0c\x4d\x3b\xc1\x74\x1f\x41\x8b\x01\x41\x33\x00\x25\xff\x3f\x00\x00\x41\x31\x00\x41\x8b\x01\x41\x33\x00\x25\xff\x3f\x00\x00\x41\x33\x01\x41\x89\x00\x8b\x42\x14\x89\x41\x14\x8b\x42\x18\x89\x41\x18\x8b\x42\x1c\x89\x41\x1c\x8b\x42\x20\x89\x41\x20\x8b\x42\x24\x89\x41\x24\x8b\x42\x28\x89\x41\x28\x8b\x42\x2c\x89\x41\x2c\x8b\x42\x30\x89\x41\x30\x8b\x42\x34\x89\x41\x34\x8b\x42\x38\x89\x41\x38\x8b\x42\x3c\x89\x41\x3c\x8b\x42\x40\x89\x41\x40\x8b\x42\x44\x89\x41\x44\x8b\x42\x48\x89\x41\x48\x8b\x42\x4c\x89\x41\x4c\x8b\x42\x50\x89\x41\x50\x8b\x42\x54\x89\x41\x54\x8b\x42\x58\x89\x41\x58\x8b\x42\x5c\x89\x41\x5c\x8b\x42\x60\x89\x41\x60\x8b\x42\x64\x89\x41\x64\x8b\x42\x68\x89\x41\x68\x0f\xb6\x42\x6c\x88\x41\x6c\x0f\xb6\x42\x6d\x88\x41\x6d\x0f\xb6\x42\x6e\x88\x41\x6e\x8b\x42\x70\x89\x41\x70", suffix: None },
    Signature { name: "reset_match", rva: 0x014c1450, prefix: b"\x48\x89\x4c\x24\x08\x53\x55\x56\x57\x41\x54\x41\x55\x41\x56\x41\x57\x48\x83\xec\x38\x33\xd2\x41\xb8\xa8\x99\x00\x00\x48\x8b\xd9", suffix: None },
];

// Title update tests the accepted flag before polling input again.
pub const TITLE_UPDATE: Signature = Signature {
    name: "title_update",
    rva: 0x00a9a8f0,
    prefix: b"\x48\x89\x5c\x24\x10\x56\x48\x83\xec\x20\x83\xb9\x9c\x00\x00\x00\x01\x8b\xf2\x48\x8b\xd9\x74\x55",
    suffix: None,
};

// InplayCamera::update; its .pdata entry is chained.
pub const CAMERA: Signature = Signature { name: "camera_update", rva: 0x0087f280, prefix: b"\x40\x55\x41\x57\x48\x83\xec\x38\x48\x89\x74\x24\x58\x48\x8b\xe9\x4c\x89\x64\x24\x30\x48\x81\xc1\x30\x01\x00\x00\x4c\x89\x6c\x24\x28\x4c\x8b\xfa\x4c\x89\x74\x24\x20", suffix: None };

// The masked bytes are the displacement of the stack probe call.
pub const KIT_LOAD: Signature = Signature { name: "load_match", rva: 0x01fe20a0, prefix: b"\x40\x55\x41\x54\x41\x55\x41\x56\x41\x57\x48\x8d\xac\x24\x30\xc4\xff\xff\xb8\xd0\x3c\x00\x00\xe8", suffix: Some(b"\x48\x2b\xe0\x48\xc7\x45\xb0\xfe\xff\xff\xff") };

// The functions of `ctx.game.uniform` and of the log-only probe. The masked bytes of
// `armband_name` are the address of the stack cookie, of `demo_init` the target of a call.
pub const BADGE_IDS: Signature = Signature { name: "badge_ids", rva: 0x01ea1bf0, prefix: b"\x89\x4c\x24\x08\x55\x56\x57\x41\x54\x41\x55\x41\x56\x41\x57\x48\x81\xec\xd0\x06\x00\x00\x48\xc7\x44\x24\x28\xfe\xff\xff\xff\x48\x89\x9c\x24\x18\x07\x00\x00", suffix: None };
pub const ARMBAND_NAME: Signature = Signature { name: "armband_name", rva: 0x01ea1f50, prefix: b"\x40\x55\x56\x57\x41\x56\x41\x57\x48\x8b\xec\x48\x83\xec\x70\x48\xc7\x45\xc0\xfe\xff\xff\xff\x48\x89\x9c\x24\xa8\x00\x00\x00\x48\x8b\x05", suffix: Some(b"") };
pub const DEMO_INIT: Signature = Signature { name: "demo_init", rva: 0x01f5a8b0, prefix: b"\x48\x89\x5c\x24\x08\x57\x48\x83\xec\x20\x48\x8b\x01\x48\x8b\xf9\xff\x90\xc8\x00\x00\x00\x8b\x5f\x38\xe8", suffix: Some(b"") };

// `ctx.game.video`. The first two are hooked, the others only called. The
// masked bytes are a displacement or a call target.
pub const MOVIE_DECIDE: Signature = Signature { name: "movie_decide", rva: 0x012eb2f0, prefix: b"\x48\x8b\xc4\x55\x57\x41\x54\x41\x56\x41\x57\x48\x8b\xec\x48\x83\xec\x70\x48\xc7\x45\xc0\xfe\xff\xff\xff\x48\x89\x58\x08\x48\x89\x70\x18\x48\x8b\x05", suffix: Some(b"\x48\x33\xc4\x48\x89\x45\xf0\x48\x8b\xfa\x48\x8b\xd9\x48\x89\x55\xc8") };
pub const MOVIE_FACTORY: Signature = Signature { name: "movie_factory", rva: 0x00a984b0, prefix: b"\x48\x89\x5c\x24\x08\x57\x48\x83\xec\x30\x48\x8b\xfa\x48\x8b\xd9\xe8", suffix: Some(b"\x48\x83\x7b\x18\x10\x72\x03\x48\x8b\x1b\x44\x0f\xb6\x07\x41\xb1\x01\x8b\x88\xc0\xd5\x01\x00\x48\x8b\xd3\xc6\x44\x24\x20\x00") };
pub const OWN_MATCH: Signature = Signature { name: "own_match", rva: 0x0151c470, prefix: b"\x40\x55\x57\x41\x56\x48\x83\xec\x30\xe8", suffix: Some(b"\x48\x8b\x68\x48\x48\x8d\xbd\xa8\x38\x60\x01\x48\x8b\xcf\xe8\x3f\xcb\xfa\xff\x44\x8b\xf0\x3d\xff\xff\x00\x00\x75") };
pub const CURRENT_FIXTURE: Signature = Signature { name: "current_fixture", rva: 0x014c8fd0, prefix: b"\x40\x57\x41\x56\x48\x83\xec\x28\x48\x8b\xf9\xe8", suffix: Some(b"\x4c\x8b\x70\x48\x0f\xb7\x87\x74\xf1\x03\x00\x3d\x6d\x01\x00\x00\x73\x0a\x48\x69\xc8\xc4\x02\x00\x00\x48\x03\xf9") };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_trampoline() {
        let sig = CPK.iter().find(|s| s.name == "cpk_prepare").unwrap();
        let code = crate::patch::relocate::trampoline(sig.prefix, sig.rva, 0x10000).unwrap();
        assert_eq!(&code[..15], &sig.prefix[..15]);
        assert_eq!(&code[15..], crate::patch::relocate::jump(sig.rva + 15));
    }

    #[test]
    fn masked_match() {
        let sig = &CPK[0];
        let mut data = sig.prefix.to_vec();
        data.extend([1, 2, 3, 4]);
        data.extend(sig.suffix.unwrap());
        assert_eq!(data.len(), sig.len());
        assert_eq!(
            sig.matches(&data.repeat(2)).collect::<Vec<_>>(),
            [0, sig.len()]
        );
        data.pop();
        assert_eq!(sig.matches(&data).count(), 0);
    }

    #[test]
    #[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
    fn verify_match_file() {
        let bytes = std::fs::read(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
        assert_eq!(MATCH.len(), 3);
        for sig in MATCH {
            let offset = sig.rva - 0xa00;
            assert_eq!(
                sig.matches(&bytes).collect::<Vec<_>>(),
                [offset],
                "{}",
                sig.name
            );
            let code = crate::patch::relocate::trampoline(
                &bytes[offset..offset + sig.len()],
                sig.rva,
                0x10000,
            )
            .unwrap();
            assert_eq!(&code[15..], crate::patch::relocate::jump(sig.rva + 15));
        }
    }

    #[test]
    #[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
    fn verify_optional_file() {
        let bytes = std::fs::read(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
        // The third number is where the trampoline resumes.
        for (sig, resume) in [
            (&TITLE_UPDATE, 17),
            (&CAMERA, 16),
            (&KIT_LOAD, 18),
            (&BADGE_IDS, 15),
            (&ARMBAND_NAME, 15),
            (&DEMO_INIT, 16),
            (&MOVIE_DECIDE, 14),
            (&MOVIE_FACTORY, 16),
        ] {
            let offset = sig.rva - 0xa00;
            assert_eq!(
                sig.matches(&bytes).collect::<Vec<_>>(),
                [offset],
                "{}",
                sig.name
            );
            let code = crate::patch::relocate::trampoline(
                &bytes[offset..offset + sig.len()],
                sig.rva,
                0x10000,
            )
            .unwrap();
            // The same instructions, then the jump back. The encoder drops the redundant REX of
            // `40 55`, so the bytes differ.
            let decode = |bytes: &[u8]| {
                use iced_x86::{Decoder, DecoderOptions};
                Decoder::new(64, bytes, DecoderOptions::NONE)
                    .into_iter()
                    .collect::<Vec<_>>()
            };
            let (moved, back) = code.split_at(code.len() - crate::patch::relocate::PATCH);
            assert_eq!(decode(moved), decode(&bytes[offset..offset + resume]));
            assert_eq!(back, crate::patch::relocate::jump(sig.rva + resume));
        }
    }

    #[test]
    #[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
    fn verify_called_file() {
        let bytes = std::fs::read(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
        for sig in [&OWN_MATCH, &CURRENT_FIXTURE] {
            let hits: Vec<_> = sig.matches(&bytes).collect();
            assert_eq!(hits, [sig.rva - 0xa00], "{}", sig.name);
        }
    }

    #[test]
    #[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
    fn verify_file() {
        let bytes = std::fs::read(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
        assert_eq!(CPK.len(), 12);
        for sig in CPK {
            assert_eq!(
                sig.matches(&bytes).collect::<Vec<_>>(),
                [sig.rva - 0xa00],
                "{}",
                sig.name
            );
        }
    }
}
