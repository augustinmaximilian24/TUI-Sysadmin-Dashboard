# logsentry

Ressourcenschonendes Sysadmin-Dashboard für Linux: liest den
systemd-Journal-Stream in Echtzeit, normalisiert Log-Zeilen zu Templates
und meldet Auffälligkeiten mit rein statistischen Verfahren (Entropie,
robuster Z-Score, Surprisal) — ohne Cloud-Dienst, ohne LLM-Aufrufe im
Hot Path. Ein Collector-Daemon sammelt und analysiert,
eine GUI unter dem eigenen Benutzerkonto zeigt Live-Daten an und kann
(mit ausdrücklicher Bestätigung) reagieren: Unit neu starten/stoppen,
Prozess beenden, IP befristet sperren, Anomalie stummschalten.

![Dashboard: Entropie-Verlauf, Anomalie-Liste, Netzwerk-Weltkarte, Systemzustand, Units sowie eigene Dienste und Autostart](docs/screenshots/gui-dashboard.png)

## Funktionen

- **Dashboard:** Entropie-Verlauf, filter- und sortierbare Anomalie-Liste
  mit Detail-Panel, Systemzustand (CPU, RAM, Load, Temperaturen, Speicher).
- **Netzwerk-Weltkarte:** 3D-Kugel mit den aktiven ausgehenden
  Verbindungen dieser Maschine, GeoIP-Auflösung und echten
  Traceroute-Routen (rein lokal, ohne Cloud-Abfrage).
- **Units und eigene Dienste:** Status ausgewählter System-Units sowie
  eine Karte „Eigene Dienste & Autostart“ mit User-Services, Timern und
  Autostart-Einträgen. Grün = läuft, rot = fehlgeschlagen, bernstein =
  sollte laufen, tut es aber nicht, grau = einmalig bzw. gerade nicht
  aktiv. Desktop-Infrastruktur ist ausgeblendet (`[services]`).
- **Aktionen:** Unit neu starten/stoppen, Prozess beenden, IP sperren,
  Anomalie stummschalten, immer mit Bestätigung, Allow-List, Dry-Run und
  Audit-Log (siehe unten).
- **Wissensgraph und Home-Übersicht:** zwei Graph-Ansichten im Holo-Stil
  mit Gruppen, die sich per Klick aufklappen. Grüne Kanten sind
  eindeutig extrahiert, amberfarbene abgeleitet. `logsentry-graphsync`
  hält die Verknüpfungen automatisch aktuell (siehe unten).
- **Geräte und Fleet (optional):** Anwesenheit von LAN-Geräten sowie eine
  rein lesende Übersicht mehrerer Hosts über SSH-Tunnel.

| Wissensgraph | Home-Übersicht |
|---|---|
| ![Wissensgraph mit Gruppen-Knoten und farbigen Kanten](docs/screenshots/gui-wissensgraph.png) | ![Home-Übersicht: Ordnerstruktur des Home-Verzeichnisses als Graph](docs/screenshots/gui-home-uebersicht.png) |

## Architektur

```
journalctl -f -o json → Ingestion → Normalizer → Analyse → SharedState
                                                              │
                                          Unix-Socket (JSON-Lines)
                                                              │
                                                        GUI-Client
```

Der Daemon (`logsentry-daemon`) läuft als systemd-Unit unter eigenem Benutzer und
öffnet einen Unix-Socket unter `/run/logsentry/collector.sock`. Die GUI
(`logsentry-gui`) läuft **niemals als root**, verbindet sich als reiner
Client über diesen Socket und liest/schreibt keine privilegierten
Ressourcen selbst. Details zum Protokoll: [`docs/phase6-protokoll.md`](docs/phase6-protokoll.md);
zum Aktions-Subsystem: [`docs/phase8-aktionen.md`](docs/phase8-aktionen.md).

## Installation

