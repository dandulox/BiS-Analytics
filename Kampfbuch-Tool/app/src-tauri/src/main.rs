//! BiS Analytics (App): ein eigenes Fenster neben WoW, das dasselbe Webfenster wie kampfbuch.exe zeigt.
//!
//! Läuft kampfbuch.exe schon (Port 8738 belegt), zeigt die App nur deren Fenster an.
//! Sonst startet sie den Analyzer aus der Bibliothek `kampfbuch` selbst im Hintergrund.
//! Optionen wie bei kampfbuch.exe (z. B. `--upload <url>`) werden durchgereicht.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

const NORMAL: (f64, f64) = (1040.0, 760.0);
const KOMPAKT: (f64, f64) = (420.0, 560.0);

#[derive(Clone, Copy)]
struct Prefs {
    oben: bool,
    kompakt: bool,
    update: bool,
}

fn prefs_path() -> PathBuf {
    kampfbuch::tool_dir().join("daten").join("app-einstellungen.txt")
}

fn load_prefs() -> Prefs {
    let t = fs::read_to_string(prefs_path()).unwrap_or_default();
    let on = |k: &str| t.lines().any(|l| l.trim() == format!("{}=1", k));
    Prefs { oben: on("oben"), kompakt: on("kompakt"), update: !t.lines().any(|l| l.trim() == "update=0") }
}

fn save_prefs(p: Prefs) {
    let path = prefs_path();
    if let Some(d) = path.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(path, format!("oben={}\nkompakt={}\nupdate={}\n", p.oben as u8, p.kompakt as u8, p.update as u8));
}

fn server_up(port: u16) -> bool {
    let a = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&a, Duration::from_millis(250)).is_ok()
}

fn url(port: u16, kompakt: bool) -> tauri::Url {
    let s = format!("http://127.0.0.1:{}/{}", port, if kompakt { "?kompakt=1" } else { "" });
    s.parse().expect("gültige URL")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut o = kampfbuch::parse_args(&args);
    o.once = false;
    o.web = true;
    let port = o.port;
    let prefs = load_prefs();
    // Update vor dem Fenster: dann startet gleich die neue Version, ohne dass sich etwas nach vorn drängt
    if !args.iter().any(|a| a == "--kein-update") && !server_up(port) {
        let (wow, dir) = (o.wow.clone(), kampfbuch::tool_dir().join("daten"));
        if prefs.update {
            match kampfbuch::update::run(&wow, &dir) {
                Ok(true) => {
                    if let Ok(exe) = std::env::current_exe() {
                        if std::process::Command::new(exe).args(&args).arg("--kein-update").spawn().is_ok() {
                            return;
                        }
                    }
                }
                Ok(false) => {}
                Err(e) => eprintln!("Update: {}", e),
            }
        }
    }
    // läuft das Tool lange, alle 6 Stunden nachsehen
    {
        let (wow, dir) = (o.wow.clone(), kampfbuch::tool_dir().join("daten"));
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(6 * 3600));
            if load_prefs().update {
                if let Err(e) = kampfbuch::update::run(&wow, &dir) {
                    eprintln!("Update: {}", e);
                }
            }
        });
    }
    if !server_up(port) {
        std::thread::spawn(move || kampfbuch::run(o));
        let t = Instant::now();
        while !server_up(port) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    tauri::Builder::default()
        .setup(move |app| {
            let oben = CheckMenuItem::with_id(app, "oben", "Immer im Vordergrund", true, prefs.oben, Some("Ctrl+T"))?;
            let kompakt = CheckMenuItem::with_id(app, "kompakt", "Kompakt", true, prefs.kompakt, Some("Ctrl+K"))?;
            let neu = MenuItem::with_id(app, "neu", "Neu laden", true, Some("F5"))?;
            let update = CheckMenuItem::with_id(app, "update", "Automatisch aktualisieren", true, prefs.update, None::<&str>)?;
            let ansicht = Submenu::with_items(
                app,
                "Ansicht",
                true,
                &[&oben, &kompakt, &PredefinedMenuItem::separator(app)?, &update, &neu],
            )?;
            let menu = Menu::with_items(app, &[&ansicht])?;
            let (w, h) = if prefs.kompakt { KOMPAKT } else { NORMAL };
            let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url(port, prefs.kompakt)))
                .title("BiS Analytics")
                .inner_size(w, h)
                .min_inner_size(320.0, 260.0)
                .always_on_top(prefs.oben)
                .menu(menu)
                .build()?;
            let (o2, k2) = (oben.clone(), kompakt.clone());
            let u2 = update.clone();
            app.on_menu_event(move |app, ev| {
                let Some(win) = app.get_webview_window("main") else { return };
                let p = Prefs {
                    oben: o2.is_checked().unwrap_or(false),
                    kompakt: k2.is_checked().unwrap_or(false),
                    update: u2.is_checked().unwrap_or(true),
                };
                match ev.id().as_ref() {
                    "oben" => {
                        let _ = win.set_always_on_top(p.oben);
                        save_prefs(p);
                    }
                    "kompakt" => {
                        let (w, h) = if p.kompakt { KOMPAKT } else { NORMAL };
                        let _ = win.set_size(LogicalSize::new(w, h));
                        let _ = win.navigate(url(port, p.kompakt));
                        save_prefs(p);
                    }
                    "update" => save_prefs(p),
                    "neu" => {
                        let _ = win.navigate(url(port, p.kompakt));
                    }
                    _ => {}
                }
            });
            let _ = win;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("BiS Analytics konnte nicht starten");
}
