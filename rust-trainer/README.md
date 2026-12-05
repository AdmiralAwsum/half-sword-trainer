# Half Sword Trainer — Rust Crate (`rust-trainer`)

Native Windows x64 Rust implementation (**v2.0.0**) of **Half Sword Trainer — The Fool's Favour** for **Half Sword 0.7 Hotfix 4 (Steam build 26820056)**.

For the complete player guide, hotkey table, and feature-by-feature reference, see [../README.md](../README.md) and [../CHANGELOG.md](../CHANGELOG.md).

## Crate Modules

* [`src/main.rs`](./src/main.rs): GUI launcher (`eframe::run_native`, `1240x840`, min `1060x720`), embedded icon, error logger, and CLI flag router (`--self-test`, `--verify-save-repair`, `--inspect`, `--verify`, `--test-writes`, `--test-combat`).
* [`src/memory.rs`](./src/memory.rs): RAII Win32 `OpenProcess` / `ReadProcessMemory` / `WriteProcessMemory` / Toolhelp32 / PE section parser and `TrainerError` state handling.
* [`src/unreal.rs`](./src/unreal.rs): Dynamic UE5 `.data` scanner (`FNamePool` & `FUObjectArray`), `FName` decoder, `UStruct`/`FField` property resolver, and object-serial liveness checks.
* [`src/options.rs`](./src/options.rs): `TrainerOptions`, `EnemyHandicapMode`, `LoadoutPreset`, `CareerForgeRequest`, and range validation.
* [`src/trainer.rs`](./src/trainer.rs): Core `Trainer` session/combat binder, reversible overrides engine, automatic `SaveGames` session backup, `mend_now`, `force_win`, `set_funds`, `set_career_forge`, and background `ControllerBridge` worker.
* [`src/save_repair.rs`](./src/save_repair.rs): Offline UE5 GVAS `GameProgress.sav` inspector, atomic `Dead Opponents` cleaner with SHA-256 backup/readback verification, and self-test suite.
* [`src/sha256.rs`](./src/sha256.rs): Pure-Rust RFC 6234 streaming SHA-256 implementation with NIST test vectors.
* [`src/diagnostics.rs`](./src/diagnostics.rs): Blueprint & reflection dumper (`--inspect`).
* [`src/theme.rs`](./src/theme.rs): Dark-gold medieval palette, system typography loader (`Palatino Linotype`, `Segoe UI`, `Consolas`), Windows 11 DWM dark titlebar helper, and custom `egui::Painter` widgets.
* [`src/ui.rs`](./src/ui.rs): `FoolsFavourApp` (`eframe::App`), `F1`–`F9` Win32 hotkey poller, 4-tab layout, and multi-resolution text-overlap/bounds staging self-test (`verify_staging`).
* [`build.rs`](./build.rs): Embeds [`assets/FoolsFavour.ico`](./assets/FoolsFavour.ico) and Win32 `VERSIONINFO` using Windows Kits `rc.exe`.

## Build & Verification

```powershell
cargo test
cargo rustc --bin HalfSwordTrainer --release -- -D warnings
New-Item -ItemType Directory -Force -Path .\dist\current | Out-Null
Copy-Item .\target\release\HalfSwordTrainer.exe .\dist\current\HalfSwordTrainer.exe -Force
.\dist\current\HalfSwordTrainer.exe --self-test
Get-Content .\dist\current\verification.txt
```
