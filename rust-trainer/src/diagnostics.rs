use crate::memory::{Memory, TrainerResult};
use crate::unreal::{GameObject, GameProperty, Unreal};
use std::collections::{HashMap, HashSet};
use std::io::Write;

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02X}");
    }
    out
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn matches_willie_interest(name: &str) -> bool {
    const TERMS: &[&str] = &[
        "stamina",
        "exhaust",
        "temper",
        "fatigue",
        "recover",
        "rest",
        "heat",
        "cold",
        "player",
        "controller",
        "muscle",
        "strength",
        "morph",
        "physique",
        "fat",
        "body",
        "scale",
        "height",
        "mass",
        "weight",
        "character",
        "willie",
    ];
    TERMS.iter().any(|t| contains_ci(name, t))
}

fn matches_type_interest(name: &str) -> bool {
    const TERMS: &[&str] = &[
        "reputation",
        "exhaustion",
        "temperature",
        "tournament",
        "fatigue",
        "muscle",
        "strength",
        "morph",
        "physique",
        "fatness",
        "body size",
        "bodysize",
        "body scale",
        "bodyscale",
        "body type",
        "bodytype",
    ];
    TERMS.iter().any(|t| contains_ci(name, t))
}

fn format_prop_value(
    unreal: &mut Unreal,
    obj: &GameObject,
    p: &GameProperty,
) -> TrainerResult<String> {
    let addr = obj.address + p.offset as usize;
    Ok(match p.kind.as_str() {
        "DoubleProperty" => format!("{}", unreal.memory.read_val::<f64>(addr)?),
        "FloatProperty" => format!("{}", unreal.memory.read_val::<f32>(addr)?),
        "IntProperty" => format!("{}", unreal.memory.read_val::<i32>(addr)?),
        "BoolProperty" | "ByteProperty" | "EnumProperty" => {
            to_hex(&unreal.memory.read_bytes(addr, p.size.max(0) as usize)?)
        }
        "ObjectProperty" => {
            let ptr = unreal.memory.read_val::<i64>(addr)? as usize;
            unreal.object_name(ptr)?
        }
        _ if p.size <= 80 && p.size >= 0 => {
            to_hex(&unreal.memory.read_bytes(addr, p.size as usize)?)
        }
        _ => String::new(),
    })
}

