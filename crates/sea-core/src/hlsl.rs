//! Compile on the startup thread. No macros or include handler.
use std::ffi::{CStr, CString};
use windows::{
    Win32::Graphics::Direct3D::{Fxc::D3DCompile, ID3DBlob},
    core::PCSTR,
};

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the compiler owns this immutable buffer for the lifetime of the blob.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

pub fn compile(
    source: &[u8],
    name: Option<&CStr>,
    entry: &CStr,
    target: &CStr,
) -> Result<(Vec<u8>, String), String> {
    let (mut code, mut messages) = (None, None);
    // SAFETY: the source slice, terminated strings and both output slots live through the call.
    let result = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            name.map_or(PCSTR::null(), |s| PCSTR(s.as_ptr().cast())),
            None,
            None,
            PCSTR(entry.as_ptr().cast()),
            PCSTR(target.as_ptr().cast()),
            0,
            0,
            &mut code,
            name.map(|_| &mut messages as *mut _),
        )
    };
    let message = messages.as_ref().map_or_else(String::new, |blob| {
        let data = bytes(blob);
        String::from_utf8_lossy(&data[..data.len().min(4096)])
            .trim_end_matches('\0')
            .to_owned()
    });
    if let Err(e) = result {
        return Err(if message.is_empty() {
            format!("shader: {e}")
        } else {
            message
        });
    }
    let code = code.ok_or("no shader")?;
    if name.is_some() && bytes(&code).len() > sea_shader::LIMIT {
        return Err("shader exceeds 1 MiB".into());
    }
    Ok((bytes(&code).to_vec(), message))
}

pub fn shader(source: &[u8], file: &str, target: &CStr) -> Result<(Vec<u8>, String), String> {
    let name = CString::new(file).map_err(|_| "invalid source name")?;
    compile(source, Some(&name), c"main", target).map_err(|e| {
        let include = source.split(|&b| b == b'\n').any(|line| {
            line.trim_ascii_start()
                .strip_prefix(b"#")
                .is_some_and(|rest| rest.trim_ascii_start().starts_with(b"include"))
        });
        if include || e.to_ascii_lowercase().contains("include file") {
            format!("Sea does not support #include.\n{e}")
        } else {
            e
        }
    })
}
