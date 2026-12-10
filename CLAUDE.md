# Projekt: `logsentry` – Lokales Sysadmin-Dashboard mit Log-Anomalie-Erkennung

## 1. Ziel

Ein ressourcenschonendes Dashboard in Rust, das den systemd-Journal-Stream in Echtzeit
liest, Log-Zeilen zu Templates normalisiert und mit rein statistischen Verfahren
(Entropie, robuster Z-Score, Surprisal) Auffälligkeiten meldet – **und aus dem dem
sich direkt auf Probleme reagieren lässt**.

Kein Cloud-Dienst, keine LLM-Calls im Hot Path, keine Datenbank-Server.

Zielsysteme: Linux Mint Desktop (primär, grafische Oberfläche) und ein kleiner
Heimserver (Haswell-Klasse, headless, später per TUI oder SSH).

## 2. Scope

**In Scope (v1.0)**
- Ingestion von `journalctl -f -o json` (asynchron, non-blocking)
- Template-Extraktion (Regex-Masking + einfaches Drain-artiges Clustering)
- Anomalie-Scoring: Shannon-Entropie im Gleitfenster, robuster Z-Score (Median/MAD), Surprisal für neue Templates
- Systemzustand: CPU, RAM, Load, Disk, Temperaturen, Status ausgewählter systemd-Units
- Grafische Oberfläche (egui/eframe): Metriken, Live-Graph, Anomalie-Liste, Detail-Panel
- **Interaktives Aktions-Subsystem**: Unit neu starten, Prozess beenden, IP sperren, Anomalie stummschalten – jeweils mit Bestätigung
- Daemon-/Client-Trennung: Collector als systemd-Unit, GUI verbindet sich per Unix-Socket
- Replay-Modus für historische Logs (`--since`) zum Testen ohne Warten
- Persistenz der Baselines über Neustarts hinweg

**Out of Scope (v1.0)**
- Automatische Reaktion ohne Bestätigung (Auto-Remediation) – erst v2, mit Rate-Limit und Circuit-Breaker
- TUI-Client – das Protokoll wird dafür vorbereitet, gebaut wird er später
- Web-UI, Multi-Host-Aggregation, Alerting per Mail/Matrix (eine rein
  lesende Multi-Host-Übersicht wurde später optional als Phase 13 ergänzt,
  siehe dort; entfernte Aktionsausführung bleibt out of scope)
- ML-Modelle (Isolation Forest, TF-IDF)
- Windows-/macOS-Support
- LLM-Integration außer als explizit ausgelöste „Erkläre diese Anomalie"-Funktion
  (Ausnahme: die optionale, hart budgetierte KI-Stufe von
  `logsentry-graphsync` in Phase 14 -- standardmäßig AUS, kein
  Guthabenverbrauch ohne ausdrückliches Einschalten; außerhalb des
  Analyse-Hot-Paths, eigener Benutzerprozess)

## 3. Tech-Stack

| Bereich | Crate / Technologie |
|---|---|
| Async-Runtime | `tokio` (process, sync::mpsc, net::UnixListener) |
| GUI | `eframe` / `egui`, Graphen mit `egui_plot` |
| Journal | `journalctl` als Subprozess, NDJSON via `tokio::io::BufReader` |
| Systemmetriken | `sysinfo` |
| systemd-Status & -Aktionen | `zbus` (org.freedesktop.systemd1), Autorisierung über polkit |
| Serialisierung | `serde`, `serde_json` |
| Persistenz | `redb` (Entscheidung in Phase 4 begründet, siehe `docs/phase4-baselines.md` Abschnitt 6.1 -- reines Rust ohne C-Toolchain, kein `rusqlite`) |
| Logging (eigenes) | `tracing` + `tracing-subscriber` |
| Fehler | `anyhow` (Binary), `thiserror` (Bibliotheksteile) |

Keine Abhängigkeit aufnehmen, ohne sie zu begründen. `ndarray` und `dashmap` sind
für diesen Umfang **nicht** nötig.

## 4. Architektur

