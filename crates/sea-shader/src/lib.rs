#![forbid(unsafe_code)]

//! Locate, inspect and replace named shaders in the game's DX11 packs.

mod checksum;
pub use checksum::checksum;
mod merge;
pub use merge::{Replacement, merge};
pub mod cpk;
pub mod dxbc;
pub mod fsop;

use dxbc::{Parameter, Shader};

pub const LIMIT: usize = 1024 * 1024;
pub const PACKS: [&str; 4] = [
    "GrSystemShaders",
    "GrModelShaders",
    "FxShaders",
    "PesShaders",
];
pub type Pair<'a> = (&'a [u8], &'a [u8]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Vs,
    Ps,
}

impl Stage {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Vs => "vs",
            Self::Ps => "ps",
        }
    }
}

pub fn pack(
    file: &mut (impl std::io::Read + std::io::Seek),
    name: &str,
) -> Result<Vec<u8>, String> {
    pack_entry(file, &format!("shaders/dx11/{name}_dx11.fsop")).map(|(_, bytes)| bytes)
}

pub fn pack_entry(
    file: &mut (impl std::io::Read + std::io::Seek),
    path: &str,
) -> Result<(cpk::Entry, Vec<u8>), String> {
    let entry = cpk::find(file, path)?;
    Ok((entry, read_entry(file, entry)?))
}

pub fn read_entry(
    file: &mut (impl std::io::Read + std::io::Seek),
    entry: cpk::Entry,
) -> Result<Vec<u8>, String> {
    if entry.stored > 64 * 1024 * 1024 {
        return Err("pack exceeds 64 MiB".into());
    }
    let mut bytes = vec![0; entry.stored as usize];
    file.seek(std::io::SeekFrom::Start(entry.offset))
        .and_then(|_| file.read_exact(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

impl Parameter<'_> {
    fn same(&self, other: &Self) -> bool {
        self.name.eq_ignore_ascii_case(other.name)
            && self.index == other.index
            && self.kind == other.kind
    }

    fn hardware(&self, stage: Stage) -> bool {
        let names: &[&str] = match stage {
            Stage::Vs => &["SV_VertexID", "SV_InstanceID"],
            Stage::Ps => &[
                "SV_IsFrontFace",
                "SV_SampleIndex",
                "SV_PrimitiveID",
                "SV_Coverage",
            ],
        };
        names.iter().any(|n| self.name.eq_ignore_ascii_case(n))
    }
}

fn parse(bytes: &[u8], stage: Stage) -> Result<Option<Shader<'_>>, String> {
    if bytes.is_empty() {
        return Ok(None);
    }
    let shader = dxbc::read(bytes)?;
    if shader.stage != stage {
        return Err(format!(
            "expected .{}, got .{}",
            stage.suffix(),
            shader.stage.suffix()
        ));
    }
    Ok(Some(shader))
}

fn compatible(old: &Shader, new: &Shader) -> Result<(), String> {
    for b in &new.bindings {
        let slot = format!("{}{}", b.prefix(), b.slot);
        let Some(a) = old
            .bindings
            .iter()
            .find(|a| a.prefix() == b.prefix() && a.slot == b.slot)
        else {
            return Err(format!("asks for {slot}, which the game does not bind"));
        };
        if (a.kind, a.sample, a.dimension, a.samples, a.count)
            != (b.kind, b.sample, b.dimension, b.samples, b.count)
        {
            return Err(format!(
                "{slot} changed kind, dimension, sample type or array size"
            ));
        }
        if b.size > a.size {
            return Err(format!(
                "{slot} needs {} bytes, the game supplies {}",
                b.size, a.size
            ));
        }
    }
    if new.stage == Stage::Vs {
        for input in &new.inputs {
            if !input.hardware(Stage::Vs) && !old.inputs.iter().any(|p| input.same(p)) {
                return Err(format!(
                    "game has no matching vertex input {}{}",
                    input.name, input.index
                ));
            }
        }
    } else {
        let matches = |p: &Parameter, q: &Parameter| {
            p.same(q) && p.register == q.register && p.used == q.used
        };
        let depth = |p: &Parameter| {
            ["SV_Depth", "SV_DepthGreaterEqual", "SV_DepthLessEqual"]
                .iter()
                .any(|n| p.name.eq_ignore_ascii_case(n))
        };
        if !old
            .outputs
            .iter()
            .all(|p| depth(p) || new.outputs.iter().any(|q| matches(p, q)))
            || !new
                .outputs
                .iter()
                .all(|p| old.outputs.iter().any(|q| matches(p, q)))
        {
            return Err("pixel shader must keep the same targets and cannot add depth".into());
        }
    }
    Ok(())
}

fn link(vs: &Shader, ps: &Shader, old_vs: &Shader, old_ps: &Shader) -> Result<(), String> {
    for input in &ps.inputs {
        if input.hardware(Stage::Ps) {
            continue;
        }
        if !vs.outputs.iter().any(|out| {
            // A few original pairs already disagree on registers. Preserve that exact mapping.
            let unchanged = |params: &[Parameter], p: &Parameter| {
                params
                    .iter()
                    .any(|q| q.same(p) && q.register == p.register && q.used == p.used)
            };
            input.same(out)
                && input.used & !out.used == 0
                && (input.register == out.register
                    || unchanged(&old_vs.outputs, out) && unchanged(&old_ps.inputs, input))
        }) {
            return Err(format!(
                "VS does not supply PS input {}{} at register {} with matching type and components",
                input.name, input.index, input.register
            ));
        }
    }
    Ok(())
}

pub fn check(original: Pair, replacement: Pair) -> Result<(), String> {
    if original.0.is_empty() && original.1.is_empty() {
        return Err("empty shader pair".into());
    }
    let half = |old, new, stage| match (parse(old, stage)?, parse(new, stage)?) {
        (Some(a), Some(b)) => {
            compatible(&a, &b)?;
            Ok(Some((a, b)))
        }
        (None, None) => Ok(None),
        _ => Err(format!("missing or unexpected .{} shader", stage.suffix())),
    };
    let vs = half(original.0, replacement.0, Stage::Vs)?;
    let ps = half(original.1, replacement.1, Stage::Ps)?;
    if let (Some((a, v)), Some((b, p))) = (vs, ps) {
        link(&v, &p, &a, &b)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
