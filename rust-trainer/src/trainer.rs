use crate::memory::{GameProcessIdentity, Memory, TrainerError, TrainerResult};
use crate::options::{
    validate_career_forge, CareerForgeRequest, EnemyHandicapMode, TrainerOptions,
};
use crate::save_repair::app_dir;
use crate::unreal::{GameObject, GameProperty, Unreal};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HEALTH_NAMES: &[&str] = &[
    "Health",
    "Head Health",
    "Body Upper Health",
    "Body Lower Health",
    "Arm_R Health",
    "Arm_L Health",
    "Leg_R Health",
    "Leg_L Health",
    "Neck Health",
    "Back Health",
    "Head Health (Crush)",
];
const CONSCIOUSNESS_NAMES: &[&str] = &["Consciousness", "Consciousness Cap", "Consciousness 2 (Legs)"];
const PAIN_NAMES: &[&str] = &["Ball Pain", "Liver Pain"];
const OPTIONAL_PAIN_NAMES: &[&str] = &["Pain Lower Body", "Pain Upper Body"];
const STRENGTH_DOUBLE_NAMES: &[&str] = &[
    "Orientation Strength",
    "Angular Strength",
    "R Grab Force Limit",
    "L Grab Force Limit",
];
const STRENGTH_FLOAT_NAMES: &[&str] = &["Max Linear Force", "Max Angular Force"];
const STRENGTH_TONUS_NAMES: &[&str] = &["Upper Body Tonus", "Arm R Tonus", "Arm L Tonus"];
const LEG_ZERO_NAMES: &[&str] = &["Pain Leg R", "Pain Leg L"];
const LEG_CLEAR_BOOL_NAMES: &[&str] = &[
    "Leg R Broken",
    "Leg L Broken",
    "Leg R Dislocated",
    "Leg L Dislocated",
];
const LEG_TONUS_NAMES: &[&str] = &["Leg R Tonus", "Leg L Tonus"];

#[derive(Debug, Clone)]
pub struct TrainerStatus {
    pub message: String,
    pub health: Option<f64>,
    pub stamina: Option<f64>,
    pub consciousness: Option<f64>,
    pub strength: Option<f64>,
    pub funds: i32,
    pub speed: Option<f64>,
    pub opponents: usize,
    pub allies: usize,
    pub wounded_mercenaries: i32,
    pub combat_ready: bool,
    pub exhaustion: Option<f64>,
    pub rank_reputation: i32,
    pub career_weight: Option<f64>,
    pub career_height: Option<f64>,
    pub career_skill: Option<f64>,
    pub physique_editable: bool,
    pub player_damage_rate: Option<f64>,
    pub npc_damage_rate: Option<f64>,
}

impl Default for TrainerStatus {
    fn default() -> Self {
        Self {
            message: "Choose your options. Waiting for the game...".into(),
            health: None,
            stamina: None,
            consciousness: None,
            strength: None,
            funds: 0,
            speed: None,
            opponents: 0,
            allies: 0,
            wounded_mercenaries: 0,
            combat_ready: false,
            exhaustion: None,
            rank_reputation: 0,
            career_weight: None,
            career_height: None,
            career_skill: None,
            physique_editable: false,
            player_damage_rate: None,
            npc_damage_rate: None,
        }
    }
}

#[derive(Debug, Clone)]
struct CombatBindings {
    controller: GameObject,
    player: GameObject,
}

#[derive(Debug, Clone)]
struct OverrideEntry {
    object: GameObject,
    property: GameProperty,
    original: Vec<u8>,
    applied: Vec<u8>,
}

struct ForceWinBindings {
    game_mode: Option<GameObject>,
    abyss_level: Option<GameObject>,
    hostiles: Vec<GameObject>,
    controllers: Vec<GameObject>,
}

pub fn validate_tarray_header(raw: &[u8]) -> TrainerResult<i32> {
    if raw.len() != 16 {
        return Err(TrainerError::Fatal("Unexpected TArray header size.".into()));
    }
    let data_ptr = i64::from_le_bytes(raw[0..8].try_into().unwrap());
    let array_num = i32::from_le_bytes(raw[8..12].try_into().unwrap());
    let array_max = i32::from_le_bytes(raw[12..16].try_into().unwrap());
    if array_num < 0 || array_max < array_num || (array_num > 0 && data_ptr <= 0x10000) {
        return Err(TrainerError::Fatal(
            "Invalid Unreal TArray header layout.".into(),
        ));
    }
    Ok(array_num)
}

#[derive(Debug, Clone)]
struct MercHealthMapLayout {
    prop_offset: i32,
    value_offset: i32,
    elem_stride: i32,
    field_offsets: [i32; 8],
}

pub fn bitset_is_allocated(words: &[u32], index: usize) -> bool {
    let word_idx = index / 32;
    let bit_idx = index % 32;
    words
        .get(word_idx)
        .is_some_and(|&w| ((w >> bit_idx) & 1) != 0)
}

#[derive(Debug, Clone)]
struct CareerForgeProperties {
    weight: GameProperty,
    height: Option<GameProperty>,
    skill: Option<GameProperty>,
}

pub fn compose_struct_double_property(
    container: &GameProperty,
    member: &GameProperty,
    class_size: i32,
    expected_prefix: &str,
    composed_name: &str,
) -> TrainerResult<GameProperty> {
    if container.name != "Player Character"
        || container.kind != "StructProperty"
        || container.offset < 0x28
        || container.size < 8
        || class_size < container.offset
        || container.size > class_size - container.offset
        || !member.name.starts_with(expected_prefix)
        || member.kind != "DoubleProperty"
        || member.size != 8
        || member.offset < 0
        || member.offset > container.size - member.size
    {
        return Err(TrainerError::Fatal(
            "Unsupported career character physique layout.".into(),
        ));
    }

    Ok(GameProperty {
        name: composed_name.to_string(),
        kind: member.kind.clone(),
        offset: container.offset + member.offset,
        size: member.size,
        metadata: member.metadata,
    })
}

pub struct Trainer {
    unreal: Unreal,
    combat: Option<CombatBindings>,
    local_controller: Option<GameObject>,
    world: Option<GameObject>,
    instance: GameObject,
    career_props: Option<CareerForgeProperties>,
    merc_health_layout: Option<MercHealthMapLayout>,
    next_combat_scan: Instant,
    opponents: Vec<GameObject>,
    allies: Vec<GameObject>,
    overrides: HashMap<(usize, String), OverrideEntry>,
    next_opponent_scan: Instant,
    next_ally_scan: Instant,
    backed_up: bool,
    pub backup_path: Option<PathBuf>,
    notify: Box<dyn Fn(&str) + Send>,
}

impl Trainer {
    pub fn connect(
        notify: Box<dyn Fn(&str) + Send>,
        backup_path: Option<PathBuf>,
        previously_validated_process: Option<GameProcessIdentity>,
    ) -> TrainerResult<Self> {
        let memory = Memory::open(true)?;
        let recovering = previously_validated_process == Some(memory.identity);
        let mut unreal = Unreal::discover(memory, recovering)?;
        let all = unreal.all_objects(false)?;

        let mut instances = Vec::new();
        for o in &all {
            if unreal.is_a(o, "GI_Settings_C")? && unreal.object_name(o.outer)? == "GameEngine" {
                instances.push(o.clone());
            }
        }
        if instances.len() != 1 {
            return Err(TrainerError::Transition(
                "Waiting for the game session.".into(),
            ));
        }
        let instance = instances.into_iter().next().unwrap();
        let _ = unreal.property(&instance, "Player Funds", "IntProperty")?;
        let _ = unreal.property(&instance, "Reputation on Rank", "IntProperty")?;

        let mut trainer = Self {
            unreal,
            combat: None,
            local_controller: None,
            world: None,
            instance,
            career_props: None,
            merc_health_layout: None,
            next_combat_scan: Instant::now(),
            opponents: Vec::new(),
            allies: Vec::new(),
            overrides: HashMap::new(),
            next_opponent_scan: Instant::now(),
            next_ally_scan: Instant::now(),
            backed_up: backup_path.is_some(),
            backup_path,
            notify,
        };
        trainer.bind_combat(Some(&all))?;
        Ok(trainer)
    }

    pub fn process_id(&self) -> u32 {
        self.unreal.memory.pid
    }

    pub fn process_identity(&self) -> GameProcessIdentity {
        self.unreal.memory.identity
    }

    fn controller(&self) -> TrainerResult<&GameObject> {
        self.combat
            .as_ref()
            .map(|c| &c.controller)
            .ok_or_else(|| TrainerError::Transition("No active fighter.".into()))
    }

    fn player(&self) -> TrainerResult<&GameObject> {
        self.combat
            .as_ref()
            .map(|c| &c.player)
            .ok_or_else(|| TrainerError::Transition("No active fighter.".into()))
    }

    fn pointer(&mut self, obj: &GameObject, name: &str) -> TrainerResult<usize> {
        let prop = self.unreal.property(obj, name, "ObjectProperty")?;
        Ok(self
            .unreal
            .memory
            .read_val::<i64>(obj.address + prop.offset as usize)? as usize)
    }

    fn is_local_controller(&mut self, obj: &GameObject) -> TrainerResult<bool> {
        let local_player_addr = self.pointer(obj, "Player")?;
        if local_player_addr == 0 {
            return Ok(false);
        }
        let local = self.unreal.reference(local_player_addr)?;
        Ok(self.unreal.is_a(&local, "LocalPlayer")?
            && self.pointer(&local, "PlayerController")? == obj.address)
    }

    fn ensure_session(&mut self) -> TrainerResult<()> {
        if self.unreal.memory.has_exited() {
            return Err(TrainerError::Unavailable);
        }
        let inst = self.instance.clone();
        self.unreal.ensure_live(&inst)?;
        if let Some(ctrl) = self.local_controller.clone() {
            self.unreal.ensure_live(&ctrl)?;
            if !self.is_local_controller(&ctrl)? {
                return Err(TrainerError::Transition(
                    "The active local controller changed.".into(),
                ));
            }
        }
        Ok(())
    }

    fn ensure_player(&mut self) -> TrainerResult<()> {
        self.ensure_session()?;
        let ctrl = self.controller()?.clone();
        let ply = self.player()?.clone();
        self.unreal.ensure_live(&ctrl)?;
        self.unreal.ensure_live(&ply)?;
        if !self.is_local_controller(&ctrl)?
            || self.pointer(&ctrl, "AcknowledgedPawn")? != ply.address
            || self.pointer(&ctrl, "Pawn")? != ply.address
        {
            return Err(TrainerError::Transition(
                "Player changed; waiting for the new match.".into(),
            ));
        }
        Ok(())
    }

