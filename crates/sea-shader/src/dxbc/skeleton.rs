//! HLSL declarations for the game's SM4 and SM5 interfaces.
use super::{Binding, Parameter, Shader, name, records, word};
use crate::{LIMIT, Stage};

fn identifier(s: &str) -> bool {
    const RESERVED: &str = "
        asm asm_fragment bool break buffer case cbuffer centroid class column_major compile compile_fragment
        const continue default discard do double else extern false float for fxgroup globallycoherent groupshared
        half if in inline inout int interface line lineadj linear matrix namespace nointerpolation noperspective out packoffset pass pixelfragment point
        precise register return row_major sample sampler shared snorm stateblock stateblock_state static string struct switch tbuffer
        technique technique10 technique11 texture true typedef triangle triangleadj uint uniform unorm unsigned vector vertexfragment void volatile while auto catch
        char const_cast delete dynamic_cast enum explicit friend goto long mutable new operator private protected public reinterpret_cast
        short signed sizeof static_cast template this throw try typename union using virtual
        main Input Output SamplerState SamplerComparisonState Buffer ByteAddressBuffer Texture1D Texture1DArray Texture2D Texture2DArray Texture2DMS
        Texture2DMSArray Texture3D TextureCube TextureCubeArray StructuredBuffer";
    !s.is_empty()
        && s.len() <= 255
        && !s.as_bytes()[0].is_ascii_digit()
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !RESERVED.split_whitespace().any(|w| w == s)
        && !["float", "half", "int", "uint", "bool", "double"]
            .iter()
            .any(|ty| {
                s.strip_prefix(ty).is_some_and(|suffix| {
                    matches!(
                        suffix.as_bytes(),
                        [b'1'..=b'4'] | [b'1'..=b'4', b'x', b'1'..=b'4']
                    )
                })
            })
}

fn array(n: u32) -> String {
    if n == 0 {
        String::new()
    } else {
        format!("[{n}]")
    }
}

fn vector(base: &str, count: u32) -> String {
    if count == 1 {
        base.into()
    } else {
        format!("{base}{count}")
    }
}

fn signature(
    out: &mut String,
    label: &str,
    params: &[Parameter],
    interpolated: bool,
) -> Option<()> {
    out.push_str(&format!("struct {label} {{\n"));
    let mut sorted: Vec<_> = params.iter().collect();
    sorted.sort_by_key(|p| (p.register, p.mask.trailing_zeros()));
    for (i, p) in sorted.into_iter().enumerate() {
        if !identifier(p.name) {
            return None;
        }
        let ty = vector(
            ["", "uint", "int", "float"].get(p.kind as usize)?,
            p.mask.count_ones(),
        );
        let modifier =
            if interpolated && p.kind != 3 && !p.name.to_ascii_lowercase().starts_with("sv_") {
                "nointerpolation "
            } else {
                ""
            };
        let index = if p.index == 0
            && p.name.to_ascii_lowercase().starts_with("sv_")
            && !p.name.eq_ignore_ascii_case("SV_Target")
        {
            String::new()
        } else {
            p.index.to_string()
        };
        out.push_str(&format!("    {modifier}{ty} v{i} : {}{index};\n", p.name));
    }
    out.push_str("};\n\n");
    Some(())
}

fn short(data: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?) as u32)
}

struct Field {
    ty: String,
    suffix: String,
    size: u32,
    aligned: bool,
}

