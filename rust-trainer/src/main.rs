#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnostics;
mod memory;
mod options;
mod save_repair;
mod sha256;
mod theme;
mod trainer;
mod ui;
mod unreal;

use eframe::egui;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use trainer::{ControllerBridge, Trainer};
use ui::{decode_icon_data, FoolsFavourApp};
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

fn app_dir() -> PathBuf {
    save_repair::app_dir()
}

pub fn append_error_log(message: &str) {
    let path = app_dir().join("trainer-errors.log");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{ts}] {message}");
    }
}

fn attach_parent_console() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn run_cli_to_file<F>(filename: &str, task: F) -> i32
where
    F: FnOnce(&mut dyn Write) -> Result<(), String>,
{
    attach_parent_console();
    let path = app_dir().join(filename);
    let mut file = match fs::File::create(&path) {
        Ok(f) => f,
        Err(err) => {
            eprintln!("Cannot create {}: {err}", path.display());
            return 1;
        }
    };
    match task(&mut file) {
        Ok(()) => 0,
        Err(err) => {
            let _ = writeln!(file, "FAILED: {err}");
            eprintln!("FAILED: {err}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if let Some(flag) = args.get(1).map(|s| s.as_str()) {
        let code = match flag {
            "--self-test" => run_cli_to_file("verification.txt", |log| {
                ui::verify_staging(log)?;
                save_repair::verify_self_tests(log)?;
                Ok(())
            }),
            "--verify-save-repair" => {
                run_cli_to_file("verification.txt", |log| save_repair::verify_save_copy(log))
            }
            "--inspect" => run_cli_to_file("inspection.txt", |log| {
                diagnostics::inspect(log).map_err(|e| e.to_string())
            }),
            "--verify" | "--test-writes" | "--test-combat" => {
                run_cli_to_file("verification.txt", |log| {
                    let mut trainer = Trainer::connect(Box::new(append_error_log), None, None)
                        .map_err(|e| e.to_string())?;
                    if flag == "--test-combat" {
                        trainer.verify_combat(log).map_err(|e| e.to_string())
                    } else {
                        trainer
                            .verify(log, flag == "--test-writes")
                            .map_err(|e| e.to_string())
                    }
                })
            }
            _ => {
                attach_parent_console();
                eprintln!("Unknown argument: {flag}");
                1
            }
        };
        std::process::exit(code);
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Half Sword | The Fool's Favour (Royal Folio v2.0.1)")
        .with_inner_size([1240.0, 840.0])
        .with_min_inner_size([1060.0, 720.0]);
    if let Some(icon) = decode_icon_data() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let bridge = ControllerBridge::new(Arc::new(append_error_log));

    if let Err(err) = eframe::run_native(
        "Half Sword | The Fool's Favour",
        native_options,
        Box::new(move |cc| Ok(Box::new(FoolsFavourApp::new(cc, bridge)))),
    ) {
        append_error_log(&format!("GUI launch failure: {err}"));
    }
}