pub fn inspect(log: &mut dyn Write) -> TrainerResult<()> {
    let memory = Memory::open(false)?;
    let mut unreal = Unreal::discover(memory, false)?;
    let all = unreal.all_objects(true)?;

    let mut fields: Vec<GameProperty> = Vec::new();
    let mut seen_meta = HashSet::new();
    for o in &all {
        if (o.name == "GI_Settings_C" || o.name == "Willie_BP_C")
            && unreal.object_name(o.class)? == "BlueprintGeneratedClass"
        {
            for p in unreal.properties(o.address)? {
                if matches!(
                    p.name.as_str(),
                    "Reputation on Rank"
                        | "Exhaustion"
                        | "Temperature"
                        | "Muscle Power"
                        | "Muscle Rate"
                ) && seen_meta.insert(p.metadata)
                {
                    fields.push(p);
                }
            }
        }
    }

    let object_names: HashMap<usize, String> =
        all.iter().map(|o| (o.address, o.name.clone())).collect();

    for obj in &all {
        let kind = unreal.object_name(obj.class)?;
        if kind == "Function" {
            let header = unreal.memory.read_bytes(obj.address + 0x60, 16)?;
            let count = i32::from_le_bytes(header[8..12].try_into().unwrap());
            if count > 0 && count < 2_000_000 {
                let script_ptr = i64::from_le_bytes(header[0..8].try_into().unwrap()) as usize;
                let script = unreal.memory.read_bytes(script_ptr, count as usize)?;

                if obj.name == "Muscle Motor" || obj.name == "Generate Random Combat Event" {
                    let mut prop_names = HashMap::new();
                    for p in unreal.properties(obj.address)? {
                        prop_names.entry(p.metadata).or_insert(p.name);
                    }
                    for p in unreal.properties(obj.outer)? {
                        prop_names.entry(p.metadata).or_insert(p.name);
                    }
                    for f in &fields {
                        prop_names.entry(f.metadata).or_insert_with(|| f.name.clone());
                    }
                    let outer_name = unreal.object_name(obj.outer)?;
                    if obj.name == "Muscle Motor" {
                        let _ = writeln!(log, "MUSCLE-MOTOR {outer_name} script {}", to_hex(&script));
                    } else {
                        let _ = writeln!(log, "GENERATOR {outer_name} script {}", to_hex(&script));
                    }
                    for j in 0..=script.len().saturating_sub(8) {
                        let ptr = i64::from_le_bytes(script[j..j + 8].try_into().unwrap()) as usize;
                        if let Some(pname) = prop_names.get(&ptr) {
                            let tag = if obj.name == "Muscle Motor" {
                                "MOTOR FIELD"
                            } else {
                                "GEN FIELD"
                            };
                            let _ = writeln!(log, " {tag} {j:X}: {pname}");
                        }
                        if let Some(oname) = object_names.get(&ptr) {
                            let tag = if obj.name == "Muscle Motor" {
                                "MOTOR CALL"
                            } else {
                                "GEN CALL"
                            };
                            let _ = writeln!(log, " {tag} {j:X}: {oname}");
                        }
                        if obj.name != "Muscle Motor"
                            && script[j] == 0x1d
                            && j + 5 <= script.len()
                        {
                            let val = i32::from_le_bytes(script[j + 1..j + 5].try_into().unwrap());
                            let _ = writeln!(log, " GEN INT {j:X}: {val}");
                        }
                    }
                }

                for field in &fields {
                    let needle = (field.metadata as i64).to_le_bytes();
                    let mut start = 0usize;
                    while start < script.len() {
                        let Some(rel) = script[start..]
                            .windows(8)
                            .position(|w| w == needle)
                        else {
                            break;
                        };
                        let at = start + rel;
                        let from = at.saturating_sub(70);
                        let to = (at + 100).min(script.len());
                        let outer_name = unreal.object_name(obj.outer)?;
                        let _ = writeln!(
                            log,
                            "REFERENCE {} in {outer_name}.{} at {at:X} of {count:X}: {}",
                            field.name,
                            obj.name,
                            to_hex(&script[from..to])
                        );
                        start = at + 8;
                    }
                }
            }

            if contains_ci(&obj.name, "reput")
                || contains_ci(&obj.name, "tourn")
                || contains_ci(&obj.name, "temper")
                || contains_ci(&obj.name, "exhaust")
            {
                let outer_name = unreal.object_name(obj.outer)?;
                let _ = writeln!(
                    log,
                    "FUNCTION {} {:X} outer={outer_name}",
                    obj.name, obj.address
                );
                let _ = writeln!(log, "{}", to_hex(&unreal.memory.read_bytes(obj.address + 0x58, 0x60)?));
            }
        }

        let is_target_object = matches!(
            kind.as_str(),
            "Willie_BP_C" | "GI_Settings_C" | "SG_GameProgress_C"
        ) || contains_ci(&kind, "tourn")
            || contains_ci(&kind, "rank");
        if !is_target_object {
            continue;
        }

        let outer_name = unreal.object_name(obj.outer)?;
        let _ = writeln!(
            log,
            "OBJECT {kind} {} {:X} outer={outer_name}",
            obj.name, obj.address
        );
        for p in unreal.properties(obj.class)? {
            if kind == "Willie_BP_C" && !matches_willie_interest(&p.name) {
                continue;
            }
            let value = format_prop_value(&mut unreal, obj, &p)?;
            let bool_layout = if p.kind == "BoolProperty" {
                format!(
                    " bool={}",
                    to_hex(&unreal.memory.read_bytes(p.metadata + 0x70, 4)?)
                )
            } else {
                String::new()
            };
            let _ = writeln!(
                log,
                " {:X} {} {} [{}] = {} meta={:X}{}",
                p.offset, p.kind, p.name, p.size, value, p.metadata, bool_layout
            );
            if p.kind == "StructProperty"
                && (contains_ci(&p.name, "rank")
                    || contains_ci(&p.name, "reput")
                    || contains_ci(&p.name, "character")
                    || contains_ci(&p.name, "body")
                    || contains_ci(&p.name, "appearance")
                    || contains_ci(&p.name, "physique"))
            {
                let structure = unreal.memory.read_val::<i64>(p.metadata + 0x70)? as usize;
                for member in unreal.properties(structure)? {
                    let member_val = if member.kind == "DoubleProperty" {
                        format!(
                            " = {}",
                            unreal.memory.read_val::<f64>(
                                obj.address + p.offset as usize + member.offset as usize
                            )?
                        )
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        log,
                        "   MEMBER {:X} {} {} [{}]{}",
                        member.offset, member.kind, member.name, member.size, member_val
                    );
                }
            }
        }
    }

    for t in &all {
        if unreal.object_name(t.class)? != "BlueprintGeneratedClass" {
            continue;
        }
        let matches: Vec<_> = unreal
            .properties(t.address)?
            .into_iter()
            .filter(|p| matches_type_interest(&p.name))
            .collect();
        if matches.is_empty() {
            continue;
        }
        let _ = writeln!(log, "TYPE {} {:X}", t.name, t.address);
        for p in matches {
            let _ = writeln!(log, " {:X} {} {} [{}]", p.offset, p.kind, p.name, p.size);
        }
    }

    let mut match_objs = Vec::new();
    for o in &all {
        if matches!(
            unreal.object_name(o.class).as_deref(),
            Ok("BP_HalfSwordGameMode_C" | "AI_BP_C" | "Willie_BP_C")
        ) {
            match_objs.push(o);
            if match_objs.len() >= 24 {
                break;
            }
        }
    }
    for obj in match_objs {
        let kind = unreal.object_name(obj.class)?;
        let outer_name = unreal.object_name(obj.outer)?;
        let _ = writeln!(
            log,
            "MATCH-CONTROL {kind} {} {:X} outer={outer_name}",
            obj.name, obj.address
        );
        for p in unreal.properties(obj.class)? {
            let include = kind == "BP_HalfSwordGameMode_C"
                || kind == "AI_BP_C"
                || matches!(
                    p.name.as_str(),
                    "Invulnerable"
                        | "Give Up"
                        | "Vertex Paint Saving Initiated"
                        | "Spawn On Death Blood Emitter"
                        | "Health"
                        | "Head Health"
                        | "Neck Health"
                        | "Heart Health"
                        | "Consciousness"
                        | "Consciousness Cap"
                        | "Match Won (Player)"
                );
            if !include {
                continue;
            }
            let value = format_prop_value(&mut unreal, obj, &p)?;
            let _ = writeln!(
                log,
                " {:X} {} {} [{}] = {} meta={:X}",
                p.offset, p.kind, p.name, p.size, value, p.metadata
            );
        }
    }

    Ok(())
}