fn field(t: &[u8]) -> Option<Field> {
    let base = match short(t, 2)? {
        1 => "bool",
        2 => "int",
        3 => "float",
        19 => "uint",
        _ => return None,
    };
    let (rows, cols, n) = (short(t, 4)?, short(t, 6)?, short(t, 8)?);
    if !(1..=4).contains(&rows) || !(1..=4).contains(&cols) || n > 4096 {
        return None;
    }
    let (ty, size, aligned) = match short(t, 0)? {
        0 if rows == 1 && cols == 1 => (base.into(), 4, false),
        1 if rows == 1 => (vector(base, cols), cols * 4, false),
        2 => (
            format!("row_major {base}{rows}x{cols}"),
            (rows - 1) * 16 + cols * 4,
            true,
        ),
        3 => (
            format!("column_major {base}{rows}x{cols}"),
            (cols - 1) * 16 + rows * 4,
            true,
        ),
        _ => return None,
    };
    Some(Field {
        ty,
        suffix: array(n),
        size: size + n.saturating_sub(1) * size.next_multiple_of(16),
        aligned: aligned || n > 0,
    })
}

fn structure(data: &[u8], t: &[u8], ty: String, defs: &mut String) -> Option<Field> {
    if short(t, 8)? != 0 {
        return None;
    }
    let count = short(t, 10)? as usize;
    if !(1..=256).contains(&count) {
        return None;
    }
    let members = data.get(word(t, 12)? as usize..)?.get(..count * 12)?;
    defs.push_str(&format!("struct {ty} {{\n"));
    let mut end = 0u32;
    for m in members.as_chunks::<12>().0 {
        let id = name(data, m)?;
        let f = field(data.get(word(m, 4)? as usize..)?)?;
        // Struct members cannot have packoffset. Verify HLSL's implicit packing.
        if f.aligned || end % 16 + f.size > 16 {
            end = end.next_multiple_of(16);
        }
        if !identifier(id) || word(m, 8)? != end || f.size > 65536 {
            return None;
        }
        end += f.size;
        defs.push_str(&format!("    {} {id}{};\n", f.ty, f.suffix));
    }
    defs.push_str("};\n");
    Some(Field {
        ty,
        size: end,
        aligned: true,
        suffix: String::new(),
    })
}

fn buffer(data: &[u8], model: u8, b: &Binding) -> Option<String> {
    if !identifier(b.name) {
        return None;
    }
    let record = records(data, data, 24, 28)?.find(|r| name(data, r) == Some(b.name))?;
    let stride = if model == 0x50 { 40 } else { 24 };
    let vars = records(data, &record[4..], stride, 28)?;
    let mut defs = String::new();
    let mut body = format!("cbuffer {} : register(b{}) {{\n", b.name, b.slot);
    let mut end = 0;
    for (i, v) in vars.enumerate() {
        let id = name(data, v)?;
        let offset = word(v, 4)?;
        let t = data.get(word(v, 16)? as usize..)?;
        let f = if short(t, 0)? == 5 {
            structure(data, t, format!("SeaType{}_{}", b.slot, i), &mut defs)?
        } else {
            field(t)?
        };
        if !identifier(id)
            || offset < end
            || offset % 4 != 0
            || f.size != word(v, 8)?
            || offset % 16 != 0 && (f.aligned || offset % 16 + f.size > 16)
            || defs.len() > LIMIT
        {
            return None;
        }
        end = offset.checked_add(f.size)?;
        if end > b.size {
            return None;
        }
        let lane = ["", ".y", ".z", ".w"][(offset % 16 / 4) as usize];
        body.push_str(&format!(
            "    {} {id}{} : packoffset(c{}{lane});\n",
            f.ty,
            f.suffix,
            offset / 16
        ));
    }
    if end.next_multiple_of(16) != b.size {
        return None;
    }
    defs.push_str(&body);
    defs.push_str("};\n\n");
    Some(defs)
}

