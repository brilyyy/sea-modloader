use super::*;

fn check_file(plain: &[u8]) -> Result<bool> {
    let menu = Menu::read(plain)?;
    let mut changes: Vec<_> = menu.movies.iter().map(|_| BTreeMap::new()).collect();
    let rebuilt = menu.build(&changes)?;
    if plain != rebuilt {
        return Err(format!(
            "round trip {} -> {}, first difference {:?}",
            plain.len(),
            rebuilt.len(),
            plain.iter().zip(&rebuilt).position(|(a, b)| a != b)
        ));
    }
    for (mi, m) in menu.movies.iter().enumerate() {
        for (ci, c) in m.clips.iter().enumerate() {
            if let Some(place) = c.places.iter().find(|p| p.editable()) {
                let id = if ci == 0 {
                    "root".to_owned()
                } else {
                    format!("#{}", c.id)
                };
                let target = format!("{}:{id}/@{}", m.name, place.key.0);
                let (new, reasons) = edit(
                    plain,
                    &[Edit {
                        label: "test",
                        target: &target,
                        action: Action::Move(1., -2.),
                    }],
                )?;
                assert!(reasons.is_empty(), "{reasons:?}");
                let verify = |new: &[u8], whole_depth: bool| -> Result<()> {
                    let after = Menu::read(new)?;
                    assert_eq!(menu.movies.len(), after.movies.len());
                    for (i, (a, b)) in menu.movies.iter().zip(&after.movies).enumerate() {
                        assert_eq!(a.clips.len(), b.clips.len());
                        for (j, (u, v)) in a.clips.iter().zip(&b.clips).enumerate() {
                            assert_eq!(u.places.len(), v.places.len());
                            for (p, q) in u.places.iter().zip(&v.places) {
                                let changed = (i, j, p.key.0) == (mi, ci, place.key.0)
                                    && (whole_depth || p.key == place.key)
                                    && p.editable();
                                assert_eq!(p.rotation, q.rotation);
                                if !changed {
                                    assert_eq!(a.raw(p), b.raw(q));
                                }
                                let [x, y] = p.pos;
                                assert_eq!(q.pos, if changed { [x + 20, y - 40] } else { [x, y] });
                                assert_eq!(
                                    (p.key, p.scale, a.name_of(p)),
                                    (q.key, q.scale, b.name_of(q))
                                );
                            }
                        }
                    }
                    Ok(())
                };
                verify(&new, true)?;
                // A depth can be reused by several anonymous objects. Also
                // exercise the writer on just one depth/number pair there.
                if c.places
                    .iter()
                    .any(|p| p.key.0 == place.key.0 && p.key != place.key)
                {
                    for p in c
                        .places
                        .iter()
                        .filter(|p| p.key == place.key && p.editable())
                    {
                        changes[mi].insert(
                            p.start(),
                            Changes {
                                place: p,
                                movement: Some([1., -2.]),
                                scale: None,
                            },
                        );
                    }
                    verify(&menu.build(&changes)?, false)?;
                }
                return Ok(true);
            }
        }
    }
    assert!(
        menu.movies
            .iter()
            .all(|m| m.clips.iter().all(|c| c.places.is_empty()))
    );
    Ok(false)
}

#[test]
#[ignore = "needs SEA_GAME"]
fn game_menus() {
    use std::io::{Read, Seek, SeekFrom};
    let mut checked = 0;
    let mut moved = 0;
    let mut failed = 0;
    for path in archives(Path::new(&std::env::var_os("SEA_GAME").unwrap())).unwrap() {
        let mut file = fs::File::open(&path).unwrap();
        let mut reader = file.try_clone().unwrap();
        let result = sea_shader::cpk::visit(
            &mut file,
            |dir, _| {
                dir.split_once('/')
                    .is_some_and(|(_, p)| p == "menu" || p.starts_with("menu/"))
            },
            |dir, name, e| {
                assert!(e.stored <= LIMIT as u64);
                reader.seek(SeekFrom::Start(e.offset)).unwrap();
                let mut bytes = vec![0; e.stored as usize];
                reader.read_exact(&mut bytes).unwrap();
                // Inspect the directory of large font files without expanding the payload.
                let data = if bytes.get(3..8) == Some(b"WESYS")
                    && u32::from_le_bytes(array(&bytes, 12).unwrap()) as usize > LIMIT
                {
                    let err = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
                        &bytes[16..],
                        65536,
                    )
                    .unwrap_err();
                    let off = u32::from_le_bytes(array(&err.output, 8).unwrap()) as usize;
                    assert_ne!(&err.output[off..off + 4], b"TXP2");
                    return true;
                } else {
                    txp::unpack(&bytes).unwrap()
                };
                if let Ok(off) = array::<4>(&data, 8)
                    && data
                        .get(u32::from_le_bytes(off) as usize..)
                        .is_some_and(|s| s.starts_with(b"TXP2"))
                {
                    checked += 1;
                    match check_file(&data) {
                        Ok(true) => moved += 1,
                        Ok(false) => {}
                        Err(e) => {
                            failed += 1;
                            eprintln!("{} {dir}/{name}: {e}", path.display())
                        }
                    }
                }
                true
            },
        );
        result.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    eprintln!("{checked} files, {moved} moves, {failed} errors");
    assert!(checked > 0 && moved > 0);
    assert_eq!(failed, 0);
}

