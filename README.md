# Half Sword Trainer — The Fool's Favour

A standalone native Windows x64 **Rust** trainer for **Half Sword 0.6.1.5** (Steam build **24185754**). Trainer version **2.0.1 (Native Rust Edition)**.

See [CHANGELOG.md](./CHANGELOG.md) for the full version history. The active Rust source lives in [`./rust-trainer`](./rust-trainer); the legacy `v1.7.0` C#/WinForms source remains in the repository root for historical reference.

## Download & Quick Start

1. Download `HalfSwordTrainer-v2.0.1-win-x64.zip` from [Releases](https://github.com/AdmiralAwsum/half-sword-trainer/releases/latest).
2. Extract **all** files to a writable folder and run `HalfSwordTrainer.exe`. Do not run it directly inside the ZIP (`backups\` and `trainer-errors.log` are written next to the executable).
3. **Zero runtime dependencies**: compiled as a single native Windows x64 binary (`eframe`/`egui` + Win32 APIs). No `.NET` Desktop Runtime, Cheat Engine, DLL injection, game file patching, or external loader is required.
4. Run at the same elevation as Half Sword. Only one running Half Sword instance is supported.

The trainer begins listening automatically even before Half Sword is launched, retaining all selected toggles, sliders, and numeric inputs across loading screens and game restarts:
* **`LINK TO GAME` / `RECONNECT`**: attaches or resumes listening without clearing your staged options.
* **`TURN ALL OFF [F9]`**: stops listening, turns off every toggle, and restores reversible overrides.
* **Status Medallion**: displays `IN MATCH` (active fighter possessed), `IN MENU (ARMED)` (game session ready), `LOADING SCENE` (writes paused during transitions), `WAITING FOR GAME` (game closed), `CONNECTING`, `ALL OFF`, or `ERROR`.

---

## Global In-Game Hotkeys (`F1`–`F9`)

Global hotkeys work while Half Sword is in focus and can be enabled/disabled from the **`HOTKEYS (F1-F9): ON / OFF`** switch in the top command bar:

| Key | Action | Scope |
| :--- | :--- | :--- |
| **`F1`** | Toggle **Invulnerability (God Mode)** | Active fighter |
| **`F2`** | Toggle **Infinite Health & No Bleeding** | Active fighter |
| **`F3`** | Toggle **Infinite Stamina** | Active fighter |
| **`F4`** | Toggle **Never Knocked Out** | Active fighter |
| **`F5`** | Toggle **Super Strength** | Active fighter |
| **`F6`** | Toggle **Game Speed (Slow-Mo / Fast)** | Active world |
| **`F7`** | Toggle **Weak Enemies** | Hostile NPCs in level |
| **`F8`** | Trigger **Heal Now** (one-shot full heal) | Active fighter |
| **`F9`** | **Turn All Off** (disarm & restore overrides) | Entire trainer |

---

## Quick Presets (Left Panel)

Located directly beneath the embedded jester portrait for one-click staging:
* **God Mode**: turns on Invulnerability, Infinite Health & No Bleeding, Infinite Stamina, Never Knocked Out, Unbreakable Legs, No Pain, and No Exhaustion.
* **Infinite Stamina**: turns on Infinite Stamina, No Exhaustion, and No Pain while keeping normal damage.
* **Super Juggernaut**: enables **God Mode** plus **5.0x Super Strength** and **No Armor Weight Penalty**.
* **Slow-Mo (0.6x)**: sets **Game Speed** to `0.60x`, **Super Strength** to `2.0x`, and enables Infinite Stamina, Never Knocked Out, and Unbreakable Legs.
* **`ALL OFF`**: clears every toggle without resetting your custom slider or numeric values.

---

## Complete Feature Reference

### Always-Visible Top Telemetry & Match Actions
* **HEALTH / STAMINA / CONSCIOUSNESS**: live 10-segment telemetry bars (`--` when outside a fight), with live `Exh` (Exhaustion) readout.
* **Heal Now (`[F8]`)**: one-shot combat heal that refills general + all 10 named body-part health zones (11 zones total), stamina, consciousness, consciousness cap, and leg consciousness to `100`, while clearing bleeding, exhaustion, groin/liver/upper/lower body/leg pain, and leg break/dislocation flags without leaving continuous locks enabled.
* **Force Win / Unstick** (two-step confirmation: **`FORCE WIN / UNSTICK`** → **`CLICK TO CONFIRM WIN`**): combat-only one-shot action:
  * **Arena bouts**: clears stuck death flags on hostile `Willie_BP_C` fighters and `AI_BP_C` controllers, briefly restores hostiles (`50.0`) so Unreal can re-run their death transition, drops them to `-100.0`, and sets `Enemy Count = 0`, `All Enemies Dead = true`, and `Match Won = true` on `BP_HalfSwordGameMode_C`.
  * **Career Abyss** (`Abyss_Map_Open_EA_C`): clears remaining queued souls (`Current Opponents`, `Dead Opponents`, `Number of Souls in Hell`), finishes active enemies, and clears `Enemy Array` so the game's escape sequence triggers and returns you to the Tavern with carried loot. (In endless Free Mode Abyss, finishes active enemies without modifying Career `Dead Opponents`.)
  * Cannot be undone for the current bout/run and does not promise career rewards or tournament progression.

### Tab 1 — `PLAYER & ENEMIES`
* **Invulnerability (God Mode) `[F1]`**: continuously and reversibly holds `Willie_BP_C.Invulnerable = true`.
* **Infinite Health & No Bleeding `[F2]`**: continuously refills `Health`, `Head Health`, `Body Upper Health`, `Body Lower Health`, `Arm_R Health`, `Arm_L Health`, `Leg_R Health`, `Leg_L Health`, `Neck Health`, `Back Health`, and `Head Health (Crush)` to `100`, and holds `Bleeding = 0`. Cannot reattach severed limbs or resurrect an already-dead character—enable before taking fatal damage.
* **Infinite Stamina `[F3]`**: continuously holds `Stamina = 100`.
* **Never Knocked Out `[F4]`**: continuously holds `Consciousness`, `Consciousness Cap`, and `Consciousness 2 (Legs)` at `100`.
* **Unbreakable Legs**: reversibly holds player-only `Bone Snapping = 0` (hostile NPCs remain unaffected), clears `Leg R/L Broken`, `Leg R/L Dislocated`, and `Pain Leg R/L`, keeps `Consciousness 2 (Legs) = 100`, and applies the leg joint tonus configured on Tab 2 (default `2.5x`). Enable before taking leg hits; cannot repair an already-broken joint.
* **No Pain**: continuously clears `Ball Pain`, `Liver Pain`, and (when present) `Pain Lower Body` and `Pain Upper Body` to `0`.
* **No Exhaustion**: continuously holds `Exhaustion = 0` so stamina recovery never degrades.
* **Protect & Heal Teammates (Mercenaries)**: continuously holds `Invulnerable = true` (reversibly) and full vitals/stamina/consciousness on living same-team allies (`Team Int != 0` and matching the player's team; FFA `Team Int == 0` fighters are excluded), while restoring `GI_Settings_C.Mercenaries Health` records to `100` and clearing `Wounded Mercenaries IDs` so hired mercenaries never miss the next match. Includes the one-shot **`HEAL ALLIES & MERCENARIES`** button (works both in combat and in the Tavern).
* **Weak Enemies `[F7]`**: targets living hostile `Willie_BP_C` NPCs in the player's current level only (excludes the possessed player and same-team allies; team `0` uses the game's free-for-all rule), with 3 selectable modes:
  * **`1-Hit Kill / KO`**: clears hostile `Invulnerable` and clamps `Health <= 1`, `Consciousness <= 1`, and `Stamina = 0`. Finish enemies normally; does not grant a match win directly.
  * **`0 Enemy Stamina`**: drains hostile `Stamina = 0` while leaving their health untouched for full-HP duels.
  * **`Easy Knockouts`**: clamps hostile `Consciousness <= 15` and `Stamina <= 25` without cutting health.

### Tab 2 — `STRENGTH & SPEED`
* **Super Strength `[F5]`** (`1.0x–50.0x`, default `3.0x`, chips `1.5x / 3x / 5x / 10x / 25x / 50x`): scales live physical-animation orientation/angular drive (`Orientation Strength`, `Angular Strength`), force ceilings (`Max Linear Force`, `Max Angular Force`), and grab limits (`R Grab Force Limit`, `L Grab Force Limit`) from their original baselines, removes armor weight penalties (`Equipment Weight To Strength` & `Upper` = `1.0`), and holds `All Body Tonus = 100` plus upper-body/arm tonus `>= 1.0`. Extreme multipliers can destabilize physics; disabling restores original baseline drive/force values.
* **No Armor Weight Penalty**: standalone reversible toggle that holds `Equipment Weight To Strength` and `Equipment Weight To Strength Upper` at `1.0` without scaling strength multipliers.
* **Unbreakable Legs & Stiffness** (`1.0x–5.0x`, default `2.5x`, chips `1.5x / 2.5x / 3.5x / 5.0x`): synced with **Unbreakable Legs** on Tab 1 and adjusts `Leg R Tonus` and `Leg L Tonus`.
* **Game Speed (Slow-Mo / Fast) `[F6]`** (`0.10x–5.00x`, default `1.00x`, chips `0.25x / 0.50x / 1.00x / 1.50x / 2.00x`): reversibly holds `WorldSettings.TimeDilation`. Extreme values can destabilize physics.
* **Damage Multipliers**: reversibly scales `Player Damage Rate` (`0.0x–5.0x`) and `NPC Damage Rate` (`0.0x–10.0x`) on `GI_Settings_C` with live readbacks.

### Tab 3 — `MONEY & CAREER`
* **Money (Player Funds)**: displays live purse value and allows exact writes (`0–1,000,000,000`) via **`SET MONEY`** or one-click grants (**`+1,000`**, **`+10,000`**, **`+100,000`**, **`MAX (1B)`**). Menus may need reopening to refresh displayed currency; normal game saves may persist the change.
* **Rank Reputation (Unlock Tournaments)**: while enabled, holds `Reputation on Rank` at or above the entered floor (default `1,500`, chips `50 / 300 / 750 / 1500 / 5000`); never lowers reputation you already earned. Meets the `50–1,500` thresholds in the game's tournament generator, though other daily/event conditions still apply normally.
* **Character Size & Build (Next Spawn)**: career-menu-only editor (disabled in combat and Free Mode). Reads the saved `Player Character` passport without clamping and lets you apply **`Muscle / Weight`** (`0.0` lean, `0.5` default, `1.0` normal max, `2.0–10.0` giant/overpowered; presets `Lean (0)`, `Default (0.5)`, `Max (1)`, `Giant (4)`, `Titan (10)`), plus optional **`Height`** (`0.0–2.0`) and **`Skill`** (`0.0–1.0`) for the next character spawn. Leave combat, apply in a career menu, then spawn into a match so the game rebuilds morphs, mass, and joints together.

### Tab 4 — `SAVE REPAIR & LOGS`
* **Repair Bloated Save (`GameProgress.sav`)**: available completely offline without launching Half Sword. Clears accumulated entries in the game's `Dead Opponents` array in `GameProgress.sav`:
  1. Exit Half Sword completely and wait for Steam Cloud to finish syncing.
  2. Click **`CHECK SAVE SIZE`** to inspect `GameProgress.sav` (displays current MiB, stored opponent count, and expected repaired size).
  3. Click **`CONFIRM REPAIR`** (or **`CANCEL`** to abort).
  4. The surgeon creates a SHA-256-verified backup in `backups\save-repair-<timestamp>\GameProgress.sav`, rewrites only the top-level `Dead Opponents` array to empty (`0` items), verifies every single byte outside that array matches the original, re-verifies that Half Sword is still closed and the source file hasn't changed, atomically replaces `GameProgress.sav`, and verifies the installed file's SHA-256.
  5. Unsupported, ambiguous, duplicate, or truncated GVAS layouts are refused without touching your save; an already-empty `Dead Opponents` array is a safe no-op. Note: removes dead-opponent history, not just paint blobs, and Steam Cloud conflicts should be resolved carefully.
* **Automatic Save Backups**: before the first memory write of any session (and after a game restart), copies `%LOCALAPPDATA%\HalfSwordUE5\Saved\SaveGames` to `backups\session-<timestamp>` beside the executable; aborts the write if backup fails. Click **`OPEN BACKUPS FOLDER`** to inspect or restore backups (close the game before restoring manually).
* **Activity Log**: live scrollable session log inside the UI; errors and session events are also appended to `trainer-errors.log` beside the executable.

---

## Runtime Safety & Reflection Architecture

* Discovers Unreal Engine 5 `FNamePool` and `FUObjectArray` dynamically in the game module's `.data` section, then resolves all fields via `UStruct` / `FField` reflection with explicit type, byte-size, struct-bounds, and boolean-layout checks instead of hardcoded gameplay offsets.
* Validates object-array identity and serial numbers (`EnsureLive`) and `LocalPlayer` <-> `PlayerController` back-references before every write.
* Scene transitions, GC, and normal game exits cleanly pause writes and discard stale overrides rather than writing to freed addresses.
* Reversible overrides (`Invulnerable`, `TimeDilation`, `Super Strength` drive/force caps, `No Armor Weight Penalty`, `Bone Snapping`, and `Damage Multipliers`) are restored when disabled, on **`TURN ALL OFF [F9]`**, or on clean exit if the target object is still live and unaltered by the game.

---

## Build & Verification (Rust)

Build outputs go into `rust-trainer/target`; published binaries and local `backups/` / `*.log` / `verification.txt` are excluded from Git via `.gitignore`.

```powershell
cd .\rust-trainer

# Run unit tests + multi-resolution layout & zero-text-overlap tests + GVAS save-repair tests
cargo test

# Build zero-warning Release executable
cargo rustc --bin HalfSwordTrainer --release -- -D warnings

# Publish standalone executable
New-Item -ItemType Directory -Force -Path .\dist\current | Out-Null
Copy-Item .\target\release\HalfSwordTrainer.exe .\dist\current\HalfSwordTrainer.exe -Force

# Run offline self-tests (writes verification.txt beside the EXE)
Start-Process .\dist\current\HalfSwordTrainer.exe -ArgumentList '--self-test' -Wait
Get-Content .\dist\current\verification.txt
```

### Supported CLI Verification Flags
* `--self-test`: validates option/preset/disarm retention, layout bounds & zero pairwise text collisions across all 4 tabs at `1060x720`, `1240x840`, and `1920x1080`, combat/menu availability guards, and the full GVAS save-repair fixture & abort test suite without touching your game or real save.
* `--verify-save-repair`: tests `GameProgress.sav` repair on a temporary copy, verifying SHA-256 backup/result integrity while leaving your original save untouched.
* `--verify`: validates live Unreal bindings, hostile NPC targeting, Force Win bindings, and career physique offsets against a running Half Sword instance without writing.
* `--test-writes`: tests player/session writes with immediate readback and restoration in a safe scene.
* `--test-combat`: tests player protection and hostile weakening thresholds during an active fight (NPC injuries intentionally remain).
* `--inspect`: dumps live Unreal object/property/bytecode diagnostics to `inspection.txt`.

---

## Unofficial Fan Project

Half Sword and its game artwork belong to their respective owners. This tool is not affiliated with or endorsed by the game developers. The jester portrait is game artwork supplied for this interface; no ownership of that artwork is claimed. Use at your own risk, keep independent save backups, and do not assume the trainer will prevent every possible death or physics-related injury.