```
journalctl -f -o json
        │  (NDJSON, eine Zeile = ein Event)
        ▼
[ Ingestion Task ]  tokio, eigener Task, mpsc::channel(1024), bounded
        ▼
[ Normalizer ]      Regex-Masking → Template-ID (Hash)
        ▼
[ Analysis Core ]   Ringpuffer 60 s · Entropie · Median/MAD-Z-Score · Surprisal
        ▼
[ State Store ]     aktueller Snapshot + Baselines (persistiert)
        │
        ├── Unix-Socket (JSON-Lines, bidirektional) ──► GUI-Client (egui)
        │        ▲  Snapshots raus                          │
        │        └─ Aktions-Requests rein ───────────────────┘
        │
[ Action Executor ] Allow-List aus Config · Audit-Log · Rate-Limit
        │
        ├── systemd D-Bus (RestartUnit, StopUnit …) über polkit
        ├── Signale an Prozesse (SIGTERM → SIGKILL)
        └── nftables-Set mit Ablaufzeit (IP-Sperre)
```

Der Collector läuft als Daemon unter dem Systembenutzer `logsentry` (nicht root), die GUI ist ein reiner Client unter
dem Benutzerkonto. Diese Trennung ist verpflichtend.

## 5. Regeln für Claude

**Arbeitsweise**
1. Vor jeder Code-Änderung kurz den Plan nennen (max. 5 Zeilen), dann umsetzen.
2. Keine Phase überspringen. Erst wenn eine Phase kompiliert, getestet und committed ist, die nächste beginnen.
3. Nach jeder Änderung: `cargo check`, dann `cargo clippy -- -D warnings`, dann `cargo test`.
4. Keine erfundenen Crate-APIs. Bei Unsicherheit über eine Signatur: `cargo doc`/`cargo add` prüfen oder in der Doku nachsehen, nicht raten.
5. Compiler-Fehler nicht durch Deaktivieren von Lints, `unwrap()`-Ketten oder `#[allow(...)]` umgehen. Ursache beheben.
6. Änderungen klein halten: ein Commit = ein abgeschlossener Gedanke, Commit-Message auf Deutsch, Imperativ.

**Sicherheit und Rechte (nicht verhandelbar)**
7. Die GUI läuft **niemals** als Root. Kein `pkexec` auf das eigene Binary, kein Passwort durch die Anwendung reichen.
8. Der Client sendet ausschließlich **Aktions-IDs mit typisierten Parametern**, niemals Kommandostrings. Es gibt keine Codepfad, in dem Client-Eingaben in eine Shell gelangen.
9. Ausführbare Aktionen stehen als Allow-List in der Konfiguration. Was nicht in der Liste steht, wird abgelehnt und protokolliert.
10. systemd-Aktionen laufen über D-Bus mit polkit-Autorisierung, nicht über `Command::new("systemctl")`.
11. Der Socket liegt unter `/run/logsentry/`, gehört einer eigenen Gruppe und hat Modus 0660.
12. Jede Aktion braucht im UI einen Bestätigungsdialog mit Vorschau dessen, was ausgeführt wird.
13. Jede ausgeführte Aktion wird in ein Audit-Log geschrieben (Zeitpunkt, Benutzer, Aktion, Ergebnis) **und aus der eigenen Anomalie-Erkennung ausgefiltert**. Rückkopplung – Aktion erzeugt Logs, die eine Anomalie auslösen, die zur nächsten Aktion führt – muss durch einen expliziten Selbstfilter ausgeschlossen sein.
14. Rate-Limit pro Aktionstyp (z. B. max. 3 Neustarts derselben Unit pro 10 Minuten), danach Sperre mit Hinweis im UI.

**Code-Regeln**
15. Kein `unwrap()`/`expect()` außerhalb von Tests und `main()`-Initialisierung.
16. Kein `panic!` im Analysepfad. Fehlerhafte Log-Zeilen werden gezählt und verworfen, nicht als Absturz behandelt.
17. Alle Kanäle bounded. Bei Überlauf: ältestes Event verwerfen und Drop-Counter erhöhen (sichtbar im UI).
18. Alle Puffer haben eine harte Obergrenze. Keine unbeschränkt wachsende `VecDeque`/`Vec`.
19. Kein `MESSAGE`-Kurzschluss: das Journal liefert `MESSAGE` bei nicht-UTF-8-Inhalt als Byte-Array, nicht als String. Beide Fälle behandeln.
20. `eframe` im **reaktiven** Modus betreiben (Repaint nur bei Events bzw. `request_repaint_after`), nicht im Continuous-Modus. Zielrate 4–10 Aktualisierungen pro Sekunde.
21. Die GUI blockiert nie auf I/O. Socket-Kommunikation läuft in einem eigenen Task, die UI liest nur einen geteilten Snapshot.
22. Analyseparameter (Fenstergröße, Schwellwerte, Regex-Masken, Aktions-Allow-List) gehören in eine TOML-Konfigurationsdatei, nicht als Magic Numbers in den Code.
23. Öffentliche Funktionen mit Doc-Kommentar auf Deutsch. Inline-Kommentare nur, wo das „Warum" nicht offensichtlich ist.

