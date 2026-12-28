//! The packs made once, after all scripts have run init.
use super::{
    Candidate, candidates,
    merged::{Packs, folder, read},
};
use sea_script::Host;
use sea_shader::{PACKS, Stage, cpk::Entry};
use sea_vfs::Vfs;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ffi::CStr,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const CACHE: &str = ".shaders";

type Compiler = fn(&[u8], &str, &CStr) -> Result<(Vec<u8>, String), String>;

struct Cache {
    folder: PathBuf,
    used: HashSet<PathBuf>,
    compile: Compiler,
}

impl Cache {
    fn load(
        &mut self,
        source: &Path,
        stage: Stage,
        label: &str,
        log: &mut impl Write,
    ) -> Result<Vec<u8>, String> {
        let data = read(source, sea_shader::LIMIT).map_err(|e| e.to_string())?;
        let file = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("invalid source name")?;
        if file.ends_with(".cso") {
            return Ok(data);
        }
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
        let target = match stage {
            Stage::Vs => c"vs_5_0",
            Stage::Ps => c"ps_5_0",
        };
        let hash = Sha256::new()
            .chain_update(env!("CARGO_PKG_VERSION"))
            .chain_update(target.to_bytes_with_nul())
            .chain_update(data)
            .finalize();
        let path = self.folder.join(format!("sea-{hash:x}.cso"));
        self.used.insert(path.clone());
        let valid = |bytes: &[u8]| {
            sea_shader::dxbc::read(bytes).is_ok_and(|s| s.stage == stage && s.model == 0x50)
        };
        if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
            && let Ok(bytes) = read(&path, sea_shader::LIMIT)
            && valid(&bytes)
        {
            return Ok(bytes);
        }
        let result = (self.compile)(data, file, target);
        let message = match &result {
            Ok((_, warnings)) => warnings,
            Err(e) => e,
        };
        if !message.is_empty() {
            let _ = writeln!(log, "{label}: {source:?}");
            let mut remaining = 4096;
            for line in message.lines() {
                if remaining < 5 {
                    break;
                }
                let line = &line[..line.floor_char_boundary(remaining - 5)];
                let _ = writeln!(log, "    {}", line.replace('\r', " "));
                remaining -= line.len() + 5;
            }
        }
        let (bytes, _) = result.map_err(|_| "compilation failed")?;
        if valid(&bytes) {
            // Never truncate a link to someone else's file.
            let save = || {
                if let Err(e) = fs::remove_file(&path)
                    && e.kind() != io::ErrorKind::NotFound
                {
                    return Err(e);
                }
                File::create_new(&path)?.write_all(&bytes)
            };
            if let Err(e) = save() {
                let _ = writeln!(log, "shader cache {path:?}: {e}");
            }
        }
        Ok(bytes)
    }

    fn prune(&self, log: &mut impl Write) {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(e) => {
                let _ = writeln!(log, "shader cache: {e}");
                return;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(hash) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("sea-"))
                .and_then(|s| s.strip_suffix(".cso"))
                && hash.len() == 64
                && hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                && !self.used.contains(&path)
                && entry.file_type().is_ok_and(|t| t.is_file())
                && let Err(e) = fs::remove_file(&path)
            {
                let _ = writeln!(log, "shader cache {path:?}: {e}");
            }
        }
    }
}

