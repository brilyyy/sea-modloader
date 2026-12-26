//! Logs access violations, so that a crash of the game leaves a trace in `sea.log`: registers, what
//! they point to and the return addresses on the stack. It handles nothing: the game or Windows
//! goes on as without Sea. The game may recover from some, so a line alone is not a crash.
//! Also compiled into `examples/crash.rs`.

use crate::{last_error, patch::memory};
use std::{
    fs::File,
    io::{self, Write},
    sync::{
        OnceLock,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::EXCEPTION_ACCESS_VIOLATION,
    System::{
        Diagnostics::Debug::{AddVectoredExceptionHandler, CONTEXT, EXCEPTION_POINTERS},
        Threading::GetCurrentThreadId,
    },
};

const CONTINUE_SEARCH: i32 = 0;
/// Reports per session.
const LIMIT: u32 = 32;
const STACK_WORDS: usize = 512;
const STACK_HITS: usize = 48;

static STATE: OnceLock<State> = OnceLock::new();
static REPORTS: AtomicU32 = AtomicU32::new(0);
/// Where the last one was: one that repeats is logged once.
static LAST: AtomicUsize = AtomicUsize::new(0);

struct State {
    /// The game's image.
    base: usize,
    end: usize,
    log: File,
}

pub fn install(log: &File) -> io::Result<()> {
    let (base, end) = memory::image()?;
    let log = log.try_clone()?;
    STATE
        .set(State { base, end, log })
        .map_err(|_| io::Error::other("crash log already installed"))?;
    // SAFETY: the handler has the right signature and lives as long as the process.
    if unsafe { AddVectoredExceptionHandler(0, Some(handler)) }.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows passes valid records for the duration of the call.
    let (record, context) = unsafe { (&*(*info).ExceptionRecord, &*(*info).ContextRecord) };
    let at = record.ExceptionAddress as usize;
    if record.ExceptionCode == EXCEPTION_ACCESS_VIOLATION
        && LAST.swap(at, Ordering::Relaxed) != at
        && REPORTS.fetch_add(1, Ordering::Relaxed) < LIMIT
        && let Some(state) = STATE.get()
    {
        let [kind, address, ..] = record.ExceptionInformation;
        last_error::preserve(|| {
            // No allocation: the crash may have come from a broken heap or while it is locked.
            let mut buf = [0; 8192];
            let mut out = &mut buf[..];
            // An error means that the buffer is full: what fits is logged.
            let _ = report(&mut out, state, at, kind, address, context);
            let left = out.len();
            let used = buf.len() - left;
            let _ = (&state.log).write_all(&buf[..used]);
            let _ = (&state.log).write_all(b"\n");
        });
    }
    CONTINUE_SEARCH
}

fn report(
    out: &mut &mut [u8],
    state: &State,
    at: usize,
    kind: usize,
    address: usize,
    c: &CONTEXT,
) -> io::Result<()> {
    let kind = match kind {
        0 => "read",
        1 => "write",
        _ => "execute",
    };
    // SAFETY: no preconditions.
    let tid = unsafe { GetCurrentThreadId() };
    write!(out, "access violation: {kind} {address:#x} at ")?;
    place(out, state, at)?;
    write!(out, " tid={tid}")?;
    for (name, value) in [
        ("rax", c.Rax),
        ("rbx", c.Rbx),
        ("rcx", c.Rcx),
        ("rdx", c.Rdx),
        ("rsi", c.Rsi),
        ("rdi", c.Rdi),
        ("rbp", c.Rbp),
        ("rsp", c.Rsp),
        ("r8", c.R8),
        ("r9", c.R9),
        ("r10", c.R10),
        ("r11", c.R11),
        ("r12", c.R12),
        ("r13", c.R13),
        ("r14", c.R14),
        ("r15", c.R15),
    ] {
        write!(out, "\n  {name}={value:#x}")?;
        let mut bytes = [0; 64];
        if memory::read(value as usize, &mut bytes).is_ok() {
            write!(out, " ->")?;
            for word in bytes.as_chunks().0 {
                write!(out, " {:x}", u64::from_le_bytes(*word))?;
            }
        }
    }
    write!(out, "\n  stack:")?;
    let mut hits = 0;
    for i in 0..STACK_WORDS {
        let Ok(word) = memory::word((c.Rsp as usize).wrapping_add(i * 8)) else {
            break;
        };
        if (state.base..state.end).contains(&word) {
            write!(out, " +{:x}:", i * 8)?;
            place(out, state, word)?;
            hits += 1;
            if hits == STACK_HITS {
                break;
            }
        }
    }
    Ok(())
}

/// An address in the image as `exe+rva`.
fn place(out: &mut &mut [u8], state: &State, address: usize) -> io::Result<()> {
    if (state.base..state.end).contains(&address) {
        write!(out, "exe+{:x}", address - state.base)
    } else {
        write!(out, "{address:#x}")
    }
}