**Qualität**
24. Jede Analysefunktion (Entropie, Z-Score, Masking, Template-Matching) bekommt Unit-Tests mit festen Fixtures.
25. Testdaten als Dateien unter `tests/fixtures/`, keine Live-Journal-Abhängigkeit in Tests.
26. Das Aktions-Subsystem bekommt einen Dry-Run-Modus, der ausschließlich protokolliert. Tests laufen nur im Dry-Run.
27. Idle-Last messen und dokumentieren. Zielwert: < 1 % CPU für den Daemon, < 2 % für die GUI im Leerlauf.
28. Kein Feature gilt als fertig, ohne dass es im Replay-Modus gegen echte historische Logs gelaufen ist.

**Kosten und Modellwahl**

29. Modellzuordnung nach Aufgabentyp:

| Modell | Zuständig für |
|---|---|
| **Sonnet 5** (Standard) | Boilerplate, Widgets, Regex-Masken, Unit-Tests, Doku, README, Commit-Messages, Formatierung, einfache Compilerfehler, Refactoring ohne Designänderung |
| **Opus 5** | Mehrdateiige Änderungen, Debugging über Modulgrenzen, Nebenläufigkeitsprobleme, Review von Analyse-Mathematik, API-Design innerhalb eines Crates |
| **Fable 5.1** | Nur: Protokoll-Design (Phase 6), Rechte- und Aktionsmodell (Phase 8), Baseline-/Persistenzschema (Phase 4) sowie Bugs, die nach zwei ernsthaften Versuchen mit Opus offen sind |

30. Phasen-Voreinstellung: Phasen 0, 1, 2, 5, 7 und 9 laufen mit Sonnet 5. Phasen 3 und 10 mit Opus 5. Phasen 4, 6 und 8 beginnen mit Fable 5.1 für den Entwurf und wechseln für die Umsetzung zurück auf Sonnet 5.
31. Zu Beginn jeder Phase und bei jeder Eskalation gibt Claude eine Zeile aus: `Modellempfehlung: <Modell> – Grund: <…>`. Das Umschalten selbst erfolgt manuell, Claude wartet die Bestätigung ab.
32. Eskalationsregel: Erst nach zwei gescheiterten Lösungsversuchen auf derselben Ebene wird ein Modell höher gegangen – und mit einer verdichteten Problembeschreibung, nicht mit dem gesamten Verlauf. Nach dem gelösten Problem wird sofort wieder heruntergestuft.
33. Fable 5.1 wird nie für Tests, Doku, Formatierung oder Commit-Messages verwendet, auch nicht „weil es gerade eingestellt ist".
34. Keine kompletten Log-Dateien oder `target/`-Ausgaben in den Kontext laden. Immer nur den relevanten Ausschnitt.
35. Bei Kontextwechsel zwischen Phasen den Verlauf leeren und aus dieser Beschreibung neu starten.
36. Budget: rund 100 $ Gesamtguthaben. Nach jeder abgeschlossenen Phase kurz den bisherigen Verbrauch prüfen. Wenn nach Phase 5 mehr als die Hälfte verbraucht ist, werden die Phasen 8 und 10 auf das Nötigste gekürzt, nicht die Sicherheitsregeln.

**Modellempfehlung je Phase**