    fn bind_combat(&mut self, preloaded_all: Option<&[GameObject]>) -> TrainerResult<()> {
        self.next_combat_scan = Instant::now() + Duration::from_millis(350);
        let inst = self.instance.clone();
        let local_players = self
            .unreal
            .property(&inst, "LocalPlayers", "ArrayProperty")?;
        let arr = self
            .unreal
            .memory
            .read_bytes(inst.address + local_players.offset as usize, 16)?;
        let count = i32::from_le_bytes(arr[8..12].try_into().unwrap());
        if count == 0 {
            return Ok(());
        }
        if count != 1 {
            return Err(TrainerError::Fatal(
                "Only a single local player is supported.".into(),
            ));
        }
        let first_ptr = i64::from_le_bytes(arr[0..8].try_into().unwrap()) as usize;
        let local_addr = self.unreal.memory.read_val::<i64>(first_ptr)? as usize;
        let local = self.unreal.reference(local_addr)?;
        if !self.unreal.is_a(&local, "LocalPlayer")? {
            return Err(TrainerError::Transition("Local player is loading.".into()));
        }
        let controller_addr = self.pointer(&local, "PlayerController")?;
        if controller_addr == 0 {
            return Ok(());
        }
        let candidate = self.unreal.reference(controller_addr)?;
        if !self.is_local_controller(&candidate)? {
            return Err(TrainerError::Transition(
                "Local controller is changing.".into(),
            ));
        }
        self.local_controller = Some(candidate.clone());

        if self.world.is_none() {
            let fetched;
            let all = match preloaded_all {
                Some(slice) => slice,
                None => {
                    fetched = self.unreal.all_objects(false)?;
                    &fetched
                }
            };
            let mut worlds = Vec::new();
            for o in all {
                if o.outer == candidate.outer && self.unreal.is_a(o, "WorldSettings")? {
                    worlds.push(o.clone());
                }
            }
            if worlds.len() == 1 {
                self.world = Some(worlds.into_iter().next().unwrap());
            }
        }

        let pawn_addr = self.pointer(&candidate, "AcknowledgedPawn")?;
        if pawn_addr == 0 || self.pointer(&candidate, "Pawn")? != pawn_addr {
            return Ok(());
        }
        let fighter = self.unreal.reference(pawn_addr)?;
        if !self.unreal.is_a(&fighter, "Willie_BP_C")? {
            return Ok(());
        }
        self.combat = Some(CombatBindings {
            controller: candidate,
            player: fighter,
        });
        self.validate_bindings()?;
        Ok(())
    }

    fn validate_bindings(&mut self) -> TrainerResult<()> {
        let ctrl = self.controller()?.clone();
        let ply = self.player()?.clone();
        self.unreal.ensure_live(&ctrl)?;
        self.unreal.ensure_live(&ply)?;
        if let Some(w) = self.world.clone() {
            self.unreal.ensure_live(&w)?;
            let _ = self.unreal.property(&w, "TimeDilation", "FloatProperty")?;
        }
        let inst = self.instance.clone();
        self.unreal.ensure_live(&inst)?;

        for &name in HEALTH_NAMES
            .iter()
            .chain(CONSCIOUSNESS_NAMES)
            .chain(PAIN_NAMES)
            .chain(STRENGTH_DOUBLE_NAMES)
            .chain(STRENGTH_TONUS_NAMES)
            .chain(LEG_ZERO_NAMES)
            .chain(LEG_TONUS_NAMES)
            .chain(
                [
                    "Stamina",
                    "Bleeding",
                    "Exhaustion",
                    "All Body Tonus",
                    "Equipment Weight To Strength",
                    "Equipment Weight To Strength Upper",
                    "Bone Snapping",
                ]
                .iter(),
            )
        {
            let _ = self.double_property(&ply, name)?;
        }
        for &name in STRENGTH_FLOAT_NAMES {
            let _ = self.float_property(&ply, name)?;
        }
        for &name in LEG_CLEAR_BOOL_NAMES {
            let _ = self.unreal.boolean_property(&ply, name)?;
        }
        let _ = self.unreal.boolean_property(&ply, "Invulnerable")?;
        let _ = self.unreal.property(&ply, "Team Int", "IntProperty")?;
        let _ = self.unreal.property(&ply, "Player", "BoolProperty")?;
        let _ = self
            .unreal
            .property(&inst, "Player Funds", "IntProperty")?;
        let _ = self.status()?;
        Ok(())
    }

    fn double_property(&mut self, obj: &GameObject, name: &str) -> TrainerResult<GameProperty> {
        let p = self.unreal.property(obj, name, "DoubleProperty")?;
        if p.size != 8 {
            return Err(TrainerError::Fatal(format!(
                "Unexpected numeric size for {name}."
            )));
        }
        Ok(p)
    }

    fn float_property(&mut self, obj: &GameObject, name: &str) -> TrainerResult<GameProperty> {
        let p = self.unreal.property(obj, name, "FloatProperty")?;
        if p.size != 4 {
            return Err(TrainerError::Fatal(format!(
                "Unexpected float size for {name}."
            )));
        }
        Ok(p)
    }

    pub fn number(&mut self, obj: &GameObject, name: &str) -> TrainerResult<f64> {
        let p = self.double_property(obj, name)?;
        let value = self
            .unreal
            .memory
            .read_val::<f64>(obj.address + p.offset as usize)?;
        if !value.is_finite() {
            return Err(TrainerError::Fatal(format!(
                "Invalid numeric value: {name}."
            )));
        }
        Ok(value)
    }

    pub fn single_number(&mut self, obj: &GameObject, name: &str) -> TrainerResult<f32> {
        let p = self.float_property(obj, name)?;
        let value = self
            .unreal
            .memory
            .read_val::<f32>(obj.address + p.offset as usize)?;
        if !value.is_finite() {
            return Err(TrainerError::Fatal(format!("Invalid float value: {name}.")));
        }
        Ok(value)
    }

    fn baseline_double(&mut self, obj: &GameObject, name: &str) -> TrainerResult<f64> {
        if let Some(entry) = self.overrides.get(&(obj.address, name.to_string())) {
            let arr: [u8; 8] = entry.original[0..8].try_into().map_err(|_| {
                TrainerError::Fatal(format!("Corrupt baseline length for {name}."))
            })?;
            Ok(f64::from_le_bytes(arr))
        } else {
            self.number(obj, name)
        }
    }

    fn baseline_float(&mut self, obj: &GameObject, name: &str) -> TrainerResult<f32> {
        if let Some(entry) = self.overrides.get(&(obj.address, name.to_string())) {
            let arr: [u8; 4] = entry.original[0..4].try_into().map_err(|_| {
                TrainerError::Fatal(format!("Corrupt baseline length for {name}."))
            })?;
            Ok(f32::from_le_bytes(arr))
        } else {
            self.single_number(obj, name)
        }
    }

    fn backup(&mut self) -> TrainerResult<()> {
        if self.backed_up {
            return Ok(());
        }
        let local_app_data = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| TrainerError::Fatal("LOCALAPPDATA environment variable missing.".into()))?;
        let source = local_app_data
            .join("HalfSwordUE5")
            .join("Saved")
            .join("SaveGames");
        if !source.is_dir() {
            return Err(TrainerError::Fatal(format!(
                "Cannot back up saves: {}",
                source.display()
            )));
        }

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let destination = app_dir()
            .join("backups")
            .join(format!("session-{}-{:03}", stamp.as_secs(), stamp.subsec_millis()));
        copy_dir_recursive(&source, &destination)
            .map_err(|e| TrainerError::Fatal(format!("Save backup failed: {e}")))?;

