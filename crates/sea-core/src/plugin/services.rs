//! The functions of the host record: what a plugin may ask Sea to do. Each checks that it is on
//! the plugin thread, and no panic leaves one.

use super::{Change, Context};
use crate::patch::{
    hook, memory, pattern,
    relocate::{PATCH, jump},
};
use sea_script::Placement;
use sea_sdk::{
    abi::{self, HostRecord, ImageRecord, SharedBlock, Str},
    env,
};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Mutex, PoisonError, atomic::AtomicPtr},
    thread,
};

/// The name of the known game build for plugins: the SHA-256 of its exe as SkillMod leaves it (the
/// game's own exe, `ef263e85...`, is the same build). The signatures that were verified before plugins
/// load are those of this build.
const BUILD: &str = "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9";

/// The record one plugin gets; `context` must live for ever.
pub fn host_record(context: &mut Context) -> HostRecord {
    HostRecord {
        size: size_of::<HostRecord>() as u32,
        version: abi::VERSION,
        ctx: std::ptr::from_mut(context).cast(),
        log,
        config: config_text,
        folder: folder_text,
        rewrite,
        mount,
        overlay,
        key,
        timer,
        build,
        find,
        read,
        write,
        hook: install_hook,
        served,
        page_open,
        image,
        emit,
        listen,
        expose,
        call,
        reply,
        sound,
        stop_sound,
        store_get,
        store_set,
        game,
        shared,
        typing,
        patch,
        near,
    }
}

/// The context if this is the plugin thread.
///
/// SAFETY: `ctx` is the one from the host record.
unsafe fn context<'a>(ctx: *mut c_void) -> Option<&'a Context> {
    let context = ctx.cast::<Context>();
    // SAFETY: leaked, so valid for ever. Only `thread`, which never changes, is read before the
    // thread is known to be the right one.
    unsafe { ((*context).thread == thread::current().id()).then(|| &*context) }
}

/// Runs a service that can fail. No panic leaves it.
///
/// SAFETY: `ctx` is the one from the host record and `error` is writable.
unsafe fn service(
    ctx: *mut c_void,
    error: *mut Str,
    run: impl FnOnce(&Context) -> Result<(), String>,
) -> u32 {
    // SAFETY: passed on.
    let Some(context) = (unsafe { context(ctx) }) else {
        // SAFETY: the caller's output.
        unsafe { error.write(Str::new("called from another thread")) };
        return abi::REFUSED;
    };
    let result = catch_unwind(AssertUnwindSafe(|| run(context)))
        .unwrap_or_else(|_| Err("Sea panicked".into()));
    match result {
        Ok(()) => abi::OK,
        Err(message) => {
            let mut last = context.error.borrow_mut();
            *last = message;
            // SAFETY: the caller's output; the text lives until the next failed call.
            unsafe { error.write(Str::new(&last)) };
            abi::REFUSED
        }
    }
}

/// A borrowed string, `None` for a null pointer.
///
/// SAFETY: as [`Str::get`].
unsafe fn optional<'a>(s: Str) -> Option<&'a str> {
    // SAFETY: the caller's contract.
    (!s.ptr.is_null()).then(|| unsafe { s.get() })
}

unsafe extern "C" fn log(ctx: *mut c_void, message: Str) {
    // SAFETY: the host record's context and a string borrowed for the call.
    if let Some(context) = unsafe { context(ctx) } {
        let message = unsafe { message.get() };
        let _ = catch_unwind(AssertUnwindSafe(|| context.native.log(message)));
    }
}

unsafe extern "C" fn config_text(ctx: *mut c_void) -> Str {
    // SAFETY: the host record's context.
    unsafe { context(ctx) }.map_or(Str::EMPTY, |c| Str::new(&c.config))
}

unsafe extern "C" fn folder_text(ctx: *mut c_void) -> Str {
    // SAFETY: the host record's context.
    unsafe { context(ctx) }.map_or(Str::EMPTY, |c| Str::new(&c.folder))
}