fn movie() -> afp::Data {
    let mut d = afp::Data::default();
    fn words(d: &mut afp::Data, values: &[u32]) {
        for v in values {
            d.push(&v.to_be_bytes())
        }
    }
    fn halves(d: &mut afp::Data, values: &[u16]) {
        for v in values {
            d.push(&v.to_be_bytes())
        }
    }
    words(&mut d, &[0xc1d0b20b, 0]);
    halves(&mut d, &[512, 0]);
    words(&mut d, &[59, 0, 0, 61440, 0]);
    halves(&mut d, &[0, 0]);
    words(&mut d, &[84, 64, 64, 0, 16, 64, 72]);
    halves(&mut d, &[0, 1, 3, 4]);
    words(&mut d, &[1, 0, 4]);
    halves(&mut d, &[0, 0]);
    words(&mut d, &[0, 1, 24, 24, 24]);
    let sprite = d.bytes.len();
    words(&mut d, &[0]);
    halves(&mut d, &[1, 3]);
    words(&mut d, &[8]);
    halves(&mut d, &[0, 0]);
    words(&mut d, &[0, 4, 24, 24, 24]);
    words(&mut d, &[0x7f << 22 | 12, 0x22]);
    halves(&mut d, &[5, 1, 2, 12]);
    words(&mut d, &[0x7f << 22 | 8, 1]);
    halves(&mut d, &[5, 1]);
    words(&mut d, &[0x7f << 22 | 28, 0xc2405]);
    halves(&mut d, &[5, 1]);
    words(&mut d, &[100, 40, 0x12345678]);
    halves(&mut d, &[16384, 8192, 4096, 2048]);
    words(&mut d, &[0x3ff << 22 | 4, 123]);
    let end = d.bytes.len();
    put(&mut d.bytes, sprite, 0x79 << 22 | (end - sprite - 4)).unwrap();
    put(&mut d.bytes, 48, end).unwrap();
    put(&mut d.bytes, 4, end + 16).unwrap();
    for (i, b) in b"\0\0\0\0Panel\0\0\0box\0".iter().enumerate() {
        d.bytes.push(b.wrapping_add(128 + i as u8));
        d.widths.push(0);
    }
    d
}

fn fixture(count: usize) -> Vec<u8> {
    let d = movie();
    let code = d.bsi().unwrap();
    let mut t = vec![0; (108 + count * 12).next_multiple_of(8)];
    t[..4].copy_from_slice(b"TXP2");
    let mut patch = |p, v| put(&mut t, p, v).unwrap();
    for (p, v) in [
        (16, 108),
        (20, 0x37fdf),
        (28, 108),
        (40, 108),
        (52, 108),
        (64, 108),
        (76, count),
        (80, 108),
    ] {
        patch(p, v)
    }
    for i in 0..count {
        let p = t.len();
        put(&mut t, 112 + i * 12, d.bytes.len()).unwrap();
        put(&mut t, 116 + i * 12, p).unwrap();
        t.extend(&d.bytes);
    }
    let shapes = t.len();
    put(&mut t, 92, shapes).unwrap();
    for field in [32, 44, 56, 68, 84, 96] {
        let map = t.len();
        let n = if field == 84 { count } else { 0 };
        put(&mut t, field, map).unwrap();
        t.resize(map + 28 + 12 * n, 0);
        t[map..map + 4].copy_from_slice(b"NAMP");
        put(&mut t, map + 16, n).unwrap();
        put(&mut t, map + 24, map + 28).unwrap();
    }
    let font = t.len();
    t.resize(font + 12, 0);
    put(&mut t, 100, font).unwrap();
    put(&mut t, font + 8, font + 12).unwrap();
    let map = be(&t, 84).unwrap();
    for i in 0..count {
        let p = t.len();
        put(&mut t, 108 + i * 12, p).unwrap();
        put(&mut t, map + 36 + 12 * i, p).unwrap();
        t.extend([b'A' + i as u8, 0, 0, 0]);
    }
    let bsi = t.len();
    put(&mut t, 72, bsi).unwrap();
    put(&mut t, 104, bsi).unwrap();
    t.resize(bsi + 12 * count, 0);
    for i in 0..count {
        let p = t.len();
        put(&mut t, bsi + 12 * i + 4, code.len()).unwrap();
        put(&mut t, bsi + 12 * i + 8, p).unwrap();
        t.extend(&code);
        t.resize(t.len().next_multiple_of(4), 0);
    }
    let size = t.len();
    put(&mut t, 12, size).unwrap();
    let mut bytes = vec![];
    for v in [1, 8, 32, size as u32, 20] {
        bytes.extend(v.to_le_bytes())
    }
    bytes.extend(b"example.apk\0");
    bytes.extend(t);
    bytes
}