        self.backup_path = Some(destination);
        self.backed_up = true;
        Ok(())
    }

    fn put(
        &mut self,
        obj: &GameObject,
        prop: &GameProperty,
        bytes: &[u8],
        reversible: bool,
    ) -> TrainerResult<()> {
        if bytes.len() != prop.size as usize {
            return Err(TrainerError::Fatal(format!(
                "Size mismatch for {}.",
                prop.name
            )));
        }
        self.ensure_session()?;
        let is_world = self.world.as_ref().is_some_and(|w| w.address == obj.address);
        if obj.address != self.instance.address && !is_world {
            self.ensure_player()?;
        }
        self.unreal.ensure_live(obj)?;
        self.backup()?;

        let address = obj.address + prop.offset as usize;
        let current = self.unreal.memory.read_bytes(address, bytes.len())?;
        if reversible {
            let key = (obj.address, prop.name.clone());
            if let Some(prev) = self.overrides.get_mut(&key) {
                prev.applied = bytes.to_vec();
            } else {
                self.overrides.insert(
                    key,
                    OverrideEntry {
                        object: obj.clone(),
                        property: prop.clone(),
                        original: current.clone(),
                        applied: bytes.to_vec(),
                    },
                );
            }
        }
        if current != bytes {
            self.unreal.memory.write_bytes(address, bytes)?;
        }
        Ok(())
    }

    fn set_double(
        &mut self,
        obj: &GameObject,
        name: &str,
        value: f64,
        reversible: bool,
    ) -> TrainerResult<()> {
        let p = self.double_property(obj, name)?;
        self.put(obj, &p, &value.to_le_bytes(), reversible)
    }

    fn set_float(
        &mut self,
        obj: &GameObject,
        name: &str,
        value: f32,
        reversible: bool,
    ) -> TrainerResult<()> {
        let p = self.float_property(obj, name)?;
        self.put(obj, &p, &value.to_le_bytes(), reversible)
    }

    fn set_bool(
        &mut self,
        obj: &GameObject,
        name: &str,
        value: bool,
        reversible: bool,
    ) -> TrainerResult<()> {
        let p = self.unreal.boolean_property(obj, name)?;
        self.put(obj, &p, &[u8::from(value)], reversible)
    }

    fn restore_key(&mut self, key: (usize, String)) -> TrainerResult<()> {
        let Some(entry) = self.overrides.remove(&key) else {
            return Ok(());
        };
        let name = key.1;
        match self.unreal.ensure_live(&entry.object) {
            Ok(()) => {
                let address = entry.object.address + entry.property.offset as usize;
                match self
                    .unreal
                    .memory
                    .read_bytes(address, entry.applied.len())
                {
                    Ok(cur) if cur == entry.applied => {
                        if let Err(e) =
                            self.unreal.memory.write_bytes(address, &entry.original)
                        {
                            match e {
                                TrainerError::Transition(_) | TrainerError::Unavailable => {
                                    (self.notify)(&format!(
                                        "Skipped restoring {name} on unloaded object 0x{:X}: {e}",
                                        entry.object.address
                                    ));
                                }
                                TrainerError::Fatal(_) => return Err(e),
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(TrainerError::Transition(_)) | Err(TrainerError::Unavailable) => {
                        (self.notify)(&format!(
                            "Skipped restoring {name} on unloaded object 0x{:X}",
                            entry.object.address
                        ));
                    }
                    Err(e) => return Err(e),
                }
            }
            Err(TrainerError::Transition(msg)) => {
                (self.notify)(&format!(
                    "Skipped restoring {name} on unloaded object 0x{:X}: {msg}",
                    entry.object.address
                ));
            }
            Err(TrainerError::Unavailable) => {
                (self.notify)(&format!(
                    "Skipped restoring {name} on unloaded object 0x{:X}: game exited.",
                    entry.object.address
                ));
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }

    fn restore(&mut self, name: &str) -> TrainerResult<()> {
        let keys: Vec<(usize, String)> = self
            .overrides
            .keys()
            .filter(|(_, k)| k == name)
            .cloned()
            .collect();
        for key in keys {
            self.restore_key(key)?;
        }
        Ok(())
    }

    fn restore_for(&mut self, obj_addr: usize, name: &str) -> TrainerResult<()> {
        self.restore_key((obj_addr, name.to_string()))
    }

    fn restore_except(&mut self, excluded_addr: usize, name: &str) -> TrainerResult<()> {
        let keys: Vec<(usize, String)> = self
            .overrides
            .keys()
            .filter(|(addr, k)| k == name && *addr != excluded_addr)
            .cloned()
            .collect();
        for key in keys {
            self.restore_key(key)?;
        }
        Ok(())
    }

    fn hostile(&mut self, obj: &GameObject) -> TrainerResult<bool> {
        let ply = self.player()?.clone();
        let team_prop = self.unreal.property(obj, "Team Int", "IntProperty")?;
        let p_team_prop = self.unreal.property(&ply, "Team Int", "IntProperty")?;
        let is_player_prop = self.unreal.property(obj, "Player", "BoolProperty")?;

        let team = self
            .unreal
            .memory
            .read_val::<i32>(obj.address + team_prop.offset as usize)?;
        let player_team = self
            .unreal
            .memory
            .read_val::<i32>(ply.address + p_team_prop.offset as usize)?;
        let is_player = self
            .unreal
            .memory
            .read_val::<u8>(obj.address + is_player_prop.offset as usize)?
            != 0;
        Ok(!is_player && (team == 0 || player_team == 0 || team != player_team))
    }

    fn ally(&mut self, obj: &GameObject) -> TrainerResult<bool> {
        let ply = self.player()?.clone();
        let team_prop = self.unreal.property(obj, "Team Int", "IntProperty")?;
        let p_team_prop = self.unreal.property(&ply, "Team Int", "IntProperty")?;
        let is_player_prop = self.unreal.property(obj, "Player", "BoolProperty")?;

        let team = self
            .unreal
            .memory
            .read_val::<i32>(obj.address + team_prop.offset as usize)?;
        let player_team = self
            .unreal
            .memory
            .read_val::<i32>(ply.address + p_team_prop.offset as usize)?;
        let is_player = self
            .unreal
            .memory
            .read_val::<u8>(obj.address + is_player_prop.offset as usize)?
            != 0;
        Ok(!is_player && team != 0 && player_team != 0 && team == player_team)
    }

    fn scan_allies(&mut self, ply: &GameObject) -> TrainerResult<Vec<GameObject>> {
        let all = self.unreal.all_objects(false)?;
        let mut found = Vec::new();
        for o in all {
            if o.address != ply.address
                && o.outer == ply.outer
                && self.unreal.is_a(&o, "Willie_BP_C")?
                && self.ally(&o)?
            {
                found.push(o);
            }
        }
        Ok(found)
    }

    fn heal_fighter_vitals(&mut self, fighter: &GameObject) -> TrainerResult<()> {
        for &name in HEALTH_NAMES {
            self.set_double(fighter, name, 100.0, false)?;
        }
        self.set_double(fighter, "Bleeding", 0.0, false)?;
        self.set_double(fighter, "Stamina", 100.0, false)?;
        self.set_double(fighter, "Exhaustion", 0.0, false)?;
        for &name in CONSCIOUSNESS_NAMES {
            self.set_double(fighter, name, 100.0, false)?;
        }
        for &name in PAIN_NAMES.iter().chain(LEG_ZERO_NAMES.iter()) {
            self.set_double(fighter, name, 0.0, false)?;
        }
        for &name in OPTIONAL_PAIN_NAMES {
            if let Some(p) = self
                .unreal
                .try_property(fighter, name, "DoubleProperty")?
            {
                if p.size == 8 {
                    self.put(fighter, &p, &0.0f64.to_le_bytes(), false)?;
                }
            }
        }
        for &name in LEG_CLEAR_BOOL_NAMES {
            self.set_bool(fighter, name, false, false)?;
        }
        Ok(())
    }

    fn merc_health_layout(&mut self) -> TrainerResult<MercHealthMapLayout> {
        if let Some(cached) = &self.merc_health_layout {
            return Ok(cached.clone());
        }
        let inst = self.instance.clone();
        let prop = self
            .unreal
            .property(&inst, "Mercenaries Health", "MapProperty")?;
        if prop.size != 80 {
            return Err(TrainerError::Fatal(
                "Unsupported Mercenaries Health map size.".into(),
            ));
        }

        let key_prop = self.unreal.memory.read_val::<i64>(prop.metadata + 0x70)? as usize;
        let val_prop = self.unreal.memory.read_val::<i64>(prop.metadata + 0x78)? as usize;
        if key_prop <= 0x10000 || val_prop <= 0x10000 {
            return Err(TrainerError::Fatal(
                "Unsupported Mercenaries Health map metadata.".into(),
            ));
        }
        let key_cls = self.unreal.memory.read_val::<i64>(key_prop + 8)? as usize;
        let key_kind = self
            .unreal
            .name(self.unreal.memory.read_val::<i32>(key_cls)?)?;
        let key_size = self.unreal.memory.read_val::<i32>(key_prop + 0x34)?;
        if key_kind != "IntProperty" || key_size != 4 {
            return Err(TrainerError::Fatal(
                "Unsupported Mercenaries Health key type.".into(),
            ));
        }

        let val_cls = self.unreal.memory.read_val::<i64>(val_prop + 8)? as usize;
        let val_kind = self
            .unreal
            .name(self.unreal.memory.read_val::<i32>(val_cls)?)?;
        let val_size = self.unreal.memory.read_val::<i32>(val_prop + 0x34)?;
        if val_kind != "StructProperty" || val_size != 64 {
            return Err(TrainerError::Fatal(
                "Unsupported Mercenaries Health value type.".into(),
            ));
        }

        let val_struct = self.unreal.memory.read_val::<i64>(val_prop + 0x70)? as usize;
        let struct_size = self.unreal.memory.read_val::<i32>(val_struct + 0x58)?;
        if struct_size != 64 {
            return Err(TrainerError::Fatal(
                "Unsupported Str_Character_Body_Condition struct size.".into(),
            ));
        }
        let mut offsets: Vec<i32> = self
            .unreal
            .properties(val_struct)?
            .into_iter()
            .filter(|m| m.kind == "DoubleProperty" && m.size == 8 && (0..=56).contains(&m.offset))
            .map(|m| m.offset)
            .collect();
        offsets.sort_unstable();
        if offsets.len() != 8 {
            return Err(TrainerError::Fatal(
                "Unsupported Str_Character_Body_Condition field layout.".into(),
            ));
        }
        let field_offsets: [i32; 8] = offsets
            .try_into()
            .map_err(|_| TrainerError::Fatal("Invalid mercenary body condition layout.".into()))?;

        let value_offset = self.unreal.memory.read_val::<i32>(prop.metadata + 0x80)?;
        let elem_stride = self.unreal.memory.read_val::<i32>(prop.metadata + 0x8C)?;
        if value_offset < 4 || value_offset + 64 > elem_stride || elem_stride > 256 {
            return Err(TrainerError::Fatal(
                "Unsupported Mercenaries Health TMap stride layout.".into(),
            ));
        }

        let layout = MercHealthMapLayout {
            prop_offset: prop.offset,
            value_offset,
            elem_stride,
            field_offsets,
        };
        self.merc_health_layout = Some(layout.clone());
        Ok(layout)
    }

    fn wounded_mercenary_count(&mut self) -> TrainerResult<i32> {
        let inst = self.instance.clone();
        let Some(prop) = self
            .unreal
            .try_property(&inst, "Wounded Mercenaries IDs", "ArrayProperty")?
        else {
            return Ok(0);
        };
        if prop.size != 16 {
            return Err(TrainerError::Fatal(
                "Unexpected array size for Wounded Mercenaries IDs.".into(),
            ));
        }
        let raw = self
            .unreal
            .memory
            .read_bytes(inst.address + prop.offset as usize, 16)?;
        validate_tarray_header(&raw)
    }

    fn heal_career_mercenaries(&mut self) -> TrainerResult<(usize, i32)> {
        self.ensure_session()?;
        let inst = self.instance.clone();
        self.unreal.ensure_live(&inst)?;
        let layout = self.merc_health_layout()?;

        let map_raw = self
            .unreal
            .memory
            .read_bytes(inst.address + layout.prop_offset as usize, 80)?;
        let array_num = validate_tarray_header(&map_raw[0..16])?;
        let num_bits = i32::from_le_bytes(map_raw[0x28..0x2C].try_into().unwrap());
        let max_bits = i32::from_le_bytes(map_raw[0x2C..0x30].try_into().unwrap());
        if num_bits != array_num || max_bits < num_bits || num_bits > 4096 {
            return Err(TrainerError::Fatal(
                "Invalid Mercenaries Health TMap allocation metadata.".into(),
            ));
        }

        let mut healed_records = 0usize;
        if array_num > 0 {
            let data_ptr = i64::from_le_bytes(map_raw[0..8].try_into().unwrap()) as usize;
            let words: Vec<u32> = if max_bits <= 128 {
                (0..4)
                    .map(|i| u32::from_le_bytes(map_raw[0x10 + i * 4..0x14 + i * 4].try_into().unwrap()))
                    .collect()
            } else {
                let sec_ptr = i64::from_le_bytes(map_raw[0x20..0x28].try_into().unwrap()) as usize;
                if sec_ptr <= 0x10000 {
                    return Err(TrainerError::Fatal(
                        "Invalid Mercenaries Health secondary bitset pointer.".into(),
                    ));
                }
                let word_count = ((max_bits as usize) + 31) / 32;
                let bytes = self.unreal.memory.read_bytes(sec_ptr, word_count * 4)?;
                bytes
                    .chunks_exact(4)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect()
            };

            let full = 100.0f64.to_le_bytes();
            for slot in 0..(array_num as usize) {
                if !bitset_is_allocated(&words, slot) {
                    continue;
                }
                let val_base = data_ptr
                    + slot * (layout.elem_stride as usize)
                    + (layout.value_offset as usize);
                let mut slot_healed = false;
                for &foff in &layout.field_offsets {
                    let addr = val_base + (foff as usize);
                    let cur = self.unreal.memory.read_val::<f64>(addr)?;
                    if !cur.is_finite() {
                        return Err(TrainerError::Fatal(
                            "Invalid non-finite value in Mercenaries Health.".into(),
                        ));
                    }
                    if cur < 100.0 {
                        self.backup()?;
                        self.unreal.memory.write_bytes(addr, &full)?;
                        slot_healed = true;
                    }
                }
                if slot_healed {
                    healed_records += 1;
                }
            }
        }

        let cleared_wounded = self.clear_tarray(&inst, "Wounded Mercenaries IDs")?;
        Ok((healed_records, cleared_wounded))
    }

    pub fn apply(&mut self, options: &TrainerOptions) -> TrainerResult<()> {
        options.validate().map_err(TrainerError::Fatal)?;
        self.ensure_session()?;
        if self.combat.is_none() && Instant::now() >= self.next_combat_scan {
            self.bind_combat(None)?;
        }
        if self.combat.is_some() {
            self.ensure_player()?;
        }

        let inst = self.instance.clone();
        if options.renown_floor_enabled {
            let prop = self
                .unreal
                .property(&inst, "Reputation on Rank", "IntProperty")?;
            let current = self
                .unreal
                .memory
                .read_val::<i32>(inst.address + prop.offset as usize)?;
            let target = options.reputation_target(current);
            if current != target {
                self.put(&inst, &prop, &target.to_le_bytes(), false)?;
            }
        }

        if options.protect_allies {
            self.heal_career_mercenaries()?;
        }

        if options.custom_damage_rates {
            if let Some(p_dmg) = self
                .unreal
                .try_property(&inst, "Player Damage Rate", "DoubleProperty")?
            {
                if p_dmg.size == 8 {
                    self.put(
                        &inst,
                        &p_dmg,
                        &options.player_damage_rate.to_le_bytes(),
                        true,
                    )?;
                }
            }
            if let Some(npc_dmg) = self
                .unreal
                .try_property(&inst, "NPC Damage Rate", "DoubleProperty")?
            {
                if npc_dmg.size == 8 {
                    self.put(
                        &inst,
                        &npc_dmg,
                        &options.npc_damage_rate.to_le_bytes(),
                        true,
                    )?;
                }
            }
        } else {
            self.restore("Player Damage Rate")?;
            self.restore("NPC Damage Rate")?;
        }

        if let Some(world) = self.world.clone() {
            if options.chronos_dilation {
                let prop = self
                    .unreal
                    .property(&world, "TimeDilation", "FloatProperty")?;
                self.put(
                    &world,
                    &prop,
                    &(options.game_speed as f32).to_le_bytes(),
                    true,
                )?;
            } else {
                self.restore("TimeDilation")?;
            }
        }

        let Some(ply) = self.combat.as_ref().map(|c| c.player.clone()) else {
            return Ok(());
        };

        if options.sovereign_ward {
            self.set_bool(&ply, "Invulnerable", true, true)?;
        } else {
            self.restore_for(ply.address, "Invulnerable")?;
        }

        if options.vital_restoration {
            for &name in HEALTH_NAMES {
                self.set_double(&ply, name, 100.0, false)?;
            }
            self.set_double(&ply, "Bleeding", 0.0, false)?;
        }

        if options.endless_stamina {
            self.set_double(&ply, "Stamina", 100.0, false)?;
        }

        if options.zero_exhaustion {
            self.set_double(&ply, "Exhaustion", 0.0, false)?;
        }

        if options.unshakable_composure {
            for &name in CONSCIOUSNESS_NAMES {
                self.set_double(&ply, name, 100.0, false)?;
            }
        }

        if options.pain_immunity {
            for &name in PAIN_NAMES {
                self.set_double(&ply, name, 0.0, false)?;
            }
            for &name in OPTIONAL_PAIN_NAMES {
                if let Some(p) = self
                    .unreal
                    .try_property(&ply, name, "DoubleProperty")?
                {
                    if p.size == 8 {
                        self.put(&ply, &p, &0.0f64.to_le_bytes(), false)?;
                    }
                }
            }
        }

        if options.titan_might {
            for &name in STRENGTH_DOUBLE_NAMES {
                let base = self.baseline_double(&ply, name)?;
                self.set_double(&ply, name, base * options.might_multiplier, true)?;
            }
            for &name in STRENGTH_FLOAT_NAMES {
                let base = self.baseline_float(&ply, name)?;
                self.set_float(&ply, name, base * options.might_multiplier as f32, true)?;
            }
            self.set_double(&ply, "All Body Tonus", 100.0, false)?;
            for &name in STRENGTH_TONUS_NAMES {
                let cur = self.number(&ply, name)?;
                self.set_double(&ply, name, cur.max(1.0), false)?;
            }
        } else {
            for &name in STRENGTH_DOUBLE_NAMES
                .iter()
                .chain(STRENGTH_FLOAT_NAMES.iter())
            {
                self.restore(name)?;
            }
        }

        if options.weightless_armor || options.titan_might {
            self.set_double(&ply, "Equipment Weight To Strength", 1.0, true)?;
            self.set_double(&ply, "Equipment Weight To Strength Upper", 1.0, true)?;
        } else {
            self.restore("Equipment Weight To Strength")?;
            self.restore("Equipment Weight To Strength Upper")?;
        }

        if options.iron_stance {
            self.set_double(&ply, "Bone Snapping", 0.0, true)?;
            for &name in LEG_ZERO_NAMES {
                self.set_double(&ply, name, 0.0, false)?;
            }
            for &name in LEG_CLEAR_BOOL_NAMES {
                self.set_bool(&ply, name, false, false)?;
            }
            self.set_double(&ply, "Consciousness 2 (Legs)", 100.0, false)?;
            for &name in LEG_TONUS_NAMES {
                self.set_double(&ply, name, options.leg_bracing_tonus, false)?;
            }
        } else {
            self.restore("Bone Snapping")?;
        }

        if options.arena_handicap {
            if Instant::now() >= self.next_opponent_scan {
                let all = self.unreal.all_objects(false)?;
                let mut found = Vec::new();
                for o in all {
                    if o.address != ply.address
                        && o.outer == ply.outer
                        && self.unreal.is_a(&o, "Willie_BP_C")?
                        && self.hostile(&o)?
                    {
                        found.push(o);
                    }
                }
                self.opponents = found;
                self.next_opponent_scan = Instant::now() + Duration::from_secs(1);
            }

            let list = self.opponents.clone();
            for opponent in list {
                self.unreal.ensure_live(&opponent)?;
                if !self.hostile(&opponent)? {
                    continue;
                }
                let health = self.number(&opponent, "Health")?;
                if health <= 0.0 {
                    continue;
                }
                match options.handicap_mode {
                    EnemyHandicapMode::GlassJaw => {
                        self.set_bool(&opponent, "Invulnerable", false, false)?;
                        self.set_double(&opponent, "Health", health.min(1.0), false)?;
                        self.set_double(&opponent, "Stamina", 0.0, false)?;
                        let consc = self.number(&opponent, "Consciousness")?;
                        self.set_double(&opponent, "Consciousness", consc.min(1.0), false)?;
                    }
                    EnemyHandicapMode::Winded => {
                        self.set_double(&opponent, "Stamina", 0.0, false)?;
                    }
                    EnemyHandicapMode::Dazed => {
                        let consc = self.number(&opponent, "Consciousness")?;
                        let stam = self.number(&opponent, "Stamina")?;
                        self.set_double(&opponent, "Consciousness", consc.min(15.0), false)?;
                        self.set_double(&opponent, "Stamina", stam.min(25.0), false)?;
                    }
                }
            }
        } else {
            self.opponents.clear();
            self.next_opponent_scan = Instant::now();
        }

        if options.protect_allies {
            if Instant::now() >= self.next_ally_scan {
                self.allies = self.scan_allies(&ply)?;
                self.next_ally_scan = Instant::now() + Duration::from_secs(1);
            }

            let list = self.allies.clone();
            for ally in list {
                self.unreal.ensure_live(&ally)?;
                if !self.ally(&ally)? {
                    continue;
                }
                let health = self.number(&ally, "Health")?;
                if health <= 0.0 {
                    continue;
                }
                self.set_bool(&ally, "Invulnerable", true, true)?;
                self.heal_fighter_vitals(&ally)?;
            }
        } else {
            self.restore_except(ply.address, "Invulnerable")?;
            self.allies.clear();
            self.next_ally_scan = Instant::now();
        }

        Ok(())
    }

    pub fn mend_now(&mut self) -> TrainerResult<()> {
        self.ensure_player()?;
        let ply = self.player()?.clone();
        self.heal_fighter_vitals(&ply)?;
        (self.notify)("Applied instant full mend to active fighter.");
        Ok(())
    }

    pub fn heal_allies_and_mercenaries(&mut self) -> TrainerResult<()> {
        self.ensure_session()?;
        let (healed_records, cleared_wounded) = self.heal_career_mercenaries()?;
        let mut healed_allies = 0usize;
        if self.combat.is_some() {
            self.ensure_player()?;
            let ply = self.player()?.clone();
            let allies = self.scan_allies(&ply)?;
            for ally in allies {
                self.unreal.ensure_live(&ally)?;
                if self.number(&ally, "Health")? > 0.0 {
                    self.heal_fighter_vitals(&ally)?;
                    healed_allies += 1;
                }
            }
        }
        (self.notify)(&format!(
            "Healed {healed_allies} active ally(s), restored {healed_records} mercenary health record(s), and cleared {cleared_wounded} wounded flag(s)."
        ));
        Ok(())
    }

    fn clear_tarray(&mut self, obj: &GameObject, name: &str) -> TrainerResult<i32> {
        let prop = self.unreal.property(obj, name, "ArrayProperty")?;
        if prop.size != 16 {
            return Err(TrainerError::Fatal(format!(
                "Unexpected array size for {name}."
            )));
        }
        self.ensure_session()?;
        if obj.address != self.instance.address {
            self.ensure_player()?;
        }
        self.unreal.ensure_live(obj)?;
        self.backup()?;

        let addr = obj.address + prop.offset as usize;
        let raw = self.unreal.memory.read_bytes(addr, 16)?;
        let prev_num = validate_tarray_header(&raw)?;
        if prev_num != 0 {
            self.unreal
                .memory
                .write_bytes(addr + 8, &0i32.to_le_bytes())?;
        }
        Ok(prev_num)
    }

    fn kill_living_hostiles(&mut self, hostiles: &[GameObject]) -> TrainerResult<bool> {
        let mut killed_any = false;
        for opponent in hostiles {
            self.unreal.ensure_live(opponent)?;
            if self.number(opponent, "Health")? > 0.0 {
                self.set_bool(opponent, "Invulnerable", false, false)?;
                self.set_bool(opponent, "Give Up", false, false)?;
                self.set_bool(opponent, "Spawn On Death Blood Emitter", false, false)?;
                self.set_double(opponent, "Health", -100.0, false)?;
                self.set_double(opponent, "Head Health", -100.0, false)?;
                self.set_double(opponent, "Neck Health", -100.0, false)?;
                self.set_double(opponent, "Consciousness", -100.0, false)?;
                killed_any = true;
            }
        }
        Ok(killed_any)
    }

    fn resolve_force_win_bindings(&mut self) -> TrainerResult<ForceWinBindings> {
        self.ensure_player()?;
        let ply = self.player()?.clone();
        let all = self.unreal.all_objects(false)?;

        let mut game_modes = Vec::new();
        let mut abyss_levels = Vec::new();
        let mut hostiles = Vec::new();
        let mut controllers = Vec::new();

        for o in all {
            if o.outer != ply.outer {
                continue;
            }
            if self.unreal.is_a(&o, "BP_HalfSwordGameMode_C")? {
                game_modes.push(o);
            } else if self.unreal.is_a(&o, "Abyss_Map_Open_EA_C")? {
                abyss_levels.push(o);
            } else if o.address != ply.address
                && self.unreal.is_a(&o, "Willie_BP_C")?
                && self.hostile(&o)?
            {
                hostiles.push(o);
            } else if self.unreal.is_a(&o, "AI_BP_C")? {
                controllers.push(o);
            }
        }

        if game_modes.len() > 1 {
            return Err(TrainerError::Fatal(
                "Multiple match game modes found in the active level.".into(),
            ));
        }
        if abyss_levels.len() > 1 {
            return Err(TrainerError::Fatal(
                "Multiple Abyss level scripts found in the active level.".into(),
            ));
        }
        let game_mode = game_modes.into_iter().next();
        let abyss_level = abyss_levels.into_iter().next();

        for ch in hostiles.iter().chain(std::iter::once(&ply)) {
            for &name in &["Invulnerable", "Give Up", "Spawn On Death Blood Emitter"] {
                let _ = self.unreal.boolean_property(ch, name)?;
            }
            for &name in &[
                "Health",
                "Head Health",
                "Neck Health",
                "Consciousness",
                "Consciousness Cap",
            ] {
                let _ = self.double_property(ch, name)?;
            }
        }

        for ai in &controllers {
            for &name in &["My Fallen", "My Give Up", "DED"] {
                let _ = self.unreal.boolean_property(ai, name)?;
            }
        }

        if let Some(gm) = &game_mode {
            let enemy_count = self.unreal.property(gm, "Enemy Count", "IntProperty")?;
            if enemy_count.size != 4 {
                return Err(TrainerError::Fatal(
                    "Unsupported match enemy counter size.".into(),
                ));
            }
            let _ = self.unreal.boolean_property(gm, "All Enemies Dead")?;
            let _ = self.unreal.boolean_property(gm, "Match Won")?;
        }

        if let Some(abyss) = &abyss_level {
            for name in ["Current Opponents", "Enemy Array"] {
                let arr = self.unreal.property(abyss, name, "ArrayProperty")?;
                if arr.size != 16 {
                    return Err(TrainerError::Fatal(format!(
                        "Unsupported Abyss array layout for {name}."
                    )));
                }
            }
            let _ = self.unreal.boolean_property(abyss, "Map Initiated")?;

            let inst = self.instance.clone();
            let dead_opps = self
                .unreal
                .property(&inst, "Dead Opponents", "ArrayProperty")?;
            if dead_opps.size != 16 {
                return Err(TrainerError::Fatal(
                    "Unsupported Abyss dead-opponents array layout.".into(),
                ));
            }
            let souls = self
                .unreal
                .property(&inst, "Number of Souls in Hell", "IntProperty")?;
            if souls.size != 4 {
                return Err(TrainerError::Fatal(
                    "Unsupported Abyss soul counter size.".into(),
                ));
            }
            let play_mode = self
                .unreal
                .property(&inst, "Current Play Mode", "ByteProperty")?;
            if play_mode.size != 1 {
                return Err(TrainerError::Fatal(
                    "Unsupported play mode property size.".into(),
                ));
            }
        }

        Ok(ForceWinBindings {
            game_mode,
            abyss_level,
            hostiles,
            controllers,
        })
    }

    pub fn force_win(&mut self) -> TrainerResult<()> {
        let bindings = self.resolve_force_win_bindings()?;

        if let Some(abyss) = bindings.abyss_level {
            let inst = self.instance.clone();
            let play_mode_prop = self
                .unreal
                .property(&inst, "Current Play Mode", "ByteProperty")?;
            let play_mode = self
                .unreal
                .memory
                .read_val::<u8>(inst.address + play_mode_prop.offset as usize)?;

            if play_mode == 0 {
                let souls_prop = self
                    .unreal
                    .property(&inst, "Number of Souls in Hell", "IntProperty")?;
                self.clear_tarray(&abyss, "Current Opponents")?;
                self.clear_tarray(&inst, "Dead Opponents")?;
                self.put(&inst, &souls_prop, &0i32.to_le_bytes(), false)?;

                if self.kill_living_hostiles(&bindings.hostiles)? {
                    thread::sleep(Duration::from_millis(150));
                    self.ensure_player()?;
                }

                self.clear_tarray(&abyss, "Enemy Array")?;
                self.clear_tarray(&abyss, "Current Opponents")?;
                self.clear_tarray(&inst, "Dead Opponents")?;
                self.put(&inst, &souls_prop, &0i32.to_le_bytes(), false)?;
                (self.notify)("Cleared remaining Abyss souls and triggered escape to the Tavern.");
            } else {
                self.kill_living_hostiles(&bindings.hostiles)?;
                (self.notify)(
                    "Defeated active Abyss enemies (Free Mode Abyss is endless; Career Abyss escapes automatically).",
                );
            }
            return Ok(());
        }

        if !bindings.hostiles.is_empty() {
            for opponent in &bindings.hostiles {
                self.unreal.ensure_live(opponent)?;
                self.set_bool(opponent, "Invulnerable", false, false)?;
                self.set_bool(opponent, "Give Up", false, false)?;
                self.set_bool(opponent, "Spawn On Death Blood Emitter", false, false)?;
                self.set_double(opponent, "Health", 50.0, false)?;
                self.set_double(opponent, "Head Health", 50.0, false)?;
                self.set_double(opponent, "Neck Health", 50.0, false)?;
                self.set_double(opponent, "Consciousness", 50.0, false)?;
                self.set_double(opponent, "Consciousness Cap", 100.0, false)?;
            }
            for ai in &bindings.controllers {
                self.unreal.ensure_live(ai)?;
                self.set_bool(ai, "My Fallen", false, false)?;
                self.set_bool(ai, "My Give Up", false, false)?;
                self.set_bool(ai, "DED", false, false)?;
            }
            thread::sleep(Duration::from_millis(300));
            self.ensure_player()?;
            for opponent in &bindings.hostiles {
                self.unreal.ensure_live(opponent)?;
                self.set_bool(opponent, "Invulnerable", false, false)?;
                self.set_double(opponent, "Health", -100.0, false)?;
                self.set_double(opponent, "Head Health", -100.0, false)?;
                self.set_double(opponent, "Neck Health", -100.0, false)?;
                self.set_double(opponent, "Consciousness", -100.0, false)?;
            }
            thread::sleep(Duration::from_millis(500));
        }

        self.ensure_player()?;
        if let Some(gm) = &bindings.game_mode {
            self.unreal.ensure_live(gm)?;
            let enemy_count = self.unreal.property(gm, "Enemy Count", "IntProperty")?;
            self.put(gm, &enemy_count, &0i32.to_le_bytes(), false)?;
            self.set_bool(gm, "All Enemies Dead", true, false)?;
            self.set_bool(gm, "Match Won", true, false)?;
        }
        (self.notify)("Forced win / unstuck current match.");
        Ok(())
    }

    pub fn set_funds(&mut self, value: i32) -> TrainerResult<()> {
        if !(0..=1_000_000_000).contains(&value) {
            return Err(TrainerError::Fatal(
                "Funds must be 0–1,000,000,000.".into(),
            ));
        }
        let inst = self.instance.clone();
        let prop = self.unreal.property(&inst, "Player Funds", "IntProperty")?;
        self.put(&inst, &prop, &value.to_le_bytes(), false)?;
        if self.status()?.funds != value {
            return Err(TrainerError::Fatal(
                "Game did not retain the requested funds value.".into(),
            ));
        }
        (self.notify)(&format!("Purse set to {value}."));
        Ok(())
    }

    pub fn add_funds(&mut self, delta: i32) -> TrainerResult<()> {
        let current = self.status()?.funds;
        let target = current.saturating_add(delta).clamp(0, 1_000_000_000);
        self.set_funds(target)
    }

    fn career_forge_properties(&mut self) -> TrainerResult<CareerForgeProperties> {
        if let Some(cached) = &self.career_props {
            return Ok(cached.clone());
        }
        let inst = self.instance.clone();
        let character = self
            .unreal
            .property(&inst, "Player Character", "StructProperty")?;
        let structure = self
            .unreal
            .memory
            .read_val::<i64>(character.metadata + 0x70)? as usize;
        let struct_size = self.unreal.memory.read_val::<i32>(structure + 0x58)?;
        if struct_size != character.size {
            return Err(TrainerError::Fatal(
                "Unsupported career character physique layout.".into(),
            ));
        }
        let class_size = self.unreal.memory.read_val::<i32>(inst.class + 0x58)?;
        let members = self.unreal.properties(structure)?;

        let weights: Vec<_> = members
            .iter()
            .filter(|m| m.name.starts_with("Weight_"))
            .collect();
        if weights.len() != 1 {
            return Err(TrainerError::Fatal(
                "Unsupported career character physique layout.".into(),
            ));
        }
        let weight = compose_struct_double_property(
            &character,
            weights[0],
            class_size,
            "Weight_",
            "Player Character.Weight",
        )?;

        let find_optional = |prefix: &str, composed: &str| -> Option<GameProperty> {
            let matches: Vec<_> = members
                .iter()
                .filter(|m| m.name.starts_with(prefix))
                .collect();
            if matches.len() == 1 {
                compose_struct_double_property(&character, matches[0], class_size, prefix, composed)
                    .ok()
            } else {
                None
            }
        };

        let props = CareerForgeProperties {
            weight,
            height: find_optional("Height_", "Player Character.Height"),
            skill: find_optional("Skill_", "Player Character.Skill"),
        };
        self.career_props = Some(props.clone());
        Ok(props)
    }

    fn can_edit_career_physique(&mut self) -> TrainerResult<bool> {
        let Some(ctrl) = self.local_controller.clone() else {
            return Ok(false);
        };
        if self.combat.is_some() {
            return Ok(false);
        }
        let inst = self.instance.clone();
        let free_mode = self
            .unreal
            .boolean_property(&inst, "Free Mode Activated")?;
        if self
            .unreal
            .memory
            .read_val::<u8>(inst.address + free_mode.offset as usize)?
            != 0
        {
            return Ok(false);
        }
        let pawn = self.pointer(&ctrl, "AcknowledgedPawn")?;
        if self.pointer(&ctrl, "Pawn")? != pawn {
            return Ok(false);
        }
        if pawn == 0 {
            return Ok(true);
        }
        let pawn_obj = self.unreal.reference(pawn)?;
        Ok(!self.unreal.is_a(&pawn_obj, "Willie_BP_C")?)
    }

    pub fn set_career_forge(&mut self, req: &CareerForgeRequest) -> TrainerResult<()> {
        validate_career_forge(req).map_err(TrainerError::Fatal)?;
        self.ensure_session()?;
        if self.combat.is_none() {
            self.bind_combat(None)?;
        }
        if !self.can_edit_career_physique()? {
            return Err(TrainerError::Transition(
                "Physique request cancelled. Apply it from a career menu outside a fight.".into(),
            ));
        }
        let props = self.career_forge_properties()?;
        let inst = self.instance.clone();

        // Update only the spawn passport source; live morphs, masses & joints rebuild on spawn.
        self.put(&inst, &props.weight, &req.weight.to_le_bytes(), false)?;
        if self
            .unreal
            .memory
            .read_val::<f64>(inst.address + props.weight.offset as usize)?
            != req.weight
        {
            return Err(TrainerError::Fatal(
                "Game did not retain the requested career physique.".into(),
            ));
        }

        if let (Some(val), Some(p)) = (req.height, props.height) {
            self.put(&inst, &p, &val.to_le_bytes(), false)?;
        }
        if let (Some(val), Some(p)) = (req.skill, props.skill) {
            self.put(&inst, &p, &val.to_le_bytes(), false)?;
        }

        (self.notify)(&format!(
            "Career build forged (weight {:.2}) for the next spawn.",
            req.weight
        ));
        Ok(())
    }

    pub fn status(&mut self) -> TrainerResult<TrainerStatus> {
        self.ensure_session()?;
        if self.combat.is_some() {
            self.ensure_player()?;
        }
        if let Some(w) = self.world.clone() {
            self.unreal.ensure_live(&w)?;
        }

        let inst = self.instance.clone();
        let funds_prop = self
            .unreal
            .property(&inst, "Player Funds", "IntProperty")?;
        let funds = self
            .unreal
            .memory
            .read_val::<i32>(inst.address + funds_prop.offset as usize)?;
        let rep_prop = self
            .unreal
            .property(&inst, "Reputation on Rank", "IntProperty")?;
        let rank_reputation = self
            .unreal
            .memory
            .read_val::<i32>(inst.address + rep_prop.offset as usize)?;

        let speed = if let Some(w) = self.world.clone() {
            let td = self.unreal.property(&w, "TimeDilation", "FloatProperty")?;
            Some(
                self.unreal
                    .memory
                    .read_val::<f32>(w.address + td.offset as usize)? as f64,
            )
        } else {
            None
        };

        let forge_props = self.career_forge_properties()?;
        let career_weight = self
            .unreal
            .memory
            .read_val::<f64>(inst.address + forge_props.weight.offset as usize)?;
        let career_height = forge_props
            .height
            .and_then(|p| self.unreal.memory.read_val::<f64>(inst.address + p.offset as usize).ok())
            .filter(|v| v.is_finite());
        let career_skill = forge_props
            .skill
            .and_then(|p| self.unreal.memory.read_val::<f64>(inst.address + p.offset as usize).ok())
            .filter(|v| v.is_finite());

        if funds < 0 || speed.is_some_and(|s| !s.is_finite() || s <= 0.0) {
            return Err(TrainerError::Fatal(
                "Live funds or game speed validation failed.".into(),
            ));
        }
        if !career_weight.is_finite() {
            return Err(TrainerError::Fatal(
                "Live career physique validation failed.".into(),
            ));
        }

        let player_damage_rate = self
            .unreal
            .try_property(&inst, "Player Damage Rate", "DoubleProperty")?
            .and_then(|p| self.unreal.memory.read_val::<f64>(inst.address + p.offset as usize).ok())
            .filter(|v| v.is_finite());
        let npc_damage_rate = self
            .unreal
            .try_property(&inst, "NPC Damage Rate", "DoubleProperty")?
            .and_then(|p| self.unreal.memory.read_val::<f64>(inst.address + p.offset as usize).ok())
            .filter(|v| v.is_finite());

        let physique_editable = self.can_edit_career_physique()?;
        let wounded_mercenaries = self.wounded_mercenary_count()?;

        if let Some(ply) = self.combat.as_ref().map(|c| c.player.clone()) {
            let pid = self.process_id();
            Ok(TrainerStatus {
                message: format!("Attached to PID {pid} | player 0x{:X}", ply.address),
                health: Some(self.number(&ply, "Health")?),
                stamina: Some(self.number(&ply, "Stamina")?),
                consciousness: Some(self.number(&ply, "Consciousness")?),
                strength: Some(self.number(&ply, "Orientation Strength")?),
                funds,
                speed,
                opponents: self.opponents.len(),
                allies: self.allies.len(),
                wounded_mercenaries,
                combat_ready: true,
                exhaustion: Some(self.number(&ply, "Exhaustion")?),
                rank_reputation,
                career_weight: Some(career_weight),
                career_height,
                career_skill,
                physique_editable,
                player_damage_rate,
                npc_damage_rate,
            })
        } else {
            let pid = self.process_id();
            Ok(TrainerStatus {
                message: format!("Attached to PID {pid} | session ready; waiting for a fighter"),
                health: None,
                stamina: None,
                consciousness: None,
                strength: None,
                funds,
                speed,
                opponents: 0,
                allies: 0,
                wounded_mercenaries,
                combat_ready: false,
                exhaustion: None,
                rank_reputation,
                career_weight: Some(career_weight),
                career_height,
                career_skill,
                physique_editable,
                player_damage_rate,
                npc_damage_rate,
            })
        }
    }

    pub fn stop(&mut self) -> TrainerResult<()> {
        if self.unreal.memory.has_exited() {
            if !self.overrides.is_empty() {
                (self.notify)(
                    "Game exited normally; discarded overrides for the terminated process without writing.",
                );
            }
            self.overrides.clear();
            return Ok(());
        }
        let names: HashSet<String> = self.overrides.keys().map(|(_, n)| n.clone()).collect();
        let mut errors = Vec::new();
        for name in names {
            if let Err(e) = self.restore(&name) {
                errors.push(e.to_string());
            }
        }
        if !errors.is_empty() {
            return Err(TrainerError::Fatal(format!(
                "Some previous values could not be restored; the game may have unloaded them: {}",
                errors.join("; ")
            )));
        }
        Ok(())
    }

    pub fn verify(&mut self, log: &mut dyn Write, write_test: bool) -> TrainerResult<()> {
        let status = self.status()?;
        let _ = writeln!(log, "{status:?}");
        let forge_props = self.career_forge_properties()?;
        let _ = writeln!(
            log,
            "PASS career physique source: {} at reflected offset 0x{:X}; no physique writes.",
            forge_props.weight.name, forge_props.weight.offset
        );

        let _ = self.merc_health_layout()?;
        let inst = self.instance.clone();
        let wounded_arr = self
            .unreal
            .property(&inst, "Wounded Mercenaries IDs", "ArrayProperty")?;
        if wounded_arr.size != 16 {
            return Err(TrainerError::Fatal(
                "Unexpected array size for Wounded Mercenaries IDs.".into(),
            ));
        }
        let _ = writeln!(
            log,
            "PASS career mercenaries health & wounded-ID bindings (wounded={}).",
            status.wounded_mercenaries
        );

        if !status.combat_ready {
            let _ = writeln!(
                log,
                "PASS session without fighter: funds and rank reputation resolved without a possessed pawn."
            );
            if write_test {
                self.verify_session_writes(log)?;
            }
            return Ok(());
        }

        let ply = self.player()?.clone();
        for &name in HEALTH_NAMES
            .iter()
            .chain(CONSCIOUSNESS_NAMES)
            .chain(PAIN_NAMES)
            .chain(STRENGTH_DOUBLE_NAMES)
            .chain(STRENGTH_TONUS_NAMES)
            .chain(LEG_ZERO_NAMES)
            .chain(LEG_TONUS_NAMES)
            .chain(
                [
                    "Stamina",
                    "Exhaustion",
                    "Bone Snapping",
                    "Equipment Weight To Strength",
                    "Equipment Weight To Strength Upper",
                ]
                .iter(),
            )
        {
            let val = self.number(&ply, name)?;
            let _ = writeln!(log, "{name}: {val:.3}");
        }
        for &name in STRENGTH_FLOAT_NAMES {
            let val = self.single_number(&ply, name)?;
            let _ = writeln!(log, "{name}: {val:.3}");
        }
        for &name in LEG_CLEAR_BOOL_NAMES {
            let prop = self.unreal.boolean_property(&ply, name)?;
            let val = self
                .unreal
                .memory
                .read_val::<u8>(ply.address + prop.offset as usize)?
                != 0;
            let _ = writeln!(log, "{name}: {val}");
        }
        let muscle_rate = self.number(&ply, "Muscle Rate")?;
        let mass_scale = self.number(&ply, "Mass Scale (Set in BP)")?;
        let _ = writeln!(
            log,
            "Spawned physique: Muscle Rate={muscle_rate}; mass scale={mass_scale}"
        );

        let all = self.unreal.all_objects(false)?;
        let mut hostiles = Vec::new();
        for o in all {
            if o.address != ply.address
                && o.outer == ply.outer
                && self.unreal.is_a(&o, "Willie_BP_C")?
                && self.hostile(&o)?
            {
                hostiles.push(o);
            }
        }
        for hostile in &hostiles {
            self.unreal.ensure_live(hostile)?;
            for &name in &["Health", "Stamina", "Consciousness"] {
                let _ = self.number(hostile, name)?;
            }
            let _ = self.unreal.boolean_property(hostile, "Invulnerable")?;
        }
        let _ = writeln!(
            log,
            "Hostile NPCs resolved: {}; player excluded; same-team allies excluded.",
            hostiles.len()
        );
        if !hostiles.is_empty() {
            let _ = writeln!(
                log,
                "PASS weaken-enemies health, stamina, consciousness and invulnerability bindings."
            );
        }
        let allies = self.scan_allies(&ply)?;
        for ally in &allies {
            self.unreal.ensure_live(ally)?;
            for &name in &["Health", "Stamina", "Consciousness"] {
                let _ = self.number(ally, name)?;
            }
            let _ = self.unreal.boolean_property(ally, "Invulnerable")?;
        }
        let _ = writeln!(log, "Allied NPCs resolved: {}.", allies.len());
        let match_bindings = self.resolve_force_win_bindings()?;
        let _ = writeln!(
            log,
            "PASS force-win bindings: {} hostile character(s), {} AI controller(s), game mode {}, abyss {}.",
            match_bindings.hostiles.len(),
            match_bindings.controllers.len(),
            if match_bindings.game_mode.is_none() {
                "optional/unavailable"
            } else {
                "validated"
            },
            if match_bindings.abyss_level.is_none() {
                "not in abyss"
            } else {
                "validated"
            }
        );

        if !write_test {
            return Ok(());
        }

        let mut saved: Vec<(GameObject, GameProperty, Vec<u8>)> = Vec::new();
        fn check_prop(
            trainer: &mut Trainer,
            saved: &mut Vec<(GameObject, GameProperty, Vec<u8>)>,
            log: &mut dyn Write,
            obj: &GameObject,
            prop: &GameProperty,
            expected: &[u8],
        ) -> TrainerResult<()> {
            let old = trainer
                .unreal
                .memory
                .read_bytes(obj.address + prop.offset as usize, prop.size as usize)?;
            saved.push((obj.clone(), prop.clone(), old));
            trainer.put(obj, prop, expected, false)?;
            let actual = trainer
                .unreal
                .memory
                .read_bytes(obj.address + prop.offset as usize, prop.size as usize)?;
            if actual != expected {
                return Err(TrainerError::Fatal(format!(
                    "Write verification failed: {}",
                    prop.name
                )));
            }
            let _ = writeln!(log, "PASS write/readback {}: {:02X?}", prop.name, actual);
            Ok(())
        }

        let run_result: TrainerResult<()> = (|| {
            let invuln = self.unreal.property(&ply, "Invulnerable", "BoolProperty")?;
            check_prop(self, &mut saved, log, &ply, &invuln, &[1])?;
            for &(name, val) in &[("Bleeding", 0.0f64), ("Exhaustion", 0.0f64)] {
                let p = self.double_property(&ply, name)?;
                check_prop(self, &mut saved, log, &ply, &p, &val.to_le_bytes())?;
            }
            for &name in HEALTH_NAMES
                .iter()
                .chain(CONSCIOUSNESS_NAMES)
                .chain(["Stamina"].iter())
            {
                let p = self.double_property(&ply, name)?;
                check_prop(self, &mut saved, log, &ply, &p, &100.0f64.to_le_bytes())?;
            }
            for &name in PAIN_NAMES {
                let p = self.double_property(&ply, name)?;
                check_prop(self, &mut saved, log, &ply, &p, &0.0f64.to_le_bytes())?;
            }
            for &name in STRENGTH_DOUBLE_NAMES {
                let cur = self.number(&ply, name)?;
                let p = self.double_property(&ply, name)?;
                check_prop(self, &mut saved, log, &ply, &p, &(cur + 1.0).to_le_bytes())?;
            }
            for &name in STRENGTH_FLOAT_NAMES {
                let cur = self.single_number(&ply, name)?;
                let p = self.float_property(&ply, name)?;
                check_prop(self, &mut saved, log, &ply, &p, &(cur + 1.0).to_le_bytes())?;
            }
            let bs = self.double_property(&ply, "Bone Snapping")?;
            check_prop(self, &mut saved, log, &ply, &bs, &0.0f64.to_le_bytes())?;

            let world = self
                .world
                .clone()
                .ok_or_else(|| TrainerError::Transition("Waiting for the active world.".into()))?;
            let td = self
                .unreal
                .property(&world, "TimeDilation", "FloatProperty")?;
            check_prop(self, &mut saved, log, &world, &td, &1.1f32.to_le_bytes())?;

            let inst = self.instance.clone();
            let funds_val = self.status()?.funds;
            let next_funds = if funds_val == 1_000_000_000 {
                funds_val - 1
            } else {
                funds_val + 1
            };
            let funds_p = self.unreal.property(&inst, "Player Funds", "IntProperty")?;
            check_prop(self, &mut saved, log, &inst, &funds_p, &next_funds.to_le_bytes())?;

            let expected_orient = self.number(&ply, "Orientation Strength")? * 2.0;
            let opts = TrainerOptions {
                sovereign_ward: true,
                vital_restoration: true,
                endless_stamina: true,
                unshakable_composure: true,
                pain_immunity: true,
                chronos_dilation: true,
                game_speed: 1.1,
                titan_might: true,
                might_multiplier: 2.0,
                weightless_armor: true,
                iron_stance: true,
                zero_exhaustion: true,
                ..Default::default()
            };
            for _ in 0..20 {
                self.apply(&opts)?;
                let st = self.status()?;
                if st.health.unwrap_or(0.0) < 99.0
                    || st.stamina.unwrap_or(0.0) < 99.0
                    || st.consciousness.unwrap_or(0.0) < 99.0
                    || (st.strength.unwrap_or(0.0) - expected_orient).abs() > 0.001
                    || (st.speed.unwrap_or(0.0) - 1.1).abs() > 0.0001
                    || st.exhaustion.unwrap_or(1.0) > 0.01
                    || self.number(&ply, "Bone Snapping")? != 0.0
                {
                    return Err(TrainerError::Fatal(
                        "Continuous trainer application did not maintain requested thresholds."
                            .into(),
                    ));
                }
                thread::sleep(Duration::from_millis(15));
            }
            self.apply(&TrainerOptions::default())?;
            if !self.overrides.is_empty() {
                return Err(TrainerError::Fatal(
                    "Disabling features left outstanding overrides.".into(),
                ));
            }
            let _ = writeln!(log, "PASS 20 continuous Apply cycles and clean override restoration.");
            Ok(())
        })();

        let stop_res = self.stop();
        for (obj, prop, val) in saved.into_iter().rev() {
            self.unreal.ensure_live(&obj)?;
            self.unreal
                .memory
                .write_bytes(obj.address + prop.offset as usize, &val)?;
        }
        run_result?;
        stop_res?;
        let _ = writeln!(log, "Original values restored and read back.");
        Ok(())
    }

    fn verify_session_writes(&mut self, log: &mut dyn Write) -> TrainerResult<()> {
        let inst = self.instance.clone();
        for name in ["Player Funds", "Reputation on Rank"] {
            let prop = self.unreal.property(&inst, name, "IntProperty")?;
            let orig = self
                .unreal
                .memory
                .read_bytes(inst.address + prop.offset as usize, prop.size as usize)?;
            let current = i32::from_le_bytes(orig[0..4].try_into().unwrap());
            let test = if current == 1_000_000_000 {
                current - 1
            } else {
                current + 1
            };
            let res = if name == "Player Funds" {
                self.set_funds(test)
            } else {
                let opts = TrainerOptions {
                    renown_floor_enabled: true,
                    renown_floor_value: test,
                    ..Default::default()
                };
                self.apply(&opts)
            };
            let readback = self
                .unreal
                .memory
                .read_val::<i32>(inst.address + prop.offset as usize)?;
            let restore_res = self.put(&inst, &prop, &orig, false);
            res?;
            restore_res?;
            if readback != test {
                return Err(TrainerError::Fatal(format!("Menu write failed: {name}")));
            }
            let _ = writeln!(log, "PASS outside-fight write/readback: {name}.");
        }
        Ok(())
    }

    pub fn verify_combat(&mut self, log: &mut dyn Write) -> TrainerResult<()> {
        let ply = self.player()?.clone();
        let all = self.unreal.all_objects(false)?;
        let mut targets = Vec::new();
        for o in all {
            if o.address != ply.address
                && o.outer == ply.outer
                && self.unreal.is_a(&o, "Willie_BP_C")?
                && self.hostile(&o)?
                && self.number(&o, "Health")? > 0.0
            {
                targets.push(o);
            }
        }
        if targets.is_empty() {
            return Err(TrainerError::Fatal(
                "No living hostile NPCs. Enter a match before testing combat.".into(),
            ));
        }

        let opts = TrainerOptions {
            sovereign_ward: true,
            vital_restoration: true,
            endless_stamina: true,
            unshakable_composure: true,
            pain_immunity: true,
            arena_handicap: true,
            handicap_mode: EnemyHandicapMode::GlassJaw,
            ..Default::default()
        };

        let res: TrainerResult<()> = (|| {
            for i in 0..240 {
                self.apply(&opts)?;
                let st = self.status()?;
                if st.health.unwrap_or(0.0) < 99.0
                    || st.stamina.unwrap_or(0.0) < 99.0
                    || st.consciousness.unwrap_or(0.0) < 99.0
                {
                    return Err(TrainerError::Fatal(
                        "Player protection thresholds failed during combat test.".into(),
                    ));
                }
                if i % 40 == 0 {
                    let _ = writeln!(
                        log,
                        "Player {:.1} HP, {:.1} stam, {:.1} consc; {} targets.",
                        st.health.unwrap_or(0.0),
                        st.stamina.unwrap_or(0.0),
                        st.consciousness.unwrap_or(0.0),
                        st.opponents
                    );
                }
                thread::sleep(Duration::from_millis(15));
            }
            self.apply(&opts)?;
            for target in &targets {
                self.unreal.ensure_live(target)?;
                let h = self.number(target, "Health")?;
                let s = self.number(target, "Stamina")?;
                let c = self.number(target, "Consciousness")?;
                if h > 2.0 || s > 2.0 || c > 2.0 {
                    return Err(TrainerError::Fatal(format!(
                        "Easy Win thresholds failed for 0x{:X}.",
                        target.address
                    )));
                }
                let _ = writeln!(
                    log,
                    "PASS NPC 0x{:X}: health {h:.2}, stamina {s:.2}, consciousness {c:.2}.",
                    target.address
                );
            }
            Ok(())
        })();

        let stop_res = self.stop();
        res?;
        stop_res?;
        let _ = writeln!(
            log,
            "PASS combat-time protection and hostile-only Easy Win weakening."
        );
        Ok(())
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

// ============================================================================
// Worker Thread & Shared UI Bridge
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkBadge {
    Disconnected,
    Linking,
    InTheArena,
    OptionsArmed,
    BetweenBouts,
    WaitingForGame,
    Disarmed,
    LinkLost,
    Applying,
}

impl LinkBadge {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "DISCONNECTED",
            Self::Linking => "CONNECTING",
            Self::InTheArena => "IN MATCH",
            Self::OptionsArmed => "IN MENU (ARMED)",
            Self::BetweenBouts => "LOADING SCENE",
            Self::WaitingForGame => "WAITING FOR GAME",
            Self::Disarmed => "ALL OFF",
            Self::LinkLost => "ERROR",
            Self::Applying => "APPLYING",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PendingCommand {
    SetFunds(i32),
    AddFunds(i32),
    CareerForge(CareerForgeRequest),
    MendNow,
    HealAllies,
    ForceWin,
}

#[derive(Debug, Clone)]
pub struct BridgeSnapshot {
    pub badge: LinkBadge,
    pub connection_text: String,
    pub status: TrainerStatus,
    pub linked: bool,
    pub session_available: bool,
    pub backup_path: Option<PathBuf>,
    pub fatal_error: Option<String>,
    pub events: Vec<String>,
}

impl Default for BridgeSnapshot {
    fn default() -> Self {
        Self {
            badge: LinkBadge::Disconnected,
            connection_text: "Choose your options. Waiting for the game...".into(),
            status: TrainerStatus::default(),
            linked: false,
            session_available: false,
            backup_path: None,
            fatal_error: None,
            events: Vec::new(),
        }
    }
}

struct SharedState {
    options: TrainerOptions,
    commands: Vec<PendingCommand>,
    snapshot: BridgeSnapshot,
}

pub struct ControllerBridge {
    shared: Arc<Mutex<SharedState>>,
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    log_sink: Arc<dyn Fn(&str) + Send + Sync>,
}

impl ControllerBridge {
    pub fn new(log_sink: Arc<dyn Fn(&str) + Send + Sync>) -> Self {
        Self {
            shared: Arc::new(Mutex::new(SharedState {
                options: TrainerOptions::default(),
                commands: Vec::new(),
                snapshot: BridgeSnapshot::default(),
            })),
            stop_flag: None,
            worker: None,
            log_sink,
        }
    }

    pub fn set_options(&self, options: TrainerOptions) {
        self.shared.lock().options = options;
    }

    pub fn options(&self) -> TrainerOptions {
        self.shared.lock().options.clone()
    }

    pub fn snapshot(&self) -> BridgeSnapshot {
        self.shared.lock().snapshot.clone()
    }

    pub fn push_event(&self, line: &str) {
        (self.log_sink)(line);
        let mut guard = self.shared.lock();
        guard.snapshot.events.push(line.to_string());
        if guard.snapshot.events.len() > 160 {
            let drain = guard.snapshot.events.len() - 160;
            guard.snapshot.events.drain(0..drain);
        }
    }

    pub fn queue_command(&self, cmd: PendingCommand) {
        let mut guard = self.shared.lock();
        match &cmd {
            PendingCommand::SetFunds(_) | PendingCommand::AddFunds(_) => {
                guard.snapshot.badge = LinkBadge::Applying;
                guard.snapshot.connection_text = "Treasury write queued...".into();
            }
            PendingCommand::CareerForge(_) => {
                guard.snapshot.connection_text = "Career forge write queued...".into();
            }
            PendingCommand::MendNow => {
                guard.snapshot.badge = LinkBadge::Applying;
                guard.snapshot.connection_text = "Mending active fighter...".into();
            }
            PendingCommand::HealAllies => {
                guard.snapshot.badge = LinkBadge::Applying;
                guard.snapshot.connection_text = "Healing allies & career mercenaries...".into();
            }
            PendingCommand::ForceWin => {
                guard.snapshot.badge = LinkBadge::Applying;
                guard.snapshot.connection_text = "Resolving current bout...".into();
            }
        }
        guard.commands.push(cmd);
    }

    pub fn clear_fatal(&self) {
        self.shared.lock().snapshot.fatal_error = None;
    }

    pub fn is_running(&self) -> bool {
        self.worker.is_some()
    }

    pub fn start_linking(&mut self, repaint_ctx: Option<egui::Context>) {
        self.stop_linking(false);
        let stop = Arc::new(AtomicBool::new(false));
        self.stop_flag = Some(stop.clone());

        {
            let mut guard = self.shared.lock();
            guard.snapshot.linked = true;
            guard.snapshot.session_available = false;
            guard.snapshot.fatal_error = None;
            guard.snapshot.badge = LinkBadge::Linking;
            guard.snapshot.connection_text =
                "Resolving and validating Unreal runtime properties...".into();
        }
        self.push_event("Linking to Half Sword...");

        let shared = self.shared.clone();
        let log_sink = self.log_sink.clone();

        let handle = thread::spawn(move || {
            let mut trainer: Option<Trainer> = None;
            let mut backup_path: Option<PathBuf> = None;
            let mut waiting_state: Option<LinkBadge> = None;
            let mut previous_process: Option<GameProcessIdentity> = None;
            let mut next_status = Instant::now();

            let record_event = |msg: &str| {
                (log_sink)(msg);
                let mut g = shared.lock();
                g.snapshot.events.push(msg.to_string());
                if g.snapshot.events.len() > 160 {
                    let drain = g.snapshot.events.len() - 160;
                    g.snapshot.events.drain(0..drain);
                }
            };

            while !stop.load(Ordering::Relaxed) {
                let step_result: TrainerResult<()> = (|| {
                    if trainer.is_none() {
                        let shared_notify = shared.clone();
                        let sink = log_sink.clone();
                        let mut t = Trainer::connect(
                            Box::new(move |msg| {
                                (sink)(msg);
                                let mut g = shared_notify.lock();
                                g.snapshot.events.push(msg.to_string());
                                if g.snapshot.events.len() > 160 {
                                    let drain = g.snapshot.events.len() - 160;
                                    g.snapshot.events.drain(0..drain);
                                }
                            }),
                            backup_path.clone(),
                            previous_process,
                        )?;
                        if let Some(prev) = previous_process {
                            if prev != t.process_identity() {
                                drop(t);
                                backup_path = None;
                                let shared_notify = shared.clone();
                                let sink = log_sink.clone();
                                t = Trainer::connect(
                                    Box::new(move |msg| {
                                        (sink)(msg);
                                        let mut g = shared_notify.lock();
                                        g.snapshot.events.push(msg.to_string());
                                    }),
                                    None,
                                    None,
                                )?;
                            }
                        }
                        let initial = t.status()?;
                        previous_process = Some(t.process_identity());
                        {
                            let mut g = shared.lock();
                            g.snapshot.session_available = true;
                            g.snapshot.backup_path = t.backup_path.clone();
                            g.snapshot.status = initial.clone();
                            g.snapshot.badge = if initial.combat_ready {
                                LinkBadge::InTheArena
                            } else {
                                LinkBadge::OptionsArmed
                            };
                            g.snapshot.connection_text = initial.message.clone();
                        }
                        if waiting_state.is_some() {
                            record_event(&format!("Automatically reattached: {}", initial.message));
                        } else {
                            record_event(&initial.message);
                        }
                        waiting_state = None;
                        next_status = Instant::now();
                        trainer = Some(t);
                        if let Some(ctx) = &repaint_ctx {
                            ctx.request_repaint();
                        }
                    }

                    let (opts, pending) = {
                        let mut g = shared.lock();
                        (g.options.clone(), std::mem::take(&mut g.commands))
                    };

                    let t = trainer.as_mut().unwrap();
                    t.apply(&opts)?;

                    let mut force_status_refresh = false;
                    for cmd in pending {
                        match cmd {
                            PendingCommand::SetFunds(v) => {
                                t.set_funds(v)?;
                                force_status_refresh = true;
                            }
                            PendingCommand::AddFunds(d) => {
                                t.add_funds(d)?;
                                force_status_refresh = true;
                            }
                            PendingCommand::CareerForge(req) => {
                                t.set_career_forge(&req)?;
                                force_status_refresh = true;
                            }
                            PendingCommand::MendNow => {
                                t.mend_now()?;
                                force_status_refresh = true;
                            }
                            PendingCommand::HealAllies => {
                                t.heal_allies_and_mercenaries()?;
                                force_status_refresh = true;
                            }
                            PendingCommand::ForceWin => {
                                t.force_win()?;
                                force_status_refresh = true;
                            }
                        }
                    }

                    if force_status_refresh || Instant::now() >= next_status {
                        let st = t.status()?;
                        let b_path = t.backup_path.clone();
                        let mut g = shared.lock();
                        g.snapshot.session_available = true;
                        g.snapshot.backup_path = b_path;
                        g.snapshot.badge = if st.combat_ready {
                            LinkBadge::InTheArena
                        } else {
                            LinkBadge::OptionsArmed
                        };
                        g.snapshot.connection_text = st.message.clone();
                        g.snapshot.status = st;
                        next_status = Instant::now() + Duration::from_millis(200);
                        if let Some(ctx) = &repaint_ctx {
                            ctx.request_repaint();
                        }
                    }

                    Ok(())
                })();

                match step_result {
                    Ok(()) => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(TrainerError::Unavailable) => {
                        let badge = LinkBadge::WaitingForGame;
                        if waiting_state != Some(badge) {
                            record_event("Waiting for Half Sword process...");
                        }
                        waiting_state = Some(badge);
                        {
                            let mut g = shared.lock();
                            g.commands.clear();
                            g.snapshot.session_available = false;
                            g.snapshot.badge = badge;
                            g.snapshot.connection_text =
                                "Waiting for Half Sword. Your selections will resume when you play."
                                    .into();
                            g.snapshot.status = TrainerStatus {
                                message: g.snapshot.connection_text.clone(),
                                ..Default::default()
                            };
                        }
                        if let Some(mut t) = trainer.take() {
                            let _ = t.stop();
                        }
                        backup_path = None;
                        if let Some(ctx) = &repaint_ctx {
                            ctx.request_repaint();
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                    Err(TrainerError::Transition(msg)) => {
                        let badge = LinkBadge::BetweenBouts;
                        if waiting_state != Some(badge) {
                            record_event(&format!("Automatic reattachment pending: {msg}"));
                        }
                        waiting_state = Some(badge);
                        {
                            let mut g = shared.lock();
                            g.commands.clear();
                            g.snapshot.session_available = false;
                            g.snapshot.badge = badge;
                            g.snapshot.connection_text =
                                "Loading the next scene. Selected features resume automatically."
                                    .into();
                            g.snapshot.status.combat_ready = false;
                            g.snapshot.status.health = None;
                            g.snapshot.status.stamina = None;
                            g.snapshot.status.consciousness = None;
                            g.snapshot.status.exhaustion = None;
                            g.snapshot.status.physique_editable = false;
                        }
                        if let Some(mut t) = trainer.take() {
                            let _ = t.stop();
                        }
                        if let Some(ctx) = &repaint_ctx {
                            ctx.request_repaint();
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                    Err(TrainerError::Fatal(msg)) => {
                        record_event(&format!("Stopped: {msg}"));
                        if let Some(mut t) = trainer.take() {
                            let _ = t.stop();
                        }
                        let mut g = shared.lock();
                        g.commands.clear();
                        g.snapshot.linked = false;
                        g.snapshot.session_available = false;
                        g.snapshot.badge = LinkBadge::LinkLost;
                        g.snapshot.connection_text = format!("Stopped: {msg}");
                        g.snapshot.fatal_error = Some(msg);
                        if let Some(ctx) = &repaint_ctx {
                            ctx.request_repaint();
                        }
                        break;
                    }
                }
            }

            if let Some(mut t) = trainer.take() {
                if let Err(e) = t.stop() {
                    record_event(&format!("Restore warning: {e}"));
                }
            }
        });

        self.worker = Some(handle);
    }

    pub fn stop_linking(&mut self, disarm_toggles: bool) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let mut g = self.shared.lock();
        g.commands.clear();
        if disarm_toggles {
            g.options.disarm_toggles();
        }
        g.snapshot.linked = false;
        g.snapshot.session_available = false;
        g.snapshot.badge = LinkBadge::Disarmed;
        g.snapshot.connection_text = if disarm_toggles {
            "All features off. Link to the game when you are ready.".into()
        } else {
            "Paused listening. Your staged options are retained.".into()
        };
        g.snapshot.status = TrainerStatus {
            message: g.snapshot.connection_text.clone(),
            ..Default::default()
        };
    }
}

impl Drop for ControllerBridge {
    fn drop(&mut self) {
        self.stop_linking(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_struct_bounds_validation() {
        let character = GameProperty {
            name: "Player Character".into(),
            kind: "StructProperty".into(),
            offset: 0x260,
            size: 0x240,
            metadata: 1,
        };
        let weight = GameProperty {
            name: "Weight_Test".into(),
            kind: "DoubleProperty".into(),
            offset: 0x20,
            size: 8,
            metadata: 2,
        };
        let composed = compose_struct_double_property(
            &character,
            &weight,
            0xD00,
            "Weight_",
            "Player Character.Weight",
        )
        .unwrap();
        assert_eq!(composed.offset, 0x280);

        let bad_cases = [
            (
                character.clone(),
                GameProperty {
                    offset: -1,
                    ..weight.clone()
                },
            ),
            (
                character.clone(),
                GameProperty {
                    offset: 0x239,
                    ..weight.clone()
                },
            ),
            (
                character.clone(),
                GameProperty {
                    kind: "FloatProperty".into(),
                    size: 4,
                    ..weight.clone()
                },
            ),
            (
                GameProperty {
                    offset: i32::MAX - 1,
                    ..character.clone()
                },
                weight.clone(),
            ),
            (
                GameProperty {
                    size: 0,
                    ..character
                },
                weight,
            ),
        ];
        for (c, m) in bad_cases {
            assert!(compose_struct_double_property(
                &c,
                &m,
                0xD00,
                "Weight_",
                "Player Character.Weight"
            )
            .is_err());
        }
    }

    #[test]
    fn tarray_header_validation() {
        let mut valid = [0u8; 16];
        valid[0..8].copy_from_slice(&0x1234_5678i64.to_le_bytes());
        valid[8..12].copy_from_slice(&71i32.to_le_bytes());
        valid[12..16].copy_from_slice(&102i32.to_le_bytes());
        assert_eq!(validate_tarray_header(&valid).unwrap(), 71);

        let empty_null = [0u8; 16];
        assert_eq!(validate_tarray_header(&empty_null).unwrap(), 0);

        assert!(validate_tarray_header(&[0u8; 12]).is_err());

        let mut neg_num = valid;
        neg_num[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(validate_tarray_header(&neg_num).is_err());

        let mut max_lt_num = valid;
        max_lt_num[12..16].copy_from_slice(&50i32.to_le_bytes());
        assert!(validate_tarray_header(&max_lt_num).is_err());

        let mut null_ptr_nonempty = valid;
        null_ptr_nonempty[0..8].copy_from_slice(&0i64.to_le_bytes());
        assert!(validate_tarray_header(&null_ptr_nonempty).is_err());
    }

    #[test]
    fn bitset_allocation_checks() {
        let words = [0b0000_0101u32, 0b1000_0000_0000_0000_0000_0000_0000_0000u32];
        assert!(bitset_is_allocated(&words, 0));
        assert!(!bitset_is_allocated(&words, 1));
        assert!(bitset_is_allocated(&words, 2));
        assert!(!bitset_is_allocated(&words, 31));
        assert!(bitset_is_allocated(&words, 63));
        assert!(!bitset_is_allocated(&words, 64));
    }
}