unsafe extern "C" fn build(_: *mut c_void) -> Str {
    Str::new(BUILD)
}

unsafe extern "C" fn rewrite(ctx: *mut c_void, source: Str, target: Str, error: *mut Str) -> u32 {
    // SAFETY: the SDK's arguments: the record's context, borrowed strings, a valid output.
    unsafe {
        service(ctx, error, |c| {
            c.native.rewrite(source.get(), optional(target))
        })
    }
}

unsafe extern "C" fn mount(ctx: *mut c_void, folder: Str, on: u32, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.mount(folder.get(), on != 0)) }
}

unsafe extern "C" fn overlay(ctx: *mut c_void, text: Str, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.text(optional(text))) }
}

unsafe extern "C" fn key(ctx: *mut c_void, name: Str, on: u32, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.key(name.get(), on != 0)) }
}

unsafe extern "C" fn timer(ctx: *mut c_void, seconds: f64, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe {
        service(ctx, error, |c| {
            c.native.timer((seconds != 0.0).then_some(seconds))
        })
    }
}

unsafe extern "C" fn served(ctx: *mut c_void, path: Str, file: *mut Str) -> u32 {
    // SAFETY: as above, and `file` is a writable output.
    unsafe {
        let Some(context) = context(ctx) else {
            return abi::REFUSED;
        };
        let found = catch_unwind(AssertUnwindSafe(|| context.native.served(path.get())));
        let Some(found) = found
            .ok()
            .flatten()
            .and_then(|path| path.into_os_string().into_string().ok())
        else {
            return abi::REFUSED;
        };
        // Kept where errors are: both live until the next call.
        let mut last = context.error.borrow_mut();
        *last = found;
        file.write(Str::new(&last));
        abi::OK
    }
}

unsafe extern "C" fn page_open(ctx: *mut c_void) -> u32 {
    // SAFETY: the host record's context.
    let Some(context) = (unsafe { context(ctx) }) else {
        return 0;
    };
    let open = catch_unwind(AssertUnwindSafe(|| context.native.page_open()));
    open.unwrap_or(false).into()
}

unsafe extern "C" fn typing(ctx: *mut c_void, on: u32) {
    // SAFETY: the host record's context.
    if let Some(context) = unsafe { context(ctx) } {
        let _ = catch_unwind(AssertUnwindSafe(|| context.native.typing(on != 0)));
    }
}

unsafe extern "C" fn image(
    ctx: *mut c_void,
    path: Str,
    options: *const ImageRecord,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above; `options` is null or a record as long as its size says.
    unsafe {
        service(ctx, error, |c| {
            let at = if options.is_null() {
                None
            } else {
                // The size comes first.
                if (options.cast::<u32>().read() as usize) < size_of::<ImageRecord>() {
                    return Err("the image record is too small".into());
                }
                let options = options.read();
                Some(Placement {
                    x: options.x,
                    y: options.y,
                    width: (options.flags & abi::IMAGE_WIDTH != 0).then_some(options.width),
                    page: options.flags & abi::IMAGE_PAGE != 0,
                    enable: options.flags & abi::IMAGE_DISABLE == 0,
                })
            };
            c.native.image(path.get(), at)
        })
    }
}

unsafe extern "C" fn emit(
    ctx: *mut c_void,
    name: Str,
    json: Str,
    keep: u32,
    error: *mut Str,
) -> u32 {
    // SAFETY: the SDK's arguments: the record's context, borrowed strings, a valid output.
    unsafe {
        service(ctx, error, |c| {
            c.native.emit(name.get(), json.get(), keep != 0)
        })
    }
}

unsafe extern "C" fn listen(ctx: *mut c_void, topic: Str, on: u32, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.listen(topic.get(), on != 0)) }
}

unsafe extern "C" fn expose(ctx: *mut c_void, name: Str, on: u32, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.expose(name.get(), on != 0)) }
}

unsafe extern "C" fn call(
    ctx: *mut c_void,
    to: Str,
    name: Str,
    json: Str,
    id: *mut u64,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above, and a valid id output.
    unsafe {
        service(ctx, error, |c| {
            id.write(c.native.call(to.get(), name.get(), json.get())?);
            Ok(())
        })
    }
}