| Phase | Modell | Begründung |
|---|---|---|
| 0 – Gerüst | Sonnet 5 | Workspace, TOML-Loading, leeres Fenster. Reine Mechanik. |
| 1 – Ingestion | Sonnet 5 | Subprozess, NDJSON, Backoff. Gut dokumentierte Standardaufgaben. |
| 2 – Normalisierung | Sonnet 5 | Regex-Masken und Hashing. Einzige Ausnahme: das Drain-Clustering – wenn es hakt, auf Opus 5 eskalieren. |
| 3 – Analyse | Opus 5 | Entropie, Median/MAD, Surprisal, Score-Kombination mit Hysterese. Hier entscheidet sich die Fehlalarmquote. |
| 4 – Baselines & Persistenz | Fable 5.1 → Sonnet 5 | Schema und Migrationspfad einmal richtig entwerfen, danach Umsetzung mit Sonnet. |
| 5 – Systemzustand | Sonnet 5 | sysinfo und zbus-Abfragen. Ablesen, nicht entscheiden. |
| 6 – Daemon & Protokoll | Fable 5.1 → Sonnet 5 | Das Protokoll trägt später GUI, TUI und Aktionen. Ein Fehlentwurf hier kostet dich alle drei. |
| 7 – GUI | Sonnet 5 | egui-Widgets und Layout. Viel Code, wenig Entscheidung. |
| 8 – Aktions-Subsystem | Fable 5.1 → Sonnet 5 | Rechtemodell, Allow-List, Selbstfilter gegen Rückkopplung. Der sicherheitskritischste Teil. |
| 9 – Auslieferung | Sonnet 5 | systemd-Unit, .desktop, README, Installationsskript. |
| 10 – Optional | Opus 5 | TUI-Client und Exporte. Mehrdateiig, aber auf bestehendem Protokoll. |

## 6. Stand der Phasen

