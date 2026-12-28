use super::*;
use Stage::{Ps, Vs};

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn signature(name: &str, register: u32, mask: u32) -> Vec<u8> {
    let mut data = words(&[1, 8, 32, 0, 0, 3, register, mask]);
    data.extend(name.as_bytes());
    data.resize((data.len() + 1).next_multiple_of(4), 0);
    data
}

fn seal(data: &mut [u8]) {
    let hash = checksum::checksum(&data[20..]);
    data[4..20].copy_from_slice(&hash);
}

fn shader(stage: Stage, register: u32) -> Vec<u8> {
    let (token, input, output) = match stage {
        Vs => (
            0x10050,
            signature("POSITION", 0, 0xf0f),
            signature("UV", register, 3),
        ),
        Ps => (
            0x50,
            signature("UV", register, 0x303),
            signature("SV_Target", 0, 15),
        ),
    };
    container(token, input, output)
}

fn container(token: u32, input: Vec<u8>, output: Vec<u8>) -> Vec<u8> {
    let mut rdef = words(&[
        1, 28, 2, 52, 0, 0, 0, 116, 0, 0, 16, 0, 0, 116, 0, 0, 0, 0, 0, 1, 0, 120, 2, 5, 4, 0, 1,
        1, 0,
    ]);
    rdef.extend(b"cb0\0tex\0");
    let mut bytes = b"DXBC".to_vec();
    bytes.extend(words(&[0, 0, 0, 0, 1, 0, 4, 0, 0, 0, 0]));
    for (i, (tag, chunk)) in [
        (b"RDEF", rdef),
        (b"ISGN", input),
        (b"OSGN", output),
        (b"SHEX", words(&[token, 3, 0x0100003e])),
    ]
    .into_iter()
    .enumerate()
    {
        let pos = bytes.len() as u32;
        bytes[32 + i * 4..36 + i * 4].copy_from_slice(&pos.to_le_bytes());
        bytes.extend(tag);
        bytes.extend((chunk.len() as u32).to_le_bytes());
        bytes.extend(chunk);
    }
    let size = bytes.len() as u32;
    bytes[24..28].copy_from_slice(&size.to_le_bytes());
    seal(&mut bytes);
    bytes
}

fn edit(bytes: &[u8], tag: &[u8; 4], at: usize, value: u32) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let start = bytes.windows(4).position(|b| b == tag).unwrap() + 8 + at;
    out[start..start + 4].copy_from_slice(&value.to_le_bytes());
    seal(&mut out);
    out
}

#[test]
fn damage_and_truncation() {
    let valid = shader(Vs, 0);
    dxbc::read(&valid).unwrap();
    for i in 0..valid.len() {
        assert!(dxbc::read(&valid[..i]).is_err());
        let mut damaged = valid.clone();
        damaged[i] ^= 255;
        assert!(dxbc::read(&damaged).is_err());
        seal(&mut damaged);
        let _ = dxbc::read(&damaged).and_then(|s| s.skeleton());
    }
    let mut long = valid.clone();
    long.push(0);
    assert!(dxbc::read(&long).is_err());
    assert!(dxbc::read(&vec![0; LIMIT + 1]).is_err());
    for (tag, at) in [
        (b"DXBC", 24),
        (b"ISGN", 0),
        (b"OSGN", 8),
        (b"RDEF", 12),
        (b"SHEX", 4),
    ] {
        assert!(dxbc::read(&edit(&valid, tag, at, u32::MAX)).is_err());
    }
    let mut stripped = valid;
    stripped[48..52].copy_from_slice(b"PRIV");
    seal(&mut stripped);
    assert!(
        dxbc::read(&stripped)
            .err()
            .unwrap()
            .contains("without stripping")
    );
}

#[test]
fn checks_both_interfaces_and_resources() {
    let (v, p) = (shader(Vs, 0), shader(Ps, 0));
    let original = (&v[..], &p[..]);
    check(original, original).unwrap();
    assert!(check(original, (&p, &v)).is_err());
    assert!(check(original, (&v, &[])).is_err());
    for (tag, at, value) in [
        (b"ISGN", 12, 1),
        (b"ISGN", 20, 1),
        (b"ISGN", 24, 1),
        (b"ISGN", 28, 0x707),
        (b"OSGN", 12, 1),
        (b"OSGN", 24, 1),
        (b"SHEX", 0, 0x51),
        (b"RDEF", 40, 32),
        (b"RDEF", 88, 5),
        (b"RDEF", 92, 3),
        (b"RDEF", 96, 5),
        (b"RDEF", 104, 104),
        (b"RDEF", 108, 2),
    ] {
        assert!(
            check(original, (&v, &edit(&p, tag, at, value))).is_err(),
            "{tag:?} {at}"
        );
    }
    assert!(check(original, (&edit(&v, b"ISGN", 12, 1), &p)).is_err());
    assert!(check(original, (&edit(&v, b"OSGN", 28, 0x203), &p)).is_err());
    check(original, (&v, &edit(&p, b"RDEF", 40, 8))).unwrap();
    let shifted = shader(Ps, 1);
    check((&v, &shifted), (&v, &shifted)).unwrap();
    assert!(check((&v, &shifted), (&v, &shader(Ps, 2))).is_err());
}

fn base(ps: Vec<u8>) -> Vec<u8> {
    fsop::write(&[fsop::Shader {
        name: "Test".into(),
        vs: shader(Vs, 0),
        ps,
    }])
    .unwrap()
}