impl Shader<'_> {
    pub fn skeleton(&self) -> Result<String, String> {
        let mut out = String::new();
        for (b, r) in self.bindings.iter().zip(
            records(self.reflection, &self.reflection[8..], 32, 28).ok_or("invalid bindings")?,
        ) {
            let slot = b.slot;
            if b.kind == 0 {
                if b.size == 0 || b.size > 65536 || b.size % 16 != 0 || b.count != 1 {
                    return Err("invalid constant buffer size".into());
                }
                if let Some(text) = buffer(self.reflection, self.model, b) {
                    out.push_str(&text);
                } else {
                    out.push_str(&format!(
                        "// Fallback: unsupported name or layout at b{slot}.
cbuffer SeaBuffer{slot} : register(b{slot}) {{
    float4 seaData{slot}[{}] : packoffset(c0);
}};

",
                        b.size / 16
                    ));
                }
            } else {
                let ty = match b.kind {
                    3 if r[28] & 2 != 0 => "SamplerComparisonState".into(),
                    3 => "SamplerState".into(),
                    2 => {
                        let dim = match b.dimension {
                            1 => "Buffer",
                            2 => "Texture1D",
                            3 => "Texture1DArray",
                            4 => "Texture2D",
                            5 => "Texture2DArray",
                            8 => "Texture3D",
                            9 => "TextureCube",
                            10 => "TextureCubeArray",
                            _ => return Err("unsupported texture dimension".into()),
                        };
                        let sample = match b.sample {
                            3 => "int",
                            4 => "uint",
                            5 => "float",
                            _ => return Err("unsupported sample type".into()),
                        };
                        format!("{dim}<{sample}4>")
                    }
                    5 if b.samples > 0 && b.samples <= 2048 && b.samples % 4 == 0 => {
                        out.push_str(&format!(
                            "struct SeaElement{slot} {{ uint words[{}]; }};\n",
                            b.samples / 4
                        ));
                        format!("StructuredBuffer<SeaElement{slot}>")
                    }
                    _ => return Err("unsupported resource".into()),
                };
                let prefix = b.prefix();
                let id = if identifier(b.name) {
                    b.name.to_owned()
                } else {
                    format!("sea_{prefix}{slot}")
                };
                let suffix = if b.count > 1 {
                    array(b.count)
                } else {
                    String::new()
                };
                out.push_str(&format!("{ty} {id}{suffix} : register({prefix}{slot});\n"));
            }
            if out.len() > LIMIT {
                return Err("skeleton exceeds 1 MiB".into());
            }
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let input = if self.inputs.is_empty() {
            ""
        } else {
            signature(&mut out, "Input", &self.inputs, self.stage == Stage::Ps)
                .ok_or("invalid input semantic")?;
            "Input input"
        };
        if self.outputs.is_empty() {
            out.push_str(&format!("void main({input}) {{}}\n"));
        } else {
            signature(&mut out, "Output", &self.outputs, self.stage == Stage::Vs)
                .ok_or("invalid output semantic")?;
            out.push_str(&format!(
                "Output main({input}) {{\n    return (Output)0;\n}}\n"
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_offsets_and_fallback() {
        // A float2 at byte 20 in an SM5 variable record.
        let mut data: Vec<u8> = [
            1u32, 28, 0, 0, 0, 0, 0, 104, 1, 52, 32, 0, 0, 109, 20, 8, 0, 92, 0, 0, 0, 0, 0,
            0x30001, 0x20001, 0,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        data.extend(b"Work\0uv\0");
        let binding = Binding {
            name: "Work",
            kind: 0,
            sample: 0,
            dimension: 0,
            samples: 0,
            slot: 3,
            count: 1,
            size: 32,
        };
        let text = buffer(&data, 0x50, &binding).unwrap();
        assert!(text.contains("cbuffer Work : register(b3)"));
        assert!(text.contains("float2 uv : packoffset(c1.y);"));
        for i in 0..data.len() {
            assert!(buffer(&data[..i], 0x50, &binding).is_none());
        }
        data[109] = b'$';
        assert!(buffer(&data, 0x50, &binding).is_none());
        data[109] = b'u';
        data[94] = 255;
        assert!(buffer(&data, 0x50, &binding).is_none());
        assert!(!identifier("float4"));
        assert!(!identifier("1test"));
    }
}