impl Packs {
    pub fn build(
        dir: &Path,
        host: &Host,
        roots: Option<&Vfs>,
        compile: Compiler,
        mut log: impl Write,
    ) -> Self {
        let mut packs = Self::default();
        if host.shaders().is_empty() {
            return packs;
        }
        let folder = match folder(dir, CACHE) {
            Ok(path) => path,
            Err(e) => {
                let _ = writeln!(log, "shader cache: {e}");
                return packs;
            }
        };
        let mut cache = Cache {
            folder,
            used: HashSet::new(),
            compile,
        };
        for (id, name, _) in host.shaders() {
            if !name
                .split_once('/')
                .is_some_and(|(p, _)| PACKS.contains(&p))
            {
                let _ = writeln!(log, "[{id}] {name}: unknown shader pack");
            }
        }
        for pack in PACKS {
            let file = format!("{pack}_dx11.fsop");
            let path = cache.folder.join(&file);
            if let Err(e) = fs::remove_file(&path)
                && e.kind() != io::ErrorKind::NotFound
            {
                let _ = writeln!(log, "shader cache {path:?}: {e}");
                continue;
            }
            let mut inputs = Vec::new();
            for (id, name, source) in host.shaders() {
                let Some((prefix, half)) = name.split_once('/') else {
                    continue;
                };
                if prefix != pack {
                    continue;
                }
                let Some((shader, stage)) = half.rsplit_once('.') else {
                    continue;
                };
                let stage = if stage == "vs" { Stage::Vs } else { Stage::Ps };
                let label = format!("[{id}] {name}");
                match cache.load(source, stage, &label, &mut log) {
                    Ok(bytes) => inputs.push((shader, stage, bytes, label)),
                    Err(e) => {
                        let _ = writeln!(log, "[{id}] {name}: {source:?}: {e}");
                    }
                }
            }
            if inputs.is_empty() {
                continue;
            }
            let replacements: Vec<_> = inputs
                .iter()
                .map(|(name, stage, bytes, label)| {
                    (*name, *stage, bytes.as_slice(), label.as_str())
                })
                .collect();
            let name = format!("shaders/dx11/{file}");
            let base = candidates(&name, Some(host), roots);
            let archive = dir.with_file_name("Data").join("dt00_x64.cpk");
            let result = merge(base, &replacements, &mut log, || {
                let mut file = File::open(&archive).map_err(|e| format!("{archive:?}: {e}"))?;
                sea_shader::pack_entry(&mut file, &name)
            });
            match result {
                Ok((archive, Some(bytes))) => {
                    if let Err(e) = File::create_new(&path).and_then(|mut f| f.write_all(&bytes)) {
                        let _ = writeln!(log, "shader cache {path:?}: {e}");
                        continue;
                    }
                    packs.add(
                        &name.to_ascii_lowercase(),
                        archive,
                        path,
                        bytes.len() as u64,
                    );
                }
                Ok((_, None)) => {}
                Err(e) => {
                    let _ = writeln!(log, "{pack}: {e}");
                }
            }
        }
        cache.prune(&mut log);
        packs
    }
}

fn merge(
    candidates: impl Iterator<Item = Candidate>,
    replacements: &[sea_shader::Replacement],
    log: &mut impl Write,
    archive: impl FnOnce() -> Result<(Entry, Vec<u8>), String>,
) -> Result<(Option<Entry>, Option<Vec<u8>>), String> {
    let apply = |base: &[u8], log: &mut dyn Write| {
        let (bytes, reasons) = sea_shader::merge(base, replacements)?;
        let accepted = reasons.len() < replacements.len();
        for reason in reasons {
            let _ = writeln!(log, "{reason}");
        }
        Ok::<_, String>(accepted.then_some(bytes))
    };
    for file in candidates {
        let path = file.path;
        let base = match read(&path, 64 * 1024 * 1024) {
            Ok(bytes) => bytes,
            Err(e) => {
                let _ = writeln!(log, "shader pack {path:?}: {e}");
                if e.kind() == io::ErrorKind::InvalidData {
                    break;
                }
                continue;
            }
        };
        if base.is_empty() {
            let _ = writeln!(log, "shader pack {path:?}: empty file");
            continue;
        }
        match apply(&base, log) {
            Ok(bytes) => return Ok((None, bytes)),
            Err(e) => {
                let _ = writeln!(log, "shader pack {path:?}: {e}, using the game's pack");
                break;
            }
        }
    }
    let (entry, base) = archive()?;
    Ok((Some(entry), apply(&base, log)?))
}

#[cfg(test)]
mod tests {
    use super::super::{Source, merged::Pack};
    use super::*;
    use sea_shader::fsop;

    const NAME: &str = "shaders/dx11/PesShaders_dx11.fsop";

    fn pixel(model: u32) -> Vec<u8> {
        let mut data = b"DXBC".to_vec();
        let words = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
        data.extend(words(&[0, 0, 0, 0, 1, 136, 4, 48, 84, 100, 116]));
        data.extend(b"RDEF");
        data.extend(words(&[28, 0, 0, 0, 0, 0, 0, 0]));
        for tag in [b"ISGN", b"OSGN"] {
            data.extend(tag);
            data.extend(words(&[8, 0, 8]));
        }
        data.extend(b"SHEX");
        data.extend(words(&[12, model, 3, 0x0100003e]));
        let hash = sea_shader::checksum(&data[20..]);
        data[4..20].copy_from_slice(&hash);
        data
    }

    fn base(model: u32) -> Vec<u8> {
        fsop::write(&["One", "Two", "Three"].map(|name| fsop::Shader {
            name: name.into(),
            vs: vec![],
            ps: pixel(model),
        }))
        .unwrap()
    }

