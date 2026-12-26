# BiS Analytics – Addon und Windows-Tool

Wertet deine Kämpfe in WoW Forever aus und zeigt dazu passende Items und BiS-Listen – für alle neun Klassen und alle Skillungen.

| Teil | Ort | Aufgabe |
|---|---|---|
| Addon **BiS Analytics** | `Interface\AddOns\BiSAnalytics` | sucht Items, erstellt BiS-Listen, speichert deine Werte; Fenster `/bisa` |
| Programm **BiS-Analytics.exe** | `BiS-Analytics-Tool` | liest das Kampflog, zeigt Kampf, Item-Empfehlung und BiS-Liste, schreibt gemessene Gewichte fürs Addon |

## Installation

1. WoW ganz beenden.
2. Den Inhalt der Zip in den Ordner `World of Warcraft\_forever_` entpacken (dort, wo `Interface` liegt).
3. WoW starten. Hattest du vorher „Wie doll haut?“, lösche dessen Ordner `Interface\AddOns\WieDollHaut`, sonst laufen beide Addons parallel. Alte Messwerte werden dann nicht übernommen.
4. `BiS-Analytics-Tool\BiS-Analytics.exe` starten. Windows warnt eventuell, weil das Programm nicht signiert ist.

Empfohlen, aber nicht nötig: QuestieDB, AtlasLoot und Polestar liefern die Fundorte. Items ohne bekannten Fundort werden nicht gezeigt.

## Updates

Das Tool sieht beim Start und alle 6 Stunden auf GitHub nach und installiert neue Versionen von Tool und Addon selbst. Danach im Spiel `/reload` eingeben. Installiert wird nur, was mit dem Schlüssel des Entwicklers signiert ist; gesendet werden keine Daten. Ausschalten: Menü **Ansicht → Automatisch aktualisieren**. Die vorige Addon-Version liegt in `daten\update\vorher`.

## Benutzung

1. Im Spiel `/combatlog` einschalten und kämpfen. „Erweitertes Kampflog“ in den Spieloptionen (Netzwerk) aktivieren.
2. Das Tool zeigt den letzten Kampf: Schaden, Heilung, Verlauf und die Items, die für die gespielte Skillung am meisten bringen.
   Über der Kampfliste lässt sie sich auf **Raidbosse** umschalten: jeder Bossversuch ohne Trash, je Raid und Tag, mit Ausgang und Restleben.
   Bei jedem Boss steht die **Stat-Gewichtung in %** aus genau diesem Kampf (alle Werte zusammen = 100 %; ab 20 s Kampfdauer, nicht für Tanks).
   Als Heiler zeigt der Kampfverlauf deine **Heilkurve** (HPS); Überheilung und DPS lassen sich darunter dazuschalten.
   Zu jedem Kampf ab 20 s gibt es eine eigene **BiS-Liste** mit der Gewichtung dieses Kampfs; **BiS gesamt** gilt über alle Kämpfe.
   **Waffen** werden immer als Ganzes verglichen: Zweihandwaffe gegen Waffenhand + Schildhand zusammen.
   Empfohlen wird nur Beute der **aktuellen Phase**. Neue Raids zählen automatisch mit, sobald du sie einmal betreten hast.
   Bei Bossen zählt die ganze Begegnung vom Pull bis zum Ende.
   Im Spiel zeigt jeder **Item-Tooltip** das Plus oder Minus gegenüber dem angelegten Teil (Shift: alle Skillungen; `/bisa tooltip` schaltet es ab).
   Auch im Tool: Maus über ein Item zeigt am Tooltip **Plus/Minus und Wertunterschiede** zum angelegten Teil, bei der Liste eines Kampfs mit dessen Gewichtung.
3. `/reload`: Das Addon übernimmt die gemessenen Gewichte, und das Tool bekommt Item-Suche und BiS-Listen aus dem Addon.

Die Skillung wird aus den Talenten erkannt (Druide: Gestalt). Unter `/bisa` → „Items“ lässt sie sich fest wählen.
Weitere BiS-Listen: `/bisa` → „BiS-Listen“, Klasse, Skillung und Stufe wählen, „Liste erstellen“, danach `/reload`.

Befehle: `/bisa` Fenster · `/bisa items` neu suchen · `/bisa status` Prüfung · `/bisa stand <Notiz>` Werte benennen. `/wdh` geht weiter.

## Wie bewertet wird

- Ohne eigene Kämpfe gelten **Richtwerte** aus Classic-Formeln. Ab 5 Kämpfen und 60 Sekunden in einer Rolle ersetzt das Tool sie durch **gemessene** Gewichte. Tank-Werte bleiben Richtwerte.
- Itemwerte kommen aus dem Spielclient.
- **Setboni:** Boni mit festen Werten (z. B. Heilung, Krit, Mana alle 5 s) zählen beim Vergleich mit dem Angelegten und in „Beste Kombination“. Boni mit Bedingung oder Chance stehen nur als Text da. Die Stückzahl eines Bonus, den du gerade trägst, ist manchmal geschätzt (mit „?“), bis das Addon ihn einmal inaktiv gesehen hat.
- **Nicht bewertet:** Benutzen- und Zufallseffekte.

## Netz und Daten

- Alles bleibt auf deinem PC. Das Tool lädt nur das Charakterbild aus dem Blizzard-Arsenal (`--kein-arsenal` schaltet das ab) und zeigt Wowhead-Tooltips.
- `daten\auswertung.json` enthält die volle Auswertung zum Weiterverarbeiten.
- Optionen: `--wow <Ordner>`, `--log <Datei>`, `--port 8738`, `--kein-sync`, `--keine-gruppe`, `--kein-arsenal`, `--voll` (zusätzlich Gruppen-Begegnungen in `daten\`).

## Entwicklung

`cargo test` · `cargo build --release` (Konsole, `kampfbuch.exe`) · `cargo tauri build --no-bundle` in `app` (Fenster, wird zu `BiS-Analytics.exe`).
