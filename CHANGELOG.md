# Changelog

## v2.0.1 - 2026-12-16

- **Half Sword 0.6.1.5 Rollback Compatibility (Steam Build 24185754)**:
  - Fixed live `Willie_BP_C` validation, `Heal Now`, `Unbreakable Legs`, and `Force Win / Unstick` bindings against the rolled-back `0.6.1.5` build by removing `0.7`-only properties (`Heart Health`, `Temperature`, `Leg R/L Dislocation State`, `Leg R/L Strain`, `Legs Tonus Far Step`, `Vertex Paint Saving Initiated`, and `Match Won (Player)`).
  - Updated `Unbreakable Legs` and `Heal Now` to clear `0.6.1.5`'s `Leg R Broken`, `Leg L Broken`, `Leg R Dislocated`, and `Leg L Dislocated` booleans (plus `OPTIONAL_PAIN_NAMES` in `Heal Now`), covering all 11 remaining health zones (`Health` + 10 body-part health zones).
  - Added **Career Abyss Escape** support to **Force Win / Unstick** (`Abyss_Map_Open_EA_C`): clears remaining queued souls (`Current Opponents`, `Dead Opponents`, `Number of Souls in Hell`), finishes active Abyss enemies, and clears `Enemy Array` so the escape-to-Tavern sequence triggers automatically (without modifying Career `Dead Opponents` in endless Free Mode Abyss).
  - Added **Protect & Heal Teammates (Mercenaries)** toggle and one-shot **Heal Allies & Mercenaries** button on Tab 1: keeps living same-team allies (`Team Int != 0`) invulnerable and healed during combat, restores `GI_Settings_C.Mercenaries Health` (`Str_Character_Body_Condition`) records to `100`, and clears `Wounded Mercenaries IDs` so hired mercenaries stay healthy for the next match.
- **Removed Options No Longer Relevant in `0.6.1.5`**:
  - Removed **Normal Body Temperature** (`Temperature` survival mechanic does not exist in `0.6.1.5`) and the telemetry `Temp` subline (replaced with `KO Gauge`).
  - Removed **Unlock All Combat Moves** (`Skill Unlock Body Crouch/Dodge/Kick/Slomo` have zero Blueprint bytecode references in `0.6.1.5`).
  - Removed **Body Fat** from **Character Size & Build** (`Str_Passport_Character1` in `0.6.1.5` only contains `Height_`, `Weight_`, and `Skill_`).
- **Kept & Verified Active in `0.6.1.5`**: `Invulnerability`, `Infinite Health & No Bleeding`, `Infinite Stamina`, `Never Knocked Out`, `Unbreakable Legs`, `No Pain`, `No Exhaustion`, `Weak Enemies`, `Super Strength`, `No Armor Weight Penalty`, `Game Speed`, `Damage Multipliers`, `Money`, `Rank Reputation`, `Character Size & Build` (`Weight`, `Height`, `Skill`), `Force Win / Unstick`, and `Repair Bloated Save`.

Validation: `cargo test` (10/10 unit, `TArray`/bitset validation, GVAS save-repair, and multi-resolution UI bounds/zero-overlap checks at `1060x720`, `1240x840`, and `1920x1080`) passed, `cargo rustc --bin HalfSwordTrainer --release -- -D warnings` built with 0 warnings, `--self-test` passed, read-only `--verify` attached cleanly to live Half Sword `0.6.1.5` (`PID 28284`) across both Abyss and arena scenes and validated all player, session, physique, Force-Win/Abyss, and mercenary health/wounded-ID bindings, and `--verify-save-repair` reduced a temporary copy of the `0.6.1.5` `GameProgress.sav` from `3,275,352` to `1,220,441` bytes (`77 -> 0` Dead Opponents) with SHA-256 backup and unrelated-byte verification.

## v2.0.0 - 2026-12-05

