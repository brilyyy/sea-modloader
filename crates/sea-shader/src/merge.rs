use crate::{Stage, compatible, fsop, link, parse};

/// One pack, exact names without the pack prefix or stage suffix, in mod order.
pub type Replacement<'a> = (&'a str, Stage, &'a [u8], &'a str);

pub fn merge(base: &[u8], replacements: &[Replacement]) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut shaders = fsop::read(base)?;
    let mut reasons = Vec::new();
    let mut groups = std::collections::HashMap::<_, Vec<_>>::new();
    for &(name, stage, bytes, label) in replacements {
        groups.entry(name).or_default().push((stage, bytes, label));
    }
    for shader in &mut shaders {
        let Some(group) = groups.remove(shader.name.as_str()) else {
            continue;
        };
        let vs = parse(&shader.vs, Stage::Vs)?;
        let ps = parse(&shader.ps, Stage::Ps)?;
        let mut choices = Vec::new();
        for (stage, bytes, label) in group {
            let original = if stage == Stage::Vs { &vs } else { &ps };
            let candidate = parse(bytes, stage).and_then(|new| {
                let new = new.ok_or("empty shader")?;
                compatible(original.as_ref().ok_or("stage absent in base pack")?, &new)?;
                Ok(new)
            });
            match candidate {
                Ok(new) => choices.push((new, bytes, label)),
                Err(e) => reasons.push(format!("{label}: {e}")),
            }
        }
        // Try the first candidate with each partner before falling back to its original partner.
        let mut winners = Vec::new();
        for (i, (new, _, label)) in choices.iter().enumerate() {
            if let (Some(v), Some(p)) = (&vs, &ps) {
                let test = |other| {
                    if new.stage == Stage::Vs {
                        link(new, other, v, p)
                    } else {
                        link(other, new, v, p)
                    }
                };
                if let Some(j) = (i + 1..choices.len()).find(|&j| {
                    let other = &choices[j].0;
                    other.stage != new.stage && test(other).is_ok()
                }) {
                    winners.push(j);
                } else if let Err(e) = test(if new.stage == Stage::Vs { p } else { v }) {
                    reasons.push(format!("{label}: {e}"));
                    continue;
                }
            }
            winners.push(i);
            break;
        }
        for (i, (new, bytes, label)) in choices.iter().enumerate() {
            if winners.contains(&i) {
                match new.stage {
                    Stage::Vs => shader.vs = bytes.to_vec(),
                    Stage::Ps => shader.ps = bytes.to_vec(),
                }
            } else if winners.last().is_some_and(|&first| i > first) {
                if let Some(&winner) = winners.iter().find(|&&j| choices[j].0.stage == new.stage) {
                    reasons.push(format!(
                        "{label}: already supplied by {}",
                        choices[winner].2
                    ));
                } else {
                    reasons.push(format!(
                        "{label}: inputs and outputs do not match the selected pair"
                    ));
                }
            }
        }
    }
    for group in groups.into_values() {
        for (_, _, label) in group {
            reasons.push(format!("{label}: no shader with this exact name"));
        }
    }
    Ok((fsop::write(&shaders)?, reasons))
}