#[test]
fn round_trip_and_move() {
    let plain = fixture(1);
    assert!(check_file(&plain).unwrap());
    let wrapped = txp::wrap(b"\0\x01\x01WESYS", plain.clone());
    for base in [&plain, &wrapped] {
        let (new, reasons) = edit(
            base,
            &[Edit {
                label: "a",
                target: "Panel/box",
                action: Action::Move(2., -1.),
            }],
        )
        .unwrap();
        assert!(reasons.is_empty());
        assert_eq!(new[..8], base[..8]);
        let data = txp::unpack(&new).unwrap();
        let menu = Menu::read(&data).unwrap();
        let p = &menu.movies[0].clips[1].places;
        assert_eq!(
            p.iter().map(|p| p.pos).collect::<Vec<_>>(),
            [[40, -20], [0, 0], [140, 20]]
        );
        let mut lines = vec![];
        list(&new, |s| lines.push(s.to_owned())).unwrap();
        assert!(
            lines
                .iter()
                .any(|s| s.contains("A:#3/box  @5  position 2 -1"))
        );
    }
}

#[test]
fn conflicts_and_scale() {
    use Action::*;
    for factor in [0.5, 10.] {
        let edits = [
            Edit {
                label: "a",
                target: "A:Panel/box",
                action: Move(1., 2.),
            },
            Edit {
                label: "b",
                target: "A:#3/@5",
                action: Move(2., 3.),
            },
            Edit {
                label: "b",
                target: "A:#3/@5",
                action: Scale(factor, 2. * factor),
            },
            Edit {
                label: "c",
                target: "Panel/box",
                action: Move(1., 2.),
            },
            Edit {
                label: "d",
                target: "B:Panel/missing",
                action: Move(1., 2.),
            },
        ];
        let (new, reasons) = edit(&fixture(2), &edits).unwrap();
        assert_eq!(
            reasons,
            [
                "b: A:#3/@5: already supplied by a",
                "c: Panel/box: ambiguous clip in A, B",
                "d: B:Panel/missing: object not found"
            ]
        );
        let menu = Menu::read(&new).unwrap();
        let p = &menu.movies[0].clips[1].places;
        assert_eq!(p[0].pos, [20, 40]);
        assert_eq!(p[0].scale, [factor, 2. * factor]);
        assert_eq!(p[2].scale, [0.5 * factor, 0.5 * factor]);
        assert_eq!(p[2].rotation, [0.125 * factor, 0.125 * factor]);
        assert_eq!(menu.movies[1].clips[1].places[0].pos, [0, 0]);
    }
}

#[test]
fn damaged_inputs() {
    let plain = fixture(1);
    let wrapped = txp::wrap(b"\0\x01\x01WESYS", plain.clone());
    let edits = [Edit {
        label: "a",
        target: "#3/@5",
        action: Action::Move(1., 2.),
    }];
    for mut bytes in [plain, wrapped] {
        for i in 0..bytes.len() {
            assert!(edit(&bytes[..i], &edits).is_err());
            bytes[i] ^= 255;
            let _ = edit(&bytes, &edits);
            bytes[i] ^= 255;
        }
    }
}

#[test]
fn invalid_requests_and_wrapper_limits() {
    use Action::*;
    let plain = fixture(1);
    let edits = [
        Move(f64::NAN, 0.),
        Move(0., 4097.),
        Scale(0., 1.),
        Scale(1., f64::INFINITY),
    ]
    .map(|action| Edit {
        label: "a",
        target: "Panel/box",
        action,
    });
    let (new, reasons) = edit(&plain, &edits).unwrap();
    assert_eq!(reasons.len(), edits.len());
    assert_eq!(new, plain);
    let mut wrapper = txp::wrap(b"\xff\x10\x51WESYS", plain);
    for size in [1, LIMIT as u32 + 1] {
        wrapper[12..16].copy_from_slice(&size.to_le_bytes());
        assert!(txp::unpack(&wrapper).is_err());
    }
}