- **Complete Native Rust Rebuild (`rust-trainer/`)**: Rebuilt **Half Sword Trainer — The Fool's Favour** from scratch in Rust (`eframe`/`egui` 0.29, Win32 process/memory & DWM APIs, pure-Rust RFC 6234 SHA-256, and embedded multi-resolution icon/`VERSIONINFO` resources) as a standalone Windows x64 executable with zero `.NET` runtime dependency.
- **Redesigned UI & Plain-English Controls**:
  - Replaced the single long WinForms scroll stack with a 4-tab dark-gold medieval layout (`PLAYER & ENEMIES`, `STRENGTH & SPEED`, `MONEY & CAREER`, `SAVE REPAIR & LOGS`), an always-visible 4-card telemetry deck (**HEALTH**, **STAMINA**, **CONSCIOUSNESS**, and **MATCH ACTIONS**), an embedded jester portrait with **Quick Presets**, and inline confirmation banners.
  - Renamed every toggle, badge, and action to direct, scannable names (`Invulnerability (God Mode)`, `Infinite Health & No Bleeding`, `Infinite Stamina`, `Never Knocked Out`, `Unbreakable Legs`, `No Pain`, `No Exhaustion`, `Normal Body Temperature`, `Weak Enemies`, `Super Strength`, `No Armor Weight Penalty`, `Unlock All Combat Moves`, `Game Speed`, `Damage Multipliers`, `Money`, `Rank Reputation`, `Character Size & Build`, `Repair Bloated Save`).
- **New & Expanded Features**:
  - **Global In-Game Hotkeys (`F1`–`F9`)**: Toggle core options (`F1`–`F7`), trigger one-shot `Heal Now` (`F8`), or `Turn All Off` (`F9`) while Half Sword is focused, with a header `HOTKEYS (F1-F9): ON / OFF` toggle.
  - **Quick Presets**: One-click **God Mode**, **Infinite Stamina**, **Super Juggernaut**, and **Slow-Mo (0.6x)** loadouts plus **ALL OFF**.
  - **Heal Now (`[F8]`)**: Instant one-shot full mend for all 12 health zones, bleeding, stamina, consciousness, exhaustion, pain, and leg strain/dislocation.
  - **3-Mode Weak Enemies**: Choose between **1-Hit Kill / KO** (`<= 1` HP & consciousness, `0` stamina), **0 Enemy Stamina** (full-HP fights against winded foes), and **Easy Knockouts** (`<= 15` consciousness, `<= 25` stamina).
  - **Expanded Physics & Combat Controls**: Decoupled **No Armor Weight Penalty**, tunable **Unbreakable Legs & Stiffness** (`1.0x–5.0x` leg tonus), **Unlock All Combat Moves** (`Crouch`, `Dodge`, `Kick`, `Slomo`), and reversible **Damage Multipliers** (`Player Damage` `0.0x–5.0x`, `Enemy Damage` `0.0x–10.0x`).
  - **Expanded Money, Career & Save Tools**: Quick **Money** grants (`+1,000`, `+10,000`, `+100,000`, `MAX (1B)`), optional **Height** / **Body Fat** / **Skill** next-spawn overrides alongside **Muscle / Weight** (`0–10`), interactive **Check Save Size** inspector before repair, **Open Backups Folder**, and live **Activity Log**.

Validation: `cargo test` (8/8 unit, GVAS save-repair, and multi-resolution UI bounds/zero-overlap checks at `1060x720`, `1240x840`, and `1920x1080`) passed, `cargo rustc --release -- -D warnings` built with 0 warnings, `--self-test` passed, and `--verify-save-repair` reduced a temporary copy of a real Hotfix 4 `GameProgress.sav` from `45,321,988` to `1,831,457` bytes (`165 -> 0` Dead Opponents) with SHA-256 backup and unrelated-byte verification.

## v1.7.0 - 2026-11-27

- Replaced **Joint Drive Force** (`Muscle Power`, which only drives `Dismembered Body Constraints` on severed limbs) with **Super Strength** (`1.0–50.0x`, default `3.0x`). Multiplies live physical-animation orientation/angular drive (`Orientation Strength`, `Angular Strength`), force ceilings (`Max Linear Force`, `Max Angular Force`), and grab limits (`R/L Grab Force Limit`), removes armor weight strength penalties (`Equipment Weight To Strength`, `Equipment Weight To Strength Upper` = `1`), and holds `All Body Tonus` (`100`) and upper/arm tonus (`>= 1`). Multiplied overrides restore cleanly to their original baselines when disabled.
- Added **Strong Leg Joints** combat toggle: sets player-only `Bone Snapping` to `0` (reversibly, leaving hostile NPCs unaffected) to prevent hit-triggered knee/joint breaks, zeroes `Leg R/L Dislocation State`, `Leg R/L Strain`, and `Pain Leg R/L`, keeps `Consciousness 2 (Legs)` at `100` and `Legs Tonus Far Step` at `1`, and boosts `Leg R/L Tonus` to `2.5` for stiffer legs.
- Expanded **Career Body Build** (`Player Character.Weight`) range from `0–1` to `0–10` (`0` lean, `0.5` default, `1` normal max, `2–10` overpowered mass and strength on next spawn).

