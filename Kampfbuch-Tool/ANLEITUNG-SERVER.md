# Kampfbuch im Internet (eigener vServer)

Damit kannst du deine Auswertung auch am Handy oder auf einem anderen PC ansehen.
Dein Spiel-PC rechnet wie bisher. Er schickt nur die fertige `auswertung.json` an deinen Server.
Spieldateien und Kampflog bleiben auf dem PC.

```
Spiel-PC: kampfbuch.exe --upload  ──HTTPS + Token──▶  vServer: Caddy ─▶ kampfbuch-server
                                                           ▲
                                     Browser/Handy ────────┘  https://deine-domain/
```

## 1. Was du brauchst

- Einen kleinen Linux-vServer, z. B. mit Debian 12 oder Ubuntu 24.04. 1 vCPU und 1 GB RAM reichen.
  Den Server mietest du selbst bei einem Anbieter deiner Wahl.
- Eine Domain oder Subdomain, z. B. `kampfbuch.deinname.de`. Lege beim Domain-Anbieter einen
  **A-Eintrag** an, der auf die IPv4-Adresse des Servers zeigt. Bei IPv6 kommt ein AAAA-Eintrag dazu.
- Den SSH-Zugang zum Server. Der Anbieter schickt dir IP, Benutzer und Passwort oder Schlüssel.

## 2. Server einrichten (einmalig)

Am PC in PowerShell anmelden:

```powershell
ssh root@DEINE-SERVER-IP
```

Auf dem Server Docker installieren und eine Firewall setzen:

```sh
apt update && apt -y upgrade
curl -fsSL https://get.docker.com | sh
apt -y install ufw
ufw allow OpenSSH && ufw allow 80/tcp && ufw allow 443/tcp && ufw --force enable
```

## 3. Programm hochladen

Am PC eine zweite PowerShell öffnen. Hochgeladen werden nur Quelltext und Deploy-Dateien:

```powershell
cd "C:\Program Files (x86)\World of Warcraft\_forever_\Kampfbuch-Tool"
```

```powershell
ssh root@DEINE-SERVER-IP "mkdir -p /opt/kampfbuch"
```

```powershell
scp -r Cargo.toml Cargo.lock Dockerfile .dockerignore src web deploy root@DEINE-SERVER-IP:/opt/kampfbuch/
```

## 4. Einstellungen und Start

Wieder auf dem Server:

```sh
cd /opt/kampfbuch/deploy
cp .env.beispiel .env
openssl rand -hex 24        # Ausgabe = dein Upload-Token, notieren
nano .env                   # DOMAIN, KAMPFBUCH_TOKEN (und optional KAMPFBUCH_ANSICHT) eintragen
docker compose up -d --build
docker compose logs -f      # beenden mit Strg+C
```

Der erste Bau dauert ein paar Minuten. Danach holt Caddy automatisch ein HTTPS-Zertifikat.
Test im Browser: `https://deine-domain/gesund` muss `ok` zeigen.

`KAMPFBUCH_ANSICHT=name:passwort` schützt das Ansehen mit einem Login. Ohne diesen Eintrag sieht
jeder mit dem Link deine Auswertung. Hochladen klappt in beiden Fällen nur mit dem Token.

## 5. Spiel-PC: Upload einschalten

Der Upload ist standardmäßig **aus**. Zum Einschalten legst du den Token einmalig als Benutzervariable an:

```powershell
[Environment]::SetEnvironmentVariable("KAMPFBUCH_TOKEN", "DEIN-TOKEN", "User")
```

Danach PowerShell neu öffnen und starten:

```powershell
.\kampfbuch.exe --upload https://deine-domain/api/upload
```

Die Desktop-App versteht dieselbe Option:
`Kampfbuch-App.exe --upload https://deine-domain/api/upload`.
Für den Alltag kannst du `Kampfbuch starten.cmd` kopieren und die Option dort anhängen.

Das Programm lädt höchstens alle 15 Sekunden hoch und nur, wenn sich etwas geändert hat.
Fehler wie ein falscher Token erscheinen im Konsolenfenster. Der Token steht nicht in der Befehlszeile,
sondern wird über die Umgebungsvariable gelesen. `--upload-token <token>` geht auch, ist aber schlechter.
Hochgeladen wird per `curl.exe`, das in Windows 10 und 11 schon enthalten ist.

## Pflege

- Update: Schritt 3 wiederholen, dann `docker compose up -d --build` im Ordner `deploy`.
- Token wechseln: neuen Wert in `.env` eintragen, `docker compose up -d`, am PC die Variable neu setzen.
- Daten löschen: `docker compose down -v`. Das entfernt auch die gespeicherte Auswertung.
- Ohne Docker: `deploy/kampfbuch.service` ist eine systemd-Vorlage. Dafür `cargo build --release --bin kampfbuch-server`
  auf dem Server bauen und Caddy davor setzen.

## Server-Schnittstelle

| Weg | Zweck |
|---|---|
| `GET /` | Webfenster (gleiche Seite wie lokal) |
| `GET /api/data` | letzte hochgeladene Auswertung |
| `POST /api/upload` | `Authorization: Bearer <Token>`, Inhalt = `auswertung.json` (max. 32 MB) |
| `GET /gesund` | Lebenszeichen für Monitoring |