unsafe extern "C" fn reply(
    ctx: *mut c_void,
    id: u64,
    failed: u32,
    text: Str,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above.
    unsafe {
        service(ctx, error, |c| {
            let text = text.get();
            let result = if failed == 0 { Ok(text) } else { Err(text) };
            c.native.reply(id, result)
        })
    }
}

unsafe extern "C" fn sound(
    ctx: *mut c_void,
    path: Str,
    volume: f64,
    id: *mut u64,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above, and a valid id output.
    unsafe {
        service(ctx, error, |c| {
            id.write(c.native.sound(path.get(), volume)?);
            Ok(())
        })
    }
}

unsafe extern "C" fn stop_sound(ctx: *mut c_void, id: u64, fade: f64, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.stop_sound(id, fade)) }
}

unsafe extern "C" fn store_get(ctx: *mut c_void, key: Str, json: *mut Str) -> u32 {
    // SAFETY: as above, and `json` is a writable output.
    unsafe {
        let Some(context) = context(ctx) else {
            return abi::REFUSED;
        };
        let found = catch_unwind(AssertUnwindSafe(|| context.native.store_get(key.get())));
        let Some(found) = found.ok().flatten() else {
            return abi::REFUSED;
        };
        // Kept where errors are: both live until the next call.
        let mut last = context.error.borrow_mut();
        *last = found;
        json.write(Str::new(&last));
        abi::OK
    }
}

unsafe extern "C" fn store_set(ctx: *mut c_void, key: Str, json: Str, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.store_set(key.get(), json.get())) }
}

unsafe extern "C" fn game(ctx: *mut c_void, kind: Str, json: Str, error: *mut Str) -> u32 {
    // SAFETY: as above.
    unsafe { service(ctx, error, |c| c.native.game(kind.get(), json.get())) }
}

/// How many shared blocks there can be, all plugins together.
const BLOCKS: usize = 256;

/// Each block by its full name, and whether its writer was handed out. Blocks are leaked: plugins
/// keep them for the life of the process.
static SHARED: Mutex<BTreeMap<String, (&SharedBlock, bool)>> = Mutex::new(BTreeMap::new());

fn block(name: String, own: bool) -> Result<&'static SharedBlock, String> {
    let mut all = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if !all.contains_key(&name) && all.len() >= BLOCKS {
        return Err("too many shared blocks".into());
    }
    let (block, written) = all
        .entry(name)
        .or_insert_with(|| (Box::leak(Box::default()), false));
    if own && std::mem::replace(written, true) {
        return Err("this block is published already".into());
    }
    Ok(*block)
}

/// The weather engine is gone: its block is empty again, and may be published once more.
fn clear_env() {
    let mut all = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((block, written)) = all.get_mut(env::TOPIC) {
        // shortcut: a detour or thread that a dead engine left behind can still fill it; that would need
        // a block of its own for the writer and a copy.
        block.clear();
        *written = false;
    }
}

unsafe extern "C" fn shared(
    ctx: *mut c_void,
    name: Str,
    own: u32,
    out: *mut *const SharedBlock,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above, and a valid block output.
    unsafe {
        service(ctx, error, |c| {
            let own = own != 0;
            let name = c.native.block_name(name.get(), own)?;
            if own && name == env::TOPIC {
                c.native.claim_env(clear_env)?;
            }
            out.write(block(name, own)?);
            Ok(())
        })
    }
}

fn parse(text: &str) -> Result<pattern::Pattern, String> {
    pattern::parse(text).ok_or_else(|| format!("invalid pattern {text:?}"))
}