Voraussetzungen: Rust (stable, via [rustup](https://rustup.rs)), ein
Linux-System mit systemd und D-Bus. `nft` (nftables) wird nur für die
Aktion „IP sperren“ gebraucht.

```sh
git clone <repo-url> logsentry
cd logsentry
cargo build --release
sudo ./packaging/install.sh
```

Das Skript legt die Systemgruppe `logsentry` an, kopiert die Binaries
nach `/usr/local/bin`, installiert eine Beispiel-Konfiguration nach
`/etc/logsentry/logsentry.toml` (falls noch keine existiert), die
systemd-Unit (`packaging/systemd/logsentry.service`) und einen
Menüeintrag für die GUI (`packaging/logsentry.desktop`).

Danach, wie am Ende des Skripts ausgegeben:

```sh
sudo usermod -aG logsentry "$USER"   # einmalig, danach ab-/anmelden
sudo systemctl enable --now logsentry.service
logsentry-gui
```

## Rechtevergabe

- **Der Daemon läuft als Systembenutzer `logsentry`**, nicht als root.
  Das Journal liest er über die Gruppe `systemd-journal`. Die Unit hat
  keine Capabilities und ist zusätzlich gehärtet
  (`packaging/systemd/logsentry.service`).
- **Aktionen brauchen Zusatzrechte**, falls sie in `[actions]` erlaubt
  werden (Standard: alle aus). `mute_anomaly` geht ohne.
  - `terminate_process` / `block_ip`: per `sudo systemctl edit logsentry`
    nur das jeweils Nötige vergeben:
    ```ini
    [Service]
    CapabilityBoundingSet=CAP_KILL CAP_NET_ADMIN
    AmbientCapabilities=CAP_KILL CAP_NET_ADMIN
    ```
  - `restart_unit` / `stop_unit`: polkit-Regel, z. B.
    `/etc/polkit-1/rules.d/50-logsentry.rules`, mit denselben Units wie in
    `allowed_units`:
    ```js
    polkit.addRule(function (action, subject) {
        if (action.id == "org.freedesktop.systemd1.manage-units" &&
            subject.user == "logsentry" &&
            ["cron.service"].indexOf(action.lookup("unit")) >= 0 &&
            ["restart", "stop"].indexOf(action.lookup("verb")) >= 0) {
            return polkit.Result.YES;
        }
    });
    ```
- **Die GUI läuft nie als root** (Regel 7 des Projekts) und verbindet
  sich nur über den Socket. Zugriff auf den Socket bekommt, wer
  Mitglied der Gruppe `logsentry` ist (`sudo usermod -aG logsentry
  <Benutzer>`) — der Socket selbst hat Modus `0660`.
- **Ohne Root-Betrieb** (Entwicklung/Test): `[socket].group = ""` in der
  Konfiguration setzt den Socket-Pfad z. B. unter `$XDG_RUNTIME_DIR`
  ohne `chown`-Versuch.
- Für den Ingestion-Zugriff auf das Journal ohne root muss der
  Daemon-Benutzer in der Gruppe `systemd-journal` oder `adm` sein — die
  mitgelieferte Unit setzt das bereits.

## Konfiguration

Alle Einstellungen liegen in `/etc/logsentry/logsentry.toml`
(Referenz mit Kommentaren: `packaging/logsentry.toml.example`, Schema:
`core/src/config.rs`). Jedes Feld hat einen sinnvollen Default; die
Datei muss nur enthalten, was vom Default abweichen soll. Fehlt sie
ganz, startet der Daemon trotzdem — mit sicheren Vorgaben.

Wichtigster Abschnitt vor dem produktiven Einsatz ist `[actions]`
(siehe unten).

## Aktionen

Das Aktions-Subsystem ist standardmäßig **komplett deaktiviert**
(`allowed_kinds = []`) und läuft zusätzlich global im **Dry-Run**
(`dry_run = true`): Jeder Versuch wird geprüft und im Audit-Log
protokolliert, aber nichts wird wirklich ausgeführt, bis beides bewusst
geändert wird.

Verfügbare Aktionen:

| Aktion | Ausführung | Voraussetzung in `[actions]` |
|---|---|---|
| Unit neu starten / stoppen | D-Bus (`org.freedesktop.systemd1`), kein `systemctl`-Subprozess | `allowed_kinds` **und** die Unit in `allowed_units` |
| Prozess beenden | SIGTERM sofort, SIGKILL nach Ablauf einer Gnadenfrist (Default 5 s) | `allowed_kinds` |
| IP befristet sperren | `nft`-Set mit Timeout (Default-Grenzen 60 s – 7 Tage) | `allowed_kinds`, `nft` im Pfad, `CAP_NET_ADMIN` |
| Anomalie stummschalten | reiner Zustandseintrag im Daemon (1 h / 1 Tag / dauerhaft) | `allowed_kinds` |

Jede Aktion durchläuft zusätzlich ein Rate-Limit (Default: 3 Versuche je
Aktionsart und Ziel pro 10 Minuten) und wird als JSON-Zeile ins
Audit-Log geschrieben (`[actions].audit_log_path`, Default
`/var/lib/logsentry/audit.jsonl`). In der GUI löst ein Button nie
direkt eine Aktion aus — erst ein Bestätigungsdialog mit Vorschau; die
Ergebnisse dieser Sitzung erscheinen im Systemzustands-Panel unter
„Aktionen dieser Sitzung“.

Nach einer ausgeführten `RestartUnit`/`StopUnit`/`TerminateProcess`-
Aktion filtert der Daemon deren eigene Folgezeilen für ein kurzes
Zeitfenster (Default 30 s) aus der Anomalie-Erkennung heraus, damit die
Aktion nicht ihre eigene nächste Anomalie auslöst.

## Automatische Verknüpfungen (graphsync, optional)

`logsentry-graphsync` hält die Verknüpfungen der beiden Graph-Ansichten
(Wissensgraph, Home-Übersicht) selbstständig aktuell. Es läuft als
**systemd-User-Unit unter dem eigenen Konto** (nicht im Daemon, nicht als
root), weil die Notizen im Home-Verzeichnis liegen.

Ablauf alle `scan_interval_secs` (Default 30 s):

1. **Delta:** Quellordner durchsuchen; nur Dateien mit geänderter
   Größe/mtime werden gelesen und gehasht, nur bei geändertem Inhalt neu
   ausgewertet. Ein Lauf ohne Änderung kostet bei 5000 Dateien ≈ 0,1 s.
2. **Explizite Links** (`[[Wikilink]]`, `[Text](pfad.md)`) → Kante
   `EXTRACTED` (grün in der GUI).
3. **Gemeinsame seltene Tags/Überschriftenbegriffe** → Kante `INFERRED`
   (amber). Begriffe in mehr als `max_term_docs` Dateien zählen nicht.
4. **KI-Stufe (standardmäßig aus, kein Guthabenverbrauch):** nur nach
   ausdrücklichem `[graph_sync.llm] enabled = true` gehen geänderte Dateien, die seit `min_stable_secs` nicht mehr
   bearbeitet wurden, gebündelt an `claude -p` (ohne Werkzeuge,
   `--tools ""`) → Kante `INFERRED`. Hart begrenzt durch
   `max_runs_per_day`, `max_usd_per_day`, `max_files_per_run` und
   `min_interval_secs`; ohne Netz wird nach `failure_backoff_secs` erneut
   versucht, die Stufen 1–3 laufen davon unberührt weiter.

Ergebnis ist `~/.local/share/logsentry/graphsync/links.json` (gleiches
Format wie `graph.json`); die GUI mischt die Datei automatisch ein und lädt
bei jeder Änderung neu.

Einrichten (nach `sudo ./packaging/install.sh`):

```sh
sudo nano /etc/logsentry/logsentry.toml      # [graph_sync] source_dirs anpassen
logsentry-graphsync --once --no-llm          # Probelauf ohne KI
systemctl --user daemon-reload
systemctl --user enable --now logsentry-graphsync.service
journalctl --user -u logsentry-graphsync -f  # Deltas, KI-Läufe, Kosten
```

Die KI-Stufe nutzt die eigene Claude-Code-Anmeldung (`claude` muss im
`PATH` der User-Unit liegen, siehe `Environment=PATH=` in
`packaging/systemd/logsentry-graphsync.service`). Im Auslieferungszustand
ist sie aus; `--no-llm` erzwingt das zusätzlich pro Aufruf.

## Städte auf der Netzwerkkarte (optional)

Ohne weitere Datei zeigt die Karte das Land der Gegenstelle. Mit einer
Stadt-Datenbank erscheint zusätzlich die Stadt, auch bei Privatanschlüssen
(z. B. dem Heimserver eines Bekannten):

```sh
mkdir -p ~/.local/share/logsentry && cd ~/.local/share/logsentry
curl -O https://download.db-ip.com/free/dbip-city-lite-JJJJ-MM.mmdb.gz   # aktuellen Monat einsetzen
gunzip dbip-city-lite-JJJJ-MM.mmdb.gz
mv dbip-city-lite-JJJJ-MM.mmdb dbip-city-lite.mmdb
```

Der Pfad steht in `[network_map] city_database_path` (Default
`~/.local/share/logsentry/dbip-city-lite.mmdb`, leer = aus). Fehlt die Datei,
bleibt alles beim Alten. Die Datei wird komplett in den Speicher gelesen
(rund 127 MB bei DB-IP City Lite, Stand Oktober 2026) und beim Start einmal geladen.
Sie wird monatlich neu veröffentlicht; neu laden heißt GUI neu starten.

Die Reihenfolge für den Ort einer Gegenstelle: Hinweis im Reverse-DNS-Namen
(z. B. Flughafencode bei Rechenzentren), dann Stadt-Datenbank, dann die Stadt
des letzten Routers mit Ortshinweis auf dem gemessenen Weg (Anzeige "ca. …
(via Router)"), zuletzt der Länder-Mittelpunkt. Orte aus der Datenbank
erscheinen als "ca.": bei Privatanschlüssen ist es oft nur die Stadt des
Einwahlknotens, im ungünstigen Fall liegt sie dutzende Kilometer daneben.
Hinter VPN, Tunnel oder Carrier-Grade-NAT zeigt die Karte den Tunnel-Endpunkt.
In der Verbindungsliste unter der Karte stehen zusätzlich Region (Bundesland) und
Koordinaten; ohne Stadt sind die Koordinaten der Länder-Mittelpunkt und so benannt.

IP-Geolocation-Daten von [DB-IP.com](https://db-ip.com) (Lizenz
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), Namensnennung
erforderlich). Alternativ funktioniert jede Datei im MaxMind-DB-Format, z. B.
GeoLite2-City (Account und Lizenzbedingungen von MaxMind).

## Entwicklung

```sh
just check-all      # cargo check + clippy -D warnings + test
just run-daemon      # Daemon mit cargo run starten
just run-gui         # GUI mit cargo run starten
```

Replay-Modus zum Testen ohne auf Echtzeit-Logs zu warten:

```sh
cargo run -p logsentry-daemon -- --since "2026-01-01 00:00:00"
```

Referenz-Client für den Socket (z. B. um im Replay-Modus zu beobachten,
was tatsächlich gesendet wird):

```sh
cargo run -p logsentry-proto --features client --example tail -- /run/logsentry/collector.sock
```

## Zielsysteme

Linux Mint Desktop (primär, grafische Oberfläche) und ein kleiner
Heimserver (Haswell-Klasse, headless). Auf dem Desktop gemessene
Leerlauf-Last (`--release`, siehe `docs/phase6-protokoll.md` Abschnitt 9
und den Phase-7-Commit): Daemon ~0 % CPU / 22 MB RSS, GUI ~0 % CPU /
73 MB RSS — die Messung auf dem Heimserver selbst steht noch aus.