Phasen 0–9 (v1.0) sowie die optionalen Phasen 11–15 (Wissensgraph-Tab, Netzwerkkarte, Fleet-Tab, graphsync, „Eigene Dienste & Autostart") sind umgesetzt; Details stehen in `git log` und `docs/`. Offen:

- [ ] Phase 9: Idle-Last auf dem Heimserver messen und dokumentieren (von der Desktop-Maschine aus nicht möglich)
- [ ] Phase 10: TUI-Client als zweiter Konsument desselben Protokolls (headless/SSH)
- [ ] Phase 10: Prometheus-Textfile-Export
- [ ] Phase 10: Tages-Export als JSON/CSV
- [ ] Phase 10: „Erkläre diese Anomalie" (ausgewählte Zeilen + Kontext per Knopfdruck an ein LLM, Ergebnis im Detail-Panel)
- [ ] Phase 13: Manuell verifizieren: zwei lokale Daemon-Instanzen, Tunnel via `ssh localhost`, Fleet-Tab zeigt beide Hosts; zweite Instanz beendet -> getrennter Zustand statt Absturz

**Phase 16 – Netzwerkkarte: Stadt statt nur Land (optional, außerhalb des
ursprünglichen v1.0-Scopes)**

Auf einen Wunsch hin: bei einem privaten Server (Reverse-DNS ohne
Ortshinweis, z. B. `…dip0.t-ipconnect.de`) sollte die Karte mindestens die
Stadt zeigen, nicht nur das Land. Vorher gab es Städte nur über
Reverse-DNS-Hinweise (Flughafencodes bei Rechenzentren, Telekom-Backbone).

- [x] `maxminddb` (reines Rust, ohne `unsafe`/`mmap`) liest eine
      Stadt-Datenbank im MaxMind-DB-Format
      (`gui/src/network_map/citydb.rs`); `NetworkMapConfig::city_database_path`
      (Default `~/.local/share/logsentry/dbip-city-lite.mmdb`, leer = aus,
      fehlende Datei = still wie bisher). Eine geteilte Instanz für Verbindungs-
      und Routen-Thread (`SharedCityDb`), nie auf dem Render-Thread (Regel 21)
- [x] Orts-Reihenfolge in `combine_location`: Reverse-DNS-Hinweis ->
      Stadt-Datenbank -> Länder-Mittelpunkt; `LocationSource` hält die Quelle
      fest, Datenbank-/Router-Orte erscheinen als "ca." in Karte, Tooltip und
      Verbindungsliste
- [x] Fallback `refine_from_route`: Ohne bessere Quelle nimmt ein Ziel die
      Stadt des **letzten** Routers mit Ortshinweis auf dem gemessenen Weg
      (nur gleiches Land, Anzeige "ca. … (via Router)")
- [x] Tests: Datenbank-Lesen über eine im Test erzeugte Mini-Datenbank
      (`maxminddb-writer`, nur dev-dependency), Orts-Reihenfolge und
      Router-Ableitung als reine Funktionen; Rauchtest gegen die echte Datei
      (`LOGSENTRY_CITYDB=… cargo test -p logsentry-gui echte_datenbank --
      --ignored --nocapture`), gegen DB-IP City Lite 2026-10 gelaufen
- [ ] Live in der GUI gegen eine echte Verbindung zu einem Privatanschluss
      verifiziert (Genauigkeit der angezeigten Stadt, Speicherverbrauch der GUI
      mit geladener Datei)

**Phase 17 – 3D-Werkbank als neue Hauptseite (optional, außerhalb des
ursprünglichen v1.0-Scopes)**

Auf Wunsch: Hauptseite als 3D-Abbild des eigenen Schreibtischs (Monitore,
PC); Klick auf Monitor oder PC zoomt hinein, im PC ist jedes Bauteil
anklickbar und zeigt seine Werte; Hell- und Dunkelmodus (im Dunkeln warmes
Licht der Monitorlampe, Lüfter golden). Graphen bekommen einen eigenen Tab.

- [x] Klickbarer Browser-Prototyp `prototypes/werkbank-3d/` (three.js 0.147
      mitgeliefert, offline, feste Messwerte), Start mit `just werkbank-vorschau`
- [x] Prototyp auf dem Desktop testen (Darstellung, Flüssigkeit, CPU-Last);
      läuft als eigenes Programm (`just werkbank`, GTK + WebKitGTK), Leerlauf
      mit Live-Daten ≈ 2,3 % eines Kerns
- [ ] Protokoll erweitern (optionale Felder, rückwärtskompatibel): GPU über
      `amdgpu`-hwmon (edge/junction/mem, Lüfter, Leistung, VRAM),
      Lüfterdrehzahlen (`fan*_input`), CPU-Takt, Top-N-Prozesse mit fester
      Obergrenze (Regel 18)
- [ ] Entscheidung 3D in egui: eigene Zeichnung mit egui-Bordmitteln vs.
      `egui_wgpu`-Callback mit echtem 3D – Abhängigkeit begründen (Abschnitt 3);
      Neuzeichnen nur bei Interaktion/Änderung (Regel 20, Idle < 2 %)
- [ ] Graphen-Tab mit gemeinsamer Zeitachse
- [x] Inhalte der drei Monitore überarbeiten: 34" Wissensgraph + Home-Übersicht,
      27" Weltkugel (Daten per `logsentry-gui --netzkarte-json`), hochkant
      Entropie + Anzahl je Stufe; Klick öffnet jeweils eine Detailseite statt
      eigener Tabs; Entropie, Anomalien und Systemwerte live vom Daemon

## 6a. Hardware des Desktop-Rechners

Ryzen 5 7600X · Arctic Freezer 34 eSports DUO · MSI B650 GAMING PLUS WIFI ·
32 GB DDR5-6000 Kingston FURY Beast · **ASUS Prime Radeon RX 9070 XT OC** (nicht mehr
die RTX 4060 Ti) · Lexar NM790 2 TB (Dual-Boot: Linux 1,5 TB, Windows 11 536 GB) · Gigabyte UD750GM · Gehäuse Systemtreff
Plexus-ST-801 (Zweikammer, Glasfront, 3 Lüfter Boden + 3 Deckel, golden).
Monitore: 34" Curved unten mittig, 27" darüber, 27" hochkant rechts.
Details und Sensorzuordnung: `docs/hardware-desktop.md`.

## 7. Definition of Done (v1.0)

- Daemon läuft 72 h ohne Absturz und ohne Speicherwachstum
- Idle-CPU-Last: Daemon unter 1 %, GUI unter 2 %; RSS des Daemons unter 50 MB
- Ein simulierter SSH-Bruteforce und ein OOM-Kill werden im Replay zuverlässig erkannt
- Weniger als 5 Fehlalarme pro Tag im Normalbetrieb
- Jede Aktion aus dem UI funktioniert, ist im Audit-Log nachvollziehbar und löst keine Folge-Anomalie aus
- Kein Codepfad, in dem Client-Eingaben in eine Shell oder in Root-Rechte gelangen
- `cargo clippy -- -D warnings` und `cargo test` laufen sauber durch
- README erklärt Installation, Konfiguration, Rechtevergabe und Aktionen