#[test]
fn pack_with_one_half() {
    let data = base(vec![]);
    for i in 0..data.len() {
        assert!(fsop::read(&data[..i]).is_err());
    }
    assert!(fsop::read(&[&data[..], &data].concat()).is_err());
    assert_eq!(fsop::write(&fsop::read(&data).unwrap()).unwrap(), data);
    let (out, errors) = merge(&data, &[("Test", Ps, &shader(Ps, 0), "a")]).unwrap();
    assert_eq!(out, data);
    assert_eq!(errors.len(), 1);
}

#[test]
fn merge_checks_the_new_pair_and_keeps_the_first_that_passes() {
    let data = base(shader(Ps, 0));
    let (v, p) = (shader(Vs, 1), shader(Ps, 1));
    let (out, errors) = merge(
        &data,
        &[
            ("test", Vs, &v, "unknown"),
            ("Test", Ps, b"bad", "broken"),
            ("Test", Vs, &v, "first"),
            ("Test", Ps, &p, "second"),
            ("Test", Vs, &shader(Vs, 0), "late"),
        ],
    )
    .unwrap();
    assert_eq!(fsop::read(&out).unwrap()[0].pair(), (&v[..], &p[..]));
    assert_eq!(errors.len(), 3);
    for label in ["unknown", "broken", "late"] {
        assert!(errors.iter().any(|s| s.starts_with(label)));
    }
    let (out, errors) = merge(&data, &[("Test", Vs, &v, "alone")]).unwrap();
    assert_eq!(out, data);
    assert_eq!(errors.len(), 1);
}

fn check_packing(info: &Shader, text: &str) {
    // Without FXC, replay packing from the printed types. VS inputs each get
    // a register, varyings share lanes, and SV_Target picks its own register.
    // The generator checks struct offsets and variable sizes against RDEF.
    for (label, params) in [("Input", &info.inputs), ("Output", &info.outputs)] {
        if params.is_empty() {
            continue;
        }
        let fields = text
            .split_once(&format!("struct {label} {{\n"))
            .unwrap()
            .1
            .split_once("};")
            .unwrap()
            .0;
        let mut reg = 0;
        let mut lane = 0;
        assert_eq!(fields.lines().count(), params.len());
        for (line, p) in fields.lines().zip(params) {
            let (decl, semantic) = line.trim_end_matches(';').split_once(" : ").unwrap();
            let ty = decl
                .trim()
                .trim_start_matches("nointerpolation ")
                .split_once(' ')
                .unwrap()
                .0;
            let n = ty
                .strip_prefix(["", "uint", "int", "float"][p.kind as usize])
                .unwrap();
            let n = if n.is_empty() {
                1
            } else {
                n.parse::<u32>().unwrap()
            };
            assert!(
                semantic == format!("{}{}", p.name, p.index) || p.index == 0 && semantic == p.name
            );
            if p.register == u32::MAX {
                continue;
            }
            if lane + n > 4 || lane > 0 && p.name == "SV_IsFrontFace" {
                reg += 1;
                lane = 0;
            }
            if info.stage == Ps && label == "Output" {
                reg = p.index;
            }
            assert_eq!(
                (reg, ((1u8 << n) - 1) << lane),
                (p.register, p.mask),
                "{label} {params:?}"
            );
            lane = if info.stage == Vs && label == "Input" {
                4
            } else {
                lane + n
            };
        }
    }
}

#[test]
#[ignore = "needs SEA_GAME"]
fn original_packs() {
    let root = std::env::var_os("SEA_GAME").unwrap();
    let mut file =
        std::fs::File::open(std::path::Path::new(&root).join("Data/dt00_x64.cpk")).unwrap();
    let mut count = 0;
    let mut halves = 0;
    let mut fallback = 0;
    for name in PACKS {
        let bytes = pack(&mut file, name).unwrap();
        let shaders = fsop::read(&bytes).unwrap();
        assert!(fsop::write(&shaders).unwrap() == bytes);
        for shader in shaders {
            check(shader.pair(), shader.pair())
                .unwrap_or_else(|e| panic!("{name}/{}: {e}", shader.name));
            for bytes in [&shader.vs, &shader.ps] {
                let info = dxbc::read(bytes).unwrap();
                let text = info
                    .skeleton()
                    .unwrap_or_else(|e| panic!("{name}/{}: {e}", shader.name));
                check_packing(&info, &text);
                for b in &info.bindings {
                    let prefix = if b.kind == 0 { "b" } else { b.prefix() };
                    assert!(text.contains(&format!("register({prefix}{})", b.slot)));
                }
                fallback += text.matches("// Fallback").count();
                halves += 1;
            }
            count += 1;
        }
    }
    println!("{halves} halves, {fallback} constant buffers needed fallback");
    assert_eq!(fallback, 1);
    assert_eq!(halves, 2128);
    assert_eq!(count, 1064);
}

#[test]
fn hardware_inputs_and_depth() {
    let vs = shader(Vs, 0);
    let ps = shader(Ps, 0);
    let v = container(
        0x10040,
        signature("SV_VertexID", 0, 0x101),
        signature("UV", 0, 3),
    );
    let p = container(
        0x41,
        signature("SV_IsFrontFace", 1, 0x101),
        signature("SV_Target", 0, 15),
    );
    check((&vs, &ps), (&v, &p)).unwrap();
    let depth = container(
        0x50,
        signature("UV", 0, 0x303),
        signature("SV_Depth", u32::MAX, 1),
    );
    let none = container(0x50, signature("UV", 0, 0x303), words(&[0, 8]));
    assert!(check((&vs, &none), (&vs, &depth)).is_err());
    check((&vs, &depth), (&vs, &none)).unwrap();
}