    #[test]
    fn hlsl_cache_and_diagnostics() {
        fn compile(data: &[u8], file: &str, target: &CStr) -> Result<(Vec<u8>, String), String> {
            assert_eq!(file, "test.hlsl");
            assert_eq!(target, c"ps_5_0");
            match data {
                b"good" => Ok((pixel(0x50), "warning\nsecond line".into())),
                b"bad" => Err(format!("test.hlsl(2): error\n{}end", "é".repeat(4096))),
                b"broken" => Ok((b"bad DXBC".to_vec(), String::new())),
                _ => panic!(),
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("content")).unwrap();
        fs::write(dir.join("content/base"), base(0x40)).unwrap();
        let source = dir.join("content/test.hlsl");
        fs::write(&source, "\u{feff}good").unwrap();
        fs::write(
            dir.join("main.luau"),
            format!(
                "return {{init=function(ctx)
            ctx.rewrite('{NAME}','content/base')
            ctx.shader('PesShaders/One.ps','content/test.hlsl')
            end}}"
            ),
        )
        .unwrap();
        let host = Host::start(
            vec![("mod".into(), dir.into())],
            &[],
            &dir.join("data"),
            |s| panic!("{s}"),
        )
        .unwrap()
        .unwrap();
        let run = |compiler: Compiler| {
            let mut log = Vec::new();
            let packs = Packs::build(dir, &host, None, compiler, &mut log);
            let shader = packs.get(NAME).map(|pack| {
                fsop::read(&fs::read(&pack.files[0].path).unwrap())
                    .unwrap()
                    .remove(0)
                    .ps
            });
            (shader, String::from_utf8(log).unwrap())
        };
        let (shader, log) = run(compile);
        assert_eq!(shader, Some(pixel(0x50)));
        assert!(log.ends_with("\n    warning\n    second line\n"));
        fs::write(&source, "good").unwrap();
        assert_eq!(run(|_, _, _| panic!()), (shader, String::new()));
        let cache = dir.join("cache/.shaders");
        let path = fs::read_dir(&cache)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().unwrap() == "cso")
            .unwrap();
        let mut vertex = Cache {
            folder: cache.clone(),
            used: HashSet::new(),
            compile: |data, _, target| {
                assert_eq!(data, b"good");
                assert_eq!(target, c"vs_5_0");
                Ok((pixel(0x10050), String::new()))
            },
        };
        vertex
            .load(&source, Stage::Vs, "vertex", &mut io::sink())
            .unwrap();
        assert!(!vertex.used.contains(&path));
        fs::write(&path, "damage").unwrap();
        assert_eq!(run(compile).0, Some(pixel(0x50)));
        assert_eq!(fs::read(&path).unwrap(), pixel(0x50));
        let other = cache.join("sea-keep.cso");
        fs::write(&other, "keep").unwrap();
        fs::write(&source, "bad").unwrap();
        let (shader, log) = run(compile);
        assert!(
            shader.is_none()
                && log.contains("test.hlsl(2): error")
                && log.len() < 4600
                && !log.contains("end")
        );
        assert!(!path.exists() && other.exists());
        fs::write(&source, "broken").unwrap();
        let (shader, log) = run(compile);
        assert!(shader.is_none() && log.contains("invalid DXBC"));
        fs::write(&source, vec![0; sea_shader::LIMIT + 1]).unwrap();
        assert!(run(compile).1.contains("exceeds"));
    }

    #[test]
    fn script_then_root_and_cache_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let root = dir.join("root");
        fs::create_dir_all(root.join("shaders/dx11")).unwrap();
        fs::write(root.join(NAME), base(0x40)).unwrap();
        let roots = Vfs::new(vec![root.clone()]);
        let start = |body: &str| {
            let mut mods = vec![];
            for (id, name) in [("a", "One"), ("b", "Two")] {
                let folder = dir.join(id);
                fs::create_dir_all(folder.join("content")).unwrap();
                fs::write(folder.join("content/test.cso"), pixel(0x50)).unwrap();
                fs::write(
                    folder.join("main.luau"),
                    format!(
                        "return {{init=function(ctx) {} end}}",
                        body.replace("NAME", name)
                    ),
                )
                .unwrap();
                mods.push((id.to_string(), folder));
            }
            Host::start(mods, &[], &dir.join("data"), |s| panic!("{s}"))
                .unwrap()
                .unwrap()
        };
        let cache = dir.join("cache/.shaders");
        let mut log = vec![];
        Packs::build(dir, &start(""), Some(&roots), |_, _, _| panic!(), &mut log);
        assert!(!cache.exists());
        let call = "ctx.shader('PesShaders/NAME.ps','content/test.cso')";
        let host = start(call);
        let packs = Packs::build(dir, &host, Some(&roots), |_, _, _| panic!(), &mut log);
        let pack = packs.get("\\SHADERS\\dx11\\pesshaders_dx11.fsop").unwrap();
        assert!(packs.get("other/PesShaders_dx11.fsop").is_none());
        let result = |pack: &Pack| fsop::read(&fs::read(&pack.files[0].path).unwrap()).unwrap();
        let merged = result(pack);
        assert_eq!(merged[0].ps, pixel(0x50));
        assert_eq!(merged[1].ps, pixel(0x50));
        assert_eq!(merged[2].ps, pixel(0x40));
        assert!(pack.entries.is_empty());
        drop(host);
        let stale = cache.join("FxShaders_dx11.fsop");
        fs::write(&stale, "old").unwrap();
        let script = dir.join("a/content/base");
        fs::write(&script, base(0x41)).unwrap();
        fs::write(dir.join("b/content/base"), base(0x40)).unwrap();
        let host = start(&format!("{call} ctx.rewrite('{NAME}','content/base')"));
        let packs = Packs::build(dir, &host, Some(&roots), |_, _, _| panic!(), &mut log);
        assert!(log.is_empty(), "{log:?}");
        assert!(!stale.exists());
        let pack = packs.get(NAME).unwrap();
        assert_eq!(result(pack)[2].ps, pixel(0x41));
        let first = pack.query(None, Some, || panic!()).unwrap();
        assert!(matches!(first.source, Source::Script("ctx.shader")));
        assert_eq!(first.path, pack.files[0].path);
        assert_eq!(pack.announced().unwrap().path, pack.files[0].path);
        fs::write(dir.join("a/content/test.cso"), b"bad").unwrap();
        let mut errors = vec![];
        Packs::build(dir, &host, Some(&roots), |_, _, _| panic!(), &mut errors);
        assert!(errors.starts_with(b"[a] PesShaders/One.ps: "));
        fs::remove_file(&pack.files[0].path).unwrap();
        fs::create_dir(&pack.files[0].path).unwrap();
        let failed = Packs::build(dir, &host, Some(&roots), |_, _, _| panic!(), &mut log);
        assert!(!log.is_empty());
        assert!(failed.get(NAME).is_none());
        assert_eq!(
            candidates(NAME, Some(&host), Some(&roots))
                .next()
                .unwrap()
                .path,
            script
        );
    }

    #[test]
    fn broken_mod_pack_uses_archive_and_prepare_follows_last_query() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad");
        fs::write(&path, "bad").unwrap();
        let ordinary = || {
            std::iter::once(Candidate {
                path: path.clone(),
                source: Source::Root,
                expected: None,
            })
        };
        let mut log = vec![];
        let (archive, bytes) = merge(
            ordinary(),
            &[
                ("One", Stage::Ps, b"bad", "[a] PesShaders/One.ps"),
                ("One", Stage::Ps, &pixel(0x50), "[b] PesShaders/One.ps"),
            ],
            &mut log,
            || {
                Ok((
                    Entry {
                        offset: 100,
                        stored: 42,
                        extracted: 42,
                    },
                    base(0x40),
                ))
            },
        )
        .unwrap();
        assert_eq!(fsop::read(&bytes.unwrap()).unwrap()[0].ps, pixel(0x50));
        let log = String::from_utf8(log).unwrap();
        assert!(
            log.contains("using the game's pack")
                && log
                    .lines()
                    .any(|line| line.starts_with("[a] PesShaders/One.ps: "))
        );
        let mut packs = Packs::default();
        packs.add(
            &NAME.to_ascii_lowercase(),
            archive,
            tmp.path().join("merged"),
            100,
        );
        let pack = packs.get(NAME).unwrap();
        let prepare = || pack.announced().map(|file| file.path);
        assert_eq!(prepare(), None);
        let info = Some([1, 2, 100, 42, 42, 3]);
        let accept = || {
            assert!(pack.query(info, Some, || panic!()).is_some());
            assert_eq!(prepare().as_ref(), Some(&pack.files[0].path));
        };
        for info in [
            None,
            Some([1, 2, 99, 42, 42, 3]),
            Some([1, 2, 100, 41, 42, 3]),
            Some([1, 2, 100, 42, 43, 3]),
        ] {
            accept();
            let mut warned = false;
            assert!(
                pack.query::<()>(info, |_| panic!(), || warned = true)
                    .is_none()
            );
            assert!(warned);
            assert_eq!(prepare(), None);
        }
        accept();
        assert!(pack.query(info, |_| None::<()>, || panic!()).is_none());
        assert_eq!(prepare(), None);
        accept();
        assert!(pack.files[0].check_len(100).is_ok());
        assert!(
            pack.query(info, |file| file.check_len(101).ok(), || panic!())
                .is_none()
        );
        assert_eq!(prepare(), None);
    }

    #[test]
    fn reserved_cache_and_input_limit() {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::config(
            "[sea]\nmods=['.SHADERS/a', 'native:.shaders', 'ok']",
            dir.path(),
        )
        .unwrap();
        assert_eq!(config.mods, ["ok"]);
        let path = dir.path().join("large");
        fs::write(&path, [1, 2, 3]).unwrap();
        assert!(read(&path, 2).is_err());
    }
}
