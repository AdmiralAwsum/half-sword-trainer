#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyHandicapMode {
    /// Hostile Health <= 1, Consciousness <= 1, Stamina = 0 (one-hit finish).
    GlassJaw,
    /// Hostile Stamina = 0 only (full-HP swordfights against winded opponents).
    Winded,
    /// Hostile Consciousness <= 15, Stamina <= 25 (knockout-focused duels).
    Dazed,
}

impl EnemyHandicapMode {
    pub const ALL: [Self; 3] = [Self::GlassJaw, Self::Winded, Self::Dazed];

    pub fn label(self) -> &'static str {
        match self {
            Self::GlassJaw => "1-Hit Kill / KO",
            Self::Winded => "0 Enemy Stamina",
            Self::Dazed => "Easy Knockouts",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::GlassJaw => "Sets enemy HP & consciousness to <= 1 and stamina to 0.",
            Self::Winded => "Drains enemy stamina to 0 while keeping full enemy HP.",
            Self::Dazed => "Caps enemy consciousness at 15 and stamina at 25 for easy KOs.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadoutPreset {
    GodMode,
    InfiniteStaminaOnly,
    SuperJuggernaut,
    SlowMoCombat,
}

impl LoadoutPreset {
    pub const ALL: [Self; 4] = [
        Self::GodMode,
        Self::InfiniteStaminaOnly,
        Self::SuperJuggernaut,
        Self::SlowMoCombat,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::GodMode => "God Mode",
            Self::InfiniteStaminaOnly => "Infinite Stamina",
            Self::SuperJuggernaut => "Super Juggernaut",
            Self::SlowMoCombat => "Slow-Mo (0.6x)",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::GodMode => {
                "Invulnerability, Infinite Health, Infinite Stamina, Never Knocked Out, Unbreakable Legs, No Pain, No Exhaustion & Normal Temp."
            }
            Self::InfiniteStaminaOnly => {
                "Infinite Stamina, No Exhaustion, No Pain & Normal Temp (normal damage)."
            }
            Self::SuperJuggernaut => {
                "God Mode + 5x Super Strength, No Armor Weight & Unlock All Moves."
            }
            Self::SlowMoCombat => {
                "0.60x Game Speed + Infinite Stamina, Never Knocked Out, Unbreakable Legs & Unlock All Moves."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrainerOptions {
    // Tab I: Survival & Arena
    pub sovereign_ward: bool,
    pub vital_restoration: bool,
    pub endless_stamina: bool,
    pub unshakable_composure: bool,
    pub pain_immunity: bool,
    pub zero_exhaustion: bool,
    pub thermal_equilibrium: bool,
    pub arena_handicap: bool,
    pub handicap_mode: EnemyHandicapMode,

    // Tab II: Physics, Biomechanics & Pacing
    pub titan_might: bool,
    pub might_multiplier: f64,
    pub weightless_armor: bool,
    pub iron_stance: bool,
    pub leg_bracing_tonus: f64,
    pub master_footwork: bool,
    pub chronos_dilation: bool,
    pub game_speed: f64,
    pub custom_damage_rates: bool,
    pub player_damage_rate: f64,
    pub npc_damage_rate: f64,

    // Tab III: Career Progression
    pub renown_floor_enabled: bool,
    pub renown_floor_value: i32,
}

impl Default for TrainerOptions {
    fn default() -> Self {
        Self {
            sovereign_ward: false,
            vital_restoration: false,
            endless_stamina: false,
            unshakable_composure: false,
            pain_immunity: false,
            zero_exhaustion: false,
            thermal_equilibrium: false,
            arena_handicap: false,
            handicap_mode: EnemyHandicapMode::GlassJaw,

            titan_might: false,
            might_multiplier: 3.0,
            weightless_armor: false,
            iron_stance: false,
            leg_bracing_tonus: 2.5,
            master_footwork: false,
            chronos_dilation: false,
            game_speed: 1.0,
            custom_damage_rates: false,
            player_damage_rate: 1.0,
            npc_damage_rate: 1.0,

            renown_floor_enabled: false,
            renown_floor_value: 1500,
        }
    }
}

impl TrainerOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !self.game_speed.is_finite() || !(0.1..=5.0).contains(&self.game_speed) {
            return Err("Game speed must be between 0.10x and 5.00x.".into());
        }
        if !self.might_multiplier.is_finite() || !(1.0..=50.0).contains(&self.might_multiplier) {
            return Err("Titan Might multiplier must be between 1.0x and 50.0x.".into());
        }
        if !self.leg_bracing_tonus.is_finite() || !(1.0..=5.0).contains(&self.leg_bracing_tonus) {
            return Err("Leg bracing tonus must be between 1.0x and 5.0x.".into());
        }
        if !self.player_damage_rate.is_finite() || !(0.0..=5.0).contains(&self.player_damage_rate) {
            return Err("Player damage rate must be between 0.0x and 5.0x.".into());
        }
        if !self.npc_damage_rate.is_finite() || !(0.0..=10.0).contains(&self.npc_damage_rate) {
            return Err("NPC damage rate must be between 0.0x and 10.0x.".into());
        }
        if !(0..=1_000_000_000).contains(&self.renown_floor_value) {
            return Err("Rank reputation floor must be between 0 and 1,000,000,000.".into());
        }
        Ok(())
    }

    pub fn reputation_target(&self, current: i32) -> i32 {
        current.max(self.renown_floor_value)
    }

    pub fn disarm_toggles(&mut self) {
        self.sovereign_ward = false;
        self.vital_restoration = false;
        self.endless_stamina = false;
        self.unshakable_composure = false;
        self.pain_immunity = false;
        self.zero_exhaustion = false;
        self.thermal_equilibrium = false;
        self.arena_handicap = false;
        self.titan_might = false;
        self.weightless_armor = false;
        self.iron_stance = false;
        self.master_footwork = false;
        self.chronos_dilation = false;
        self.custom_damage_rates = false;
        self.renown_floor_enabled = false;
    }

    pub fn player_tab_active_count(&self) -> usize {
        [
            self.sovereign_ward,
            self.vital_restoration,
            self.endless_stamina,
            self.unshakable_composure,
            self.iron_stance,
            self.pain_immunity,
            self.zero_exhaustion,
            self.thermal_equilibrium,
            self.arena_handicap,
        ]
        .into_iter()
        .filter(|&b| b)
        .count()
    }

    pub fn strength_tab_active_count(&self) -> usize {
        [
            self.titan_might,
            self.weightless_armor,
            self.master_footwork,
            self.iron_stance,
            self.chronos_dilation,
            self.custom_damage_rates,
        ]
        .into_iter()
        .filter(|&b| b)
        .count()
    }

    pub fn total_active_count(&self) -> usize {
        [
            self.sovereign_ward,
            self.vital_restoration,
            self.endless_stamina,
            self.unshakable_composure,
            self.pain_immunity,
            self.zero_exhaustion,
            self.thermal_equilibrium,
            self.arena_handicap,
            self.titan_might,
            self.weightless_armor,
            self.iron_stance,
            self.master_footwork,
            self.chronos_dilation,
            self.custom_damage_rates,
            self.renown_floor_enabled,
        ]
        .into_iter()
        .filter(|&b| b)
        .count()
    }

    pub fn apply_preset(&mut self, preset: LoadoutPreset) {
        self.disarm_toggles();
        match preset {
            LoadoutPreset::GodMode => {
                self.sovereign_ward = true;
                self.vital_restoration = true;
                self.endless_stamina = true;
                self.unshakable_composure = true;
                self.iron_stance = true;
                self.pain_immunity = true;
                self.zero_exhaustion = true;
                self.thermal_equilibrium = true;
            }
            LoadoutPreset::InfiniteStaminaOnly => {
                self.endless_stamina = true;
                self.pain_immunity = true;
                self.zero_exhaustion = true;
                self.thermal_equilibrium = true;
            }
            LoadoutPreset::SuperJuggernaut => {
                self.sovereign_ward = true;
                self.vital_restoration = true;
                self.endless_stamina = true;
                self.unshakable_composure = true;
                self.pain_immunity = true;
                self.zero_exhaustion = true;
                self.thermal_equilibrium = true;
                self.titan_might = true;
                self.might_multiplier = 5.0;
                self.weightless_armor = true;
                self.iron_stance = true;
                self.master_footwork = true;
            }
            LoadoutPreset::SlowMoCombat => {
                self.endless_stamina = true;
                self.unshakable_composure = true;
                self.iron_stance = true;
                self.master_footwork = true;
                self.titan_might = true;
                self.might_multiplier = 2.0;
                self.chronos_dilation = true;
                self.game_speed = 0.60;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CareerForgeRequest {
    pub weight: f64,
    pub height: Option<f64>,
    pub fat: Option<f64>,
    pub skill: Option<f64>,
}

impl Default for CareerForgeRequest {
    fn default() -> Self {
        Self {
            weight: 0.5,
            height: None,
            fat: None,
            skill: None,
        }
    }
}

pub fn validate_career_physique(value: f64) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=10.0).contains(&value) {
        return Err("Career muscle weight must be between 0.0 and 10.0.".into());
    }
    Ok(())
}

pub fn validate_career_forge(req: &CareerForgeRequest) -> Result<(), String> {
    validate_career_physique(req.weight)?;
    if let Some(h) = req.height {
        if !h.is_finite() || !(0.0..=2.0).contains(&h) {
            return Err("Career height must be between 0.0 and 2.0.".into());
        }
    }
    if let Some(f) = req.fat {
        if !f.is_finite() || !(-1.0..=1.0).contains(&f) {
            return Err("Career bulk/fat must be between -1.0 and 1.0.".into());
        }
    }
    if let Some(s) = req.skill {
        if !s.is_finite() || !(0.0..=1.0).contains(&s) {
            return Err("Career skill must be between 0.0 and 1.0.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_bounds_and_reputation_floor() {
        TrainerOptions::default().validate().unwrap();
        let mut opts = TrainerOptions {
            titan_might: true,
            might_multiplier: 50.0,
            ..Default::default()
        };
        opts.validate().unwrap();

        for bad in [0.99, 50.01, f64::NAN, f64::INFINITY] {
            opts.might_multiplier = bad;
            assert!(opts.validate().is_err());
        }

        let mut rep = TrainerOptions::default();
        for bad_rep in [-1, 1_000_000_001] {
            rep.renown_floor_value = bad_rep;
            assert!(rep.validate().is_err());
        }
        rep.renown_floor_value = 1500;
        assert_eq!(rep.reputation_target(45), 1500);
        assert_eq!(rep.reputation_target(2400), 2400);
    }

    #[test]
    fn disarm_clears_toggles_but_retains_numeric_values() {
        let mut opts = TrainerOptions::default();
        opts.apply_preset(LoadoutPreset::SuperJuggernaut);
        opts.game_speed = 1.75;
        opts.might_multiplier = 8.5;
        opts.renown_floor_enabled = true;
        opts.renown_floor_value = 2300;
        opts.handicap_mode = EnemyHandicapMode::Dazed;

        assert!(opts.total_active_count() > 0);
        opts.disarm_toggles();
        assert_eq!(opts.total_active_count(), 0);
        assert_eq!(opts.game_speed, 1.75);
        assert_eq!(opts.might_multiplier, 8.5);
        assert_eq!(opts.renown_floor_value, 2300);
        assert_eq!(opts.handicap_mode, EnemyHandicapMode::Dazed);
    }

    #[test]
    fn validates_career_forge_bounds() {
        for v in [0.0, 0.5, 1.0, 4.0, 10.0] {
            validate_career_physique(v).unwrap();
        }
        for v in [-0.01, 10.01, f64::NAN, f64::INFINITY] {
            assert!(validate_career_physique(v).is_err());
        }
        validate_career_forge(&CareerForgeRequest {
            weight: 3.5,
            height: Some(0.65),
            fat: Some(-0.5),
            skill: Some(1.0),
        })
        .unwrap();
    }
}