fn only_match(text: &str) -> Result<usize, String> {
    let wanted = parse(text)?;
    let (base, end) = memory::image().map_err(|e| e.to_string())?;
    let mut found = None;
    let mut hits = 0;
    memory::scan(base, end, wanted.len() - 1, |at, bytes, carry| {
        for offset in pattern::find(&wanted, bytes) {
            if offset + wanted.len() > carry {
                found.get_or_insert(base + at + offset);
                hits += 1;
            }
        }
    })
    .map_err(|e| e.to_string())?;
    match (found, hits) {
        (Some(address), 1) => Ok(address),
        _ => Err(format!("{hits} matches, one is needed")),
    }
}

unsafe extern "C" fn find(
    ctx: *mut c_void,
    pattern: Str,
    address: *mut usize,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above, and a valid address output.
    unsafe {
        service(ctx, error, |_| {
            address.write(only_match(pattern.get())?);
            Ok(())
        })
    }
}

unsafe extern "C" fn read(
    ctx: *mut c_void,
    address: usize,
    out: *mut u8,
    len: usize,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above; `out` is writable for `len` bytes.
    unsafe {
        service(ctx, error, |_| {
            let out = std::slice::from_raw_parts_mut(out, len);
            memory::read(address, out).map_err(|e| e.to_string())
        })
    }
}

unsafe extern "C" fn write(
    ctx: *mut c_void,
    address: usize,
    data: *const u8,
    len: usize,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above; `data` is readable for `len` bytes. What the write does is the plugin's
    // responsibility: it is native code with full access.
    unsafe {
        service(ctx, error, |_| {
            let data = std::slice::from_raw_parts(data, len);
            memory::write(address, data).map_err(|e| e.to_string())
        })
    }
}

unsafe extern "C" fn install_hook(
    ctx: *mut c_void,
    address: usize,
    pattern: Str,
    detour: usize,
    original: *const AtomicPtr<()>,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above. The SDK only passes a `'static` slot, and its caller vouches for the
    // function's ABI.
    unsafe {
        service(ctx, error, |context| {
            let wanted = parse(pattern.get())?;
            let Some(original) = original.as_ref().filter(|_| detour != 0) else {
                return Err("null detour or slot".into());
            };
            if wanted.len() < PATCH {
                return Err(format!("a hook needs a pattern of {PATCH} bytes or more"));
            }
            let mut old = vec![0; PATCH];
            memory::read(address, &mut old).map_err(|e| e.to_string())?;
            hook::install_at(
                // The trampoline goes below the 64 KiB block of the function itself.
                address & !0xffff,
                address,
                wanted.len(),
                |bytes| pattern::matches(&wanted, bytes),
                detour,
                original,
            )
            .map_err(|e| e.to_string())?;
            context.changed(Change {
                address,
                old,
                new: jump(detour).into(),
            });
            Ok(())
        })
    }
}

unsafe extern "C" fn patch(
    ctx: *mut c_void,
    address: usize,
    pattern: Str,
    data: *const u8,
    len: usize,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above; `data` is readable for `len` bytes. The plugin vouches for the code.
    unsafe {
        service(ctx, error, |context| {
            let wanted = parse(pattern.get())?;
            if wanted.len() != len {
                return Err("the pattern and the new bytes differ in length".into());
            }
            let mut old = vec![0; len];
            memory::read(address, &mut old).map_err(|e| e.to_string())?;
            if !pattern::matches(&wanted, &old) {
                return Err("the bytes are not the expected ones".into());
            }
            let new = std::slice::from_raw_parts(data, len);
            hook::patch_at(address, &old, new)
                .map_err(|e| format!("cannot patch {address:x}: {e}"))?;
            context.changed(Change {
                address,
                old,
                new: new.into(),
            });
            Ok(())
        })
    }
}

unsafe extern "C" fn near(
    ctx: *mut c_void,
    anchor: usize,
    code: *const u8,
    len: usize,
    address: *mut usize,
    error: *mut Str,
) -> u32 {
    // SAFETY: as above; `code` is readable for `len` bytes and `address` is writable.
    unsafe {
        service(ctx, error, |_| {
            let code = std::slice::from_raw_parts(code, len);
            address.write(hook::near(anchor, code).map_err(|e| e.to_string())?);
            Ok(())
        })
    }
}
