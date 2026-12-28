#![forbid(unsafe_code)]

use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if !(4..=5).contains(&args.len()) || args[1] != "list" {
        return Err("usage: sea-ui list <game folder> <file> [text]".into());
    }
    let mut failed = false;
    let name = args[3]
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_ascii_lowercase();
    let entries = sea_ui::entries(Path::new(&args[2]), std::iter::once(name.as_str()))
        .map_err(|e| e.to_string())?;
    let entries = entries.get(name.as_str()).ok_or("file not found")?;
    for (&entry, paths) in entries {
        for path in paths {
            let bytes = sea_ui::original(entry, std::slice::from_ref(path))?;
            println!("{}", path.display());
            if let Err(e) = sea_ui::list(&bytes, |line| {
                if args.get(4).is_none_or(|s| line.contains(s)) {
                    println!("{line}")
                }
            }) {
                eprintln!("{e}");
                failed = true;
            }
        }
    }
    if failed {
        return Err("could not list all menus".into());
    }
    Ok(())
}