Validation: zero-warning Release build and publish, UI/staging/save-repair self-tests (`--self-test`) passed. Live `Willie_BP_C` property types/sizes and Blueprint bytecode verified against Half Sword 0.7 Hotfix 4; gameplay writes and combat outcomes were not tested.

## v1.6.0 - 2026-11-23

- Updated compatibility information for Half Sword 0.7 Hotfix 4, Steam build
  26820056, and checked fighter and match bindings against the running game.
- Reworded options to explain what they do, including renaming Motor Power to
  **Joint Drive Force** and clarifying its experimental physics-only role.
- Added descriptive tooltips and layout checks for option labels.

Validation: zero-warning Release build, UI and save-repair safety self-tests,
read-only player, hostile and match bindings, and save-repair verification on
a copy of the Hotfix 4 save. No gameplay writes or combat outcomes were tested.

## v1.5.0 - 2026-11-20

- Added **REPAIR SAVE BLOAT**, an offline, confirmed repair that empties only
  the top-level `Dead Opponents` array in `GameProgress.sav`.
- Each repair creates and verifies a fresh original backup, preserves all
  unrelated bytes, atomically replaces the save, and verifies the installed
  result. Empty arrays are left alone; unsupported or damaged layouts are refused.
- Refuses repair while the game is running and rechecks before replacement.
  Listening is paused without losing staged trainer options.
- Added focused safety tests and `--verify-save-repair`, which validates the
  repair on a temporary copy without replacing the real save.
- Updated the supported game version to Half Sword 0.7.0.3 (Steam build
  26737211) and verified the live runtime bindings against the installed build.

Validation: zero-warning Release build, staging/safety self-tests, and a real
save copy reduced from 95,753,097 to 2,438,367 bytes (260 dead opponents removed),
with byte preservation and original/backup hashes verified.

## v1.3.0 - 2026-11-15

- Added a separate, menu-only career physique editor. It updates the next-spawn
  character source rather than changing a running fighter's morphs and physics
  independently. Applied values may persist through normal saves.
- Renamed the old Muscle Power control to Motor Power and clarified that it
  edits a physics-joint drive parameter, not visible muscle size.
- Added saved-physique readback, conservative input limits, transition
  cancellation, and menu-only availability checks.
- Expanded read-only diagnostics for physique and physics-motor calculations.

Validation: zero-warning Release build and focused self-tests. A live career
menu edit to 0.5 produced a fresh fighter with Muscle Rate 0.5 and mass scale
1.125. The player confirmed normal appearance and no rubberbanding in that
test. The physique card was visually checked at normal and minimum sizes.

## v1.2.1 - 2026-11-15

- Moved **UNSTICK MATCH** out of the connection controls and beside the live
  vital signs, with a distinct warning treatment for the irreversible action.
- Improved the button's spacing and added layout checks for default and
  minimum window sizes. It remains available only with an active fighter.
- Disabled the match action immediately when a scene transition starts or the
  game exits.

## v1.2.0 - 2026-11-15

- Fixed Easy Win softlocks by clearing invulnerability on hostile fighters
  before clamping their health, including fighters already down.
- Added the combat-only **UNSTICK MATCH** action. It resets stuck death and
  vertex-paint flags, briefly restores hostile fighters so the game can retry
  their death transition, then marks the active match won and enemies defeated.
- Validates the active game-mode, fighter, and AI properties and Boolean
  layouts before the one-shot action writes anything.
- Discards a queued Force Win if the player or game changes during a transition.
- Updated the UI and documentation to describe the irreversible match-state
  changes and the effect on NPC invulnerability.

Validation: zero-warning Release build, `--self-test`, and read-only `--verify`
against the installed game. The Force Win action itself was not triggered during
validation, to avoid changing the active match.

## v1.1.0 - 2026-11-15

- Made gameplay options selectable before a fight and retained them through
  automatic game launch and match reconnection.
- Added No Exhaustion, Ideal Temperature, and a configurable Reputation on Rank
  minimum.
- Enabled funds and rank-reputation editing outside combat.
- Added a distinct multi-resolution application icon.
- Fixed normal game exit and runtime teardown handling.
