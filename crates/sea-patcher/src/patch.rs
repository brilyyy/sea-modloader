//! The bytes `sea-patcher` writes into the exe: a jump at one site of the startup path, and in an
//! unused cave the code it jumps to, which loads `sea\sea.dll` from the exe's folder once.
//! FL_2027 only; `docs/INTERNALS.md` explains the startup path and PE mapping.

/// Where the site and the cave are once the exe is mapped (RVA) and in the file (offset).
const SITE_RVA: i32 = 0x015d021e;
const SITE: usize = 0x015cf81e;
const CAVE_RVA: i32 = 0x1b95f120;
const CAVE: usize = 0x1b560f20;
/// The two instructions the jump replaces: `mov rcx,rbx` (3 bytes) and `mov [rbx+118h],eax`.
const ORIGINAL: [u8; 9] = [0x48, 0x8b, 0xcb, 0x89, 0x83, 0x18, 1, 0, 0];
/// Offset in the cave of the byte that is set once the code has run. The code must end before it.
const ONCE_FLAG: i32 = 0xaf;
/// The exe's import table slots.
const GET_MODULE_FILE_NAME_W: i32 = 0x1b960b48;
const LOAD_LIBRARY_W: i32 = 0x1b960c90;

/// Appends an instruction whose operand is `target`, relative to the next instruction.
fn relative(code: &mut Vec<u8>, op: &[u8], target: i32) {
    code.extend(op);
    let next = CAVE_RVA + code.len() as i32 + 4;
    code.extend((target - next).to_le_bytes());
}

/// The code in the cave. A short jump is emitted with a zero distance, its end is remembered,
/// and the distance is filled in when the target is reached.
fn stub() -> Vec<u8> {
    let mut c = Vec::new();
    // Aligned after push rbx; save the thread ID before clobbering eax.
    c.extend(&ORIGINAL[3..]); // mov [rbx+118h],eax
    c.extend([0xb0, 1]); // mov al,1
    relative(&mut c, &[0x86, 0x05], CAVE_RVA + ONCE_FLAG); // xchg [once],al
    c.extend([0x84, 0xc0, 0x75, 0]); // test al,al; jnz resume
    let once = c.len();
    c.extend([0x48, 0x81, 0xec, 0x40, 8, 0, 0]); // sub rsp,840h (shadow + path + suffix)
    c.extend([0x31, 0xc9]); // xor ecx,ecx (main module)
    c.extend([0x48, 0x8d, 0x54, 0x24, 0x20]); // lea rdx,[rsp+20h]
    c.extend([0x41, 0xb8, 0, 4, 0, 0]); // mov r8d,1024
    relative(&mut c, &[0xff, 0x15], GET_MODULE_FILE_NAME_W);
    c.extend([0x3d, 0, 4, 0, 0, 0x73, 0]); // cmp eax,1024; jae cleanup
    let truncated = c.len();
    c.extend([0x48, 0x8d, 0x4c, 0x24, 0x20]); // lea rcx,[rsp+20h]
    let scan = c.len();
    c.extend([0xff, 0xc8, 0x78, 0]); // dec eax; js cleanup (empty or no separator)
    let empty = c.len();
    c.extend([0x66, 0x83, 0x3c, 0x41, b'\\']); // cmp word [rcx+rax*2],92
    c.extend([0x75, (scan as i8 - c.len() as i8 - 2) as u8]); // jne scan
    c.extend([0x48, 0x8d, 0x54, 0x41, 2]); // lea rdx,[rcx+rax*2+2]
    for (i, pair) in b"sea\\sea.dll\0".as_chunks::<2>().0.iter().enumerate() {
        c.extend([0xc7, 0x42, (4 * i) as u8]); // mov dword [rdx+offset],UTF-16 pair
        c.extend([pair[0], 0, pair[1], 0]);
    }
    relative(&mut c, &[0xff, 0x15], LOAD_LIBRARY_W);
    // cleanup:
    for branch in [truncated, empty] {
        c[branch - 1] = (c.len() - branch) as u8;
    }
    c.extend([0x48, 0x81, 0xc4, 0x40, 8, 0, 0]); // add rsp,840h
    // resume:
    c[once - 1] = i8::try_from(c.len() - once).unwrap() as u8;
    c.extend(&ORIGINAL[..3]); // mov rcx,rbx
    relative(&mut c, &[0xe9], SITE_RVA + ORIGINAL.len() as i32); // jmp back to the call
    assert!(c.len() <= ONCE_FLAG as usize);
    c
}

/// Writes the patch into the exe's bytes, or puts the original bytes back.
pub fn apply(image: &mut [u8], install: bool) {
    let site = &mut image[SITE..SITE + ORIGINAL.len()];
    if install {
        // jmp cave, then nop up to the end of the replaced instructions.
        site[0] = 0xe9;
        site[1..5].copy_from_slice(&(CAVE_RVA - SITE_RVA - 5).to_le_bytes());
        site[5..].fill(0x90);
    } else {
        site.copy_from_slice(&ORIGINAL);
    }
    let code = stub();
    let cave = &mut image[CAVE..CAVE + code.len()];
    if install {
        cave.copy_from_slice(&code);
    } else {
        cave.fill(0);
    }
}
