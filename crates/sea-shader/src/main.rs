#![forbid(unsafe_code)]

use sea_shader::{LIMIT, PACKS, check, dxbc, fsop, pack};
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

fn list(full: &str, info: dxbc::Shader) {
    println!("{full} {}.{}", info.model >> 4, info.model & 15);
    for (label, params) in [("inputs", info.inputs), ("outputs", info.outputs)] {
        print!("  {label}");
        for p in params {
            let kind = ["", "uint", "int", "float"][p.kind as usize];
            let components: String = "xyzw"
                .chars()
                .enumerate()
                .filter_map(|(i, c)| (p.used & (1 << i) != 0).then_some(c))
                .collect();
            print!(
                "  {}{} r{}.{} {kind}",
                p.name, p.index, p.register, components
            );
        }
        println!();
    }
    print!("  bindings");
    for b in info.bindings {
        print!("  {}{} {}[{}]", b.prefix(), b.slot, b.name, b.count);
        if b.size != 0 {
            print!(" ({} bytes)", b.size);
        }
    }
    println!();
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    const USAGE: &str = "usage: sea-shader list <game folder> [text]
       sea-shader skeleton <game folder> <pack/shader.vs|ps> <file>
       sea-shader extract <game folder> <pack/shader.vs|ps> <file>
       sea-shader check <game folder> <pack/shader.vs|ps> <file.cso>";
    let [command, folder, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let (query, path) = match (command.as_str(), rest) {
        ("list", []) => ("", ""),
        ("list", [text]) => (text.as_str(), ""),
        ("skeleton" | "extract" | "check", [name, file]) => (name.as_str(), file.as_str()),
        _ => return Err(USAGE.into()),
    };
    let io = |e: std::io::Error| e.to_string();
    let mut file = File::open(Path::new(folder).join("Data/dt00_x64.cpk")).map_err(io)?;
    for name in PACKS {
        if command != "list" && query.split_once('/').map(|p| p.0) != Some(name) {
            continue;
        }
        for shader in fsop::read(&pack(&mut file, name)?)? {
            for (suffix, bytes) in [("vs", &shader.vs), ("ps", &shader.ps)] {
                if bytes.is_empty() {
                    continue;
                }
                let full = format!("{name}/{}.{suffix}", shader.name);
                if command == "list" {
                    if full
                        .to_ascii_lowercase()
                        .contains(&query.to_ascii_lowercase())
                    {
                        list(&full, dxbc::read(bytes)?);
                    }
                } else if full == query {
                    let write = |data: &[u8]| {
                        File::create_new(path)
                            .and_then(|mut out| out.write_all(data))
                            .map_err(io)
                    };
                    if command == "skeleton" {
                        return write(dxbc::read(bytes)?.skeleton()?.as_bytes());
                    }
                    if command == "extract" {
                        return write(bytes);
                    }
                    let mut replacement = Vec::new();
                    File::open(path)
                        .map_err(io)?
                        .take(LIMIT as u64 + 1)
                        .read_to_end(&mut replacement)
                        .map_err(io)?;
                    let pair = if suffix == "vs" {
                        (&replacement[..], &shader.ps[..])
                    } else {
                        (&shader.vs[..], &replacement[..])
                    };
                    check(shader.pair(), pair)?;
                    println!("{full} OK");
                    return Ok(());
                }
            }
        }
    }
    if command == "list" {
        Ok(())
    } else {
        Err(format!("no shader named {query}"))
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
