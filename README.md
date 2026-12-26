# BiS Analytics

Addon und Windows-Tool für World of Warcraft Forever: wertet deine Kämpfe aus und zeigt passende Items und BiS-Listen für alle Klassen und Skillungen.

**Download:** [neueste Version](https://github.com/dandulox/BiS-Analytics/releases/latest) – die Datei `BiSAnalytics-….zip` laden und nach `World of Warcraft\_forever_` entpacken. Danach `BiS-Analytics-Tool\BiS-Analytics.exe` starten. Die Anleitung liegt als `LIESMICH.md` in der Zip.

Ab Version 1.1.3 aktualisieren sich Tool und Addon selbst. Jede Version ist signiert.

## Quellcode

- `Interface/AddOns/BiSAnalytics` – das Addon (Lua)
- `Kampfbuch-Tool` – das Windows-Tool (Rust; Oberfläche in `web/index.html`, Fenster mit Tauri in `app`)

Tests: `cargo test --lib` in `Kampfbuch-Tool`. Konsolenversion bauen: `cargo build --release`. Fenster bauen: `cargo tauri build --no-bundle` in `Kampfbuch-Tool/app` (braucht die [Tauri-CLI](https://tauri.app/)). Mit der GNU-Toolchain darf der Zielordner keine Leerzeichen enthalten, sonst `CARGO_TARGET_DIR` setzen.

Zum Spielen brauchst du nur den Download oben. Ein selbst gebautes Tool ersetzt sich beim nächsten Update durch die offizielle Version; ausschalten unter **Ansicht → Automatisch aktualisieren**.

Kein offizielles Produkt von Blizzard Entertainment.
