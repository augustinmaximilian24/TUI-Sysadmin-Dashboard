//! Zentrale Konfiguration für Collector und GUI.
//!
//! Die Konfiguration wird aus einer TOML-Datei geladen. Fehlt die Datei
//! oder einzelne Felder, greifen sinnvolle Default-Werte (Regel 22:
//! Analyseparameter gehören in die Konfiguration, nicht als Magic Numbers
//! in den Code).

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Fehler beim Laden oder Parsen der Konfiguration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Die Konfigurationsdatei konnte nicht gelesen werden (z. B. fehlende Datei).
    #[error("Konfigurationsdatei konnte nicht gelesen werden: {0}")]
    Read(#[from] std::io::Error),

    /// Der Inhalt der Datei ist kein gültiges TOML gemäß dem Config-Schema.
    #[error("Konfiguration konnte nicht geparst werden: {0}")]
    Parse(#[from] toml::de::Error),
}

/// Wurzel-Konfiguration von `logsentry`.
///
/// Wird aus `logsentry.toml` geladen. Jedes Feld hat einen Default,
/// sodass eine leere oder teilweise Datei nicht zum Absturz führt.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Einstellungen zur Journal-Ingestion (Phase 1).
    pub ingestion: IngestionConfig,
    /// Einstellungen für die statistische Analyse (Phase 3).
    pub analysis: AnalysisConfig,
    /// Einstellungen für Zeitprofil-Baselines pro Unit (Phase 4).
    pub baseline: BaselineConfig,
    /// Persistenz der Baselines über Neustarts hinweg (Phase 4).
    pub persistence: PersistenceConfig,
    /// Erfassung des Systemzustands (Phase 5).
    pub system: SystemConfig,
    /// Pfad und Rechte des Unix-Sockets (Phase 6).
    pub socket: SocketConfig,
    /// Allow-List, Rate-Limit und Ausführungsparameter des
    /// Aktions-Subsystems (Phase 8).
    pub actions: ActionsConfig,
    /// Prometheus-Textfile-Export (Phase 10, optional).
    pub prometheus: PrometheusConfig,
    /// Anomalie-Masken für wiederkehrende, ungefährliche Wartungsmeldungen
    /// (siehe [`crate::quiet`]).
    pub quiet: QuietConfig,
    /// Darstellung des `graphify`-Wissensgraphen im eigenen GUI-Tab (Phase 11, optional).
    pub knowledge_graph: KnowledgeGraphConfig,
    /// Zweite Graph-Ansicht "Home-Übersicht" (regelbasierter Graph von `~`,
    /// erzeugt von `homegraph.py`), gleiche Darstellung wie der Wissensgraph.
    pub home_overview: HomeOverviewConfig,
    /// Weltkarte mit den aktiven ausgehenden Verbindungen im
    /// Systemzustands-Panel (Phase 12, optional).
    pub network_map: NetworkMapConfig,
    /// Karte "Eigene Dienste & Autostart" unter den Units im
    /// Systemzustands-Panel (User-Services, Timer, Autostart; optional).
    pub services: ServicesConfig,
    /// Read-only Übersicht mehrerer logsentry-Daemon-Instanzen im eigenen
    /// GUI-Tab (Phase 13, optional).
    pub fleet: FleetConfig,
    /// Erkennung anderer Geräte im Heimnetz per ARP (Phase-12-Erweiterung,
    /// optional).
    pub lan_devices: LanDevicesConfig,
    /// Automatische Delta- und Verknüpfungserkennung für Markdown-Dateien
    /// (`logsentry-graphsync`, Phase 14, optional).
    pub graph_sync: GraphSyncConfig,
}

/// Einstellungen für die Journal-Ingestion.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct IngestionConfig {
    /// Größe des bounded mpsc-Kanals zwischen Ingestion-Task und Normalizer (Regel 17/18).
    pub channel_capacity: usize,
    /// Backoff-Basiswert in Millisekunden, wenn `journalctl` unerwartet endet.
    pub restart_backoff_ms: u64,
}

impl Default for IngestionConfig {
    fn default() -> Self {
        Self {
            channel_capacity: 1024,
            restart_backoff_ms: 500,
        }
    }
}

/// Einstellungen für die Anomalie-Analyse (Ringpuffer, Schwellwerte).
///
/// Die Schwellwerte `score_*` beziehen sich auf den **kombinierten** Score,
/// der per Konstruktion in 0..1 liegt (siehe `analysis::engine`). Die
/// `*_reference`-Werte legen fest, ab welchem Rohwert ein Einzelsignal als
/// voll ausgeschlagen (= 1.0) gilt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AnalysisConfig {
    /// Länge des Gleitfensters in Sekunden für Entropie-Berechnung.
    pub window_seconds: u64,
    /// Länge eines Zeit-Buckets in Sekunden für die Raten-Historie.
    pub bucket_seconds: u64,
    /// Anzahl abgeschlossener Buckets, die je Template vorgehalten werden.
    pub rate_history_buckets: usize,
    /// Harte Obergrenze an Ereignissen im Gleitfenster (Regel 18).
    pub max_window_events: usize,
    /// Nach wie vielen inaktiven Buckets ein Template vergessen wird.
    pub idle_eviction_buckets: u64,
    /// Dauer der Lernphase in Minuten, in der nur beobachtet, nicht alarmiert wird.
    pub learning_phase_minutes: u64,
    /// Glättungsparameter α der Surprisal-Berechnung (Lidstone/Jeffreys).
    pub surprisal_smoothing_alpha: f64,
    /// Gewicht des Raten-Signals in der Score-Kombination.
    pub weight_rate: f64,
    /// Gewicht des Surprisal-Signals in der Score-Kombination.
    pub weight_surprisal: f64,
    /// Gewicht des Entropie-Signals in der Score-Kombination.
    pub weight_entropy: f64,
    /// Z-Score, ab dem das Raten-Signal als voll ausgeschlagen gilt.
    pub rate_z_reference: f64,
    /// Surprisal in Bit, ab dem dieses Signal als voll ausgeschlagen gilt.
    pub surprisal_reference_bits: f64,
    /// Entropie-Z-Score, ab dem dieses Signal als voll ausgeschlagen gilt.
    pub entropy_z_reference: f64,
    /// Kombinierter Score, ab dem eine Anomalie als `info` gilt.
    pub score_info_threshold: f64,
    /// Kombinierter Score, ab dem eine Anomalie als `warn` gilt.
    pub score_warn_threshold: f64,
    /// Kombinierter Score, ab dem eine Anomalie als `critical` gilt.
    pub score_critical_threshold: f64,
    /// Faktor für die Hysterese: ein Level wird erst unterhalb von
    /// `schwelle * faktor` wieder verlassen.
    pub hysteresis_exit_factor: f64,
    /// Sperrzeit in Sekunden, bevor dasselbe Template erneut meldet.
    pub cooldown_seconds: u64,
    /// Ähnlichkeitsschwelle (0.0–1.0) für das Drain-artige Template-Clustering:
    /// Anteil übereinstimmender Tokens, ab dem eine Zeile einem bestehenden
    /// Cluster statt einem neuen zugeordnet wird.
    pub template_similarity_threshold: f64,
    /// Harte Obergrenze der Anzahl gleichzeitig verwalteter Templates
    /// (Regel 18: kein unbeschränktes Wachstum der Template-Registry).
    pub max_templates: usize,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            window_seconds: 60,
            bucket_seconds: 5,
            rate_history_buckets: 60,
            max_window_events: 50_000,
            idle_eviction_buckets: 720,
            learning_phase_minutes: 10,
            surprisal_smoothing_alpha: 0.5,
            weight_rate: 1.0,
            weight_surprisal: 0.8,
            weight_entropy: 0.4,
            rate_z_reference: 8.0,
            surprisal_reference_bits: 12.0,
            entropy_z_reference: 6.0,
            // Empirisch am Replay-Korpus bestimmt: gewöhnliches Poisson-
            // Rauschen des Normalbetriebs erreicht dort höchstens 0.48,
            // echte Ereignisse (OOM-Kill, Bruteforce) beginnen bei 0.53.
            score_info_threshold: 0.5,
            score_warn_threshold: 0.6,
            score_critical_threshold: 0.8,
            hysteresis_exit_factor: 0.8,
            cooldown_seconds: 300,
            template_similarity_threshold: 0.7,
            max_templates: 5000,
        }
    }
}

/// Einstellungen für die Erfassung des Systemzustands (Phase 5).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SystemConfig {
    /// Abstand zwischen zwei Messungen in Sekunden.
    pub poll_interval_seconds: u64,
    /// Namen der systemd-Units, deren Status verfolgt wird (Allow-Liste
    /// statt aller Units: Regel 22, keine Magic-Werte im Code, und ein
    /// Heimserver hat typischerweise nur eine Handvoll Units, die den
    /// Blick in der GUI wert sind).
    pub watched_units: Vec<String>,
    /// Einhängepunkte, deren Belegung gemessen wird. Leer bedeutet: alle
    /// von `sysinfo` gefundenen Dateisysteme.
    pub watched_mount_points: Vec<String>,
}

impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            poll_interval_seconds: 5,
            watched_units: vec![
                "sshd.service".to_string(),
                "cron.service".to_string(),
                "docker.service".to_string(),
                "systemd-journald.service".to_string(),
                "logsentry-daemon.service".to_string(),
            ],
            watched_mount_points: Vec::new(),
        }
    }
}

/// Einstellungen für Zeitprofil-Baselines pro Unit (Phase 4).
/// Siehe `docs/phase4-baselines.md` Abschnitt 8 für die Bedeutung jedes
/// Feldes im Gesamtentwurf.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BaselineConfig {
    /// Halbwertszeit des exponentiellen Zerfalls in Stunden.
    pub half_life_hours: f64,
    /// Vertrauensschwelle (Beobachtungsgewicht) je Slot-Baseline.
    ///
    /// Abweichung vom Entwurfsdokument (dort: 24.0, "~2 Minuten an
    /// Buckets"): Der Replay-Test in Phase 4 Schritt 7 deckte auf, dass 24
    /// zu niedrig ist -- eine einzelne durchgängige Sitzung erreicht diesen
    /// Wert, bevor überhaupt Tag-zu-Tag-Streuung beobachtet werden konnte,
    /// wodurch die Baseline sich selbst auf Basis einer untypisch glatten
    /// Kurzzeit-Stichprobe für vertrauenswürdig erklärt (ein Median/MAD aus
    /// z. B. 30 Buckets *derselben* Sitzung ist keine verlässliche
    /// Schätzung der echten Streuung). 720.0 entspricht bei 5-Sekunden-
    /// Buckets höchstens einer Stunde durchgängiger Aktivität im selben
    /// Slot -- immer noch nur ein grober Näherungswert für "über mehrere
    /// Tage beobachtet", da das Gewicht nicht zwischen einer einzelnen
    /// langen Sitzung und mehreren kurzen Besuchen an verschiedenen Tagen
    /// unterscheidet. Eine genauere Lösung (Verfolgung unterschiedlicher
    /// Kalendertage je Slot) ist als Weiterentwicklung offen.
    pub min_weight: f64,
    /// Vertrauensschwelle (Beobachtungsgewicht) je Unit-Profil.
    pub profile_min_weight: f64,
    /// Harte Obergrenze unterschiedlicher Templates je Unit-Profil.
    pub profile_max_templates: usize,
    /// Harte Obergrenze unterschiedlicher Zählwerte je Histogramm.
    pub max_bins: usize,
    /// Harte Obergrenze der Anzahl gleichzeitig gehaltener Baselines
    /// (Regel 18).
    pub max_baselines: usize,
}

impl Default for BaselineConfig {
    fn default() -> Self {
        Self {
            half_life_hours: 168.0,
            min_weight: 720.0,
            profile_min_weight: 200.0,
            profile_max_templates: 512,
            max_bins: 32,
            max_baselines: 20_000,
        }
    }
}

/// Einstellungen für die Persistenz der Baselines (Phase 4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PersistenceConfig {
    /// Pfad der redb-Datei. Der Daemon ist einziger Schreiber; Modus 0600.
    pub path: String,
    /// Abstand zwischen zwei Snapshots in Minuten. Zusätzlich wird bei
    /// sauberem Beenden gesichert.
    pub snapshot_interval_minutes: u64,
}

impl Default for PersistenceConfig {
    fn default() -> Self {
        Self {
            path: "/var/lib/logsentry/baselines.redb".to_string(),
            snapshot_interval_minutes: 5,
        }
    }
}

/// Einstellungen für den Unix-Socket, über den GUI und Daemon kommunizieren.
///
/// Siehe `docs/phase6-protokoll.md` Abschnitt 5. `path` blieb beim
/// bestehenden Default aus Phase 0 (`collector.sock`), um bestehendes
/// Verhalten nicht stillschweigend zu ändern; der Entwurf schlägt
/// `logsentry.sock` vor -- beides ist nur ein Dateiname, funktional
/// gleichwertig, per Konfiguration änderbar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SocketConfig {
    /// Pfad zur Socket-Datei (Regel 11: unter `/run/logsentry/`).
    pub path: String,
    /// Gruppe, der die Socket-Datei gehört (Regel 11). Leer = kein
    /// `chown` (Dev-Betrieb ohne Root, z. B. unter `$XDG_RUNTIME_DIR`).
    pub group: String,
    /// Dateimodus der Socket-Datei, oktal (Regel 11: 0660).
    pub mode: u32,
    /// Maximale Anzahl gleichzeitiger Client-Verbindungen.
    pub max_clients: u32,
    /// Vom Client wünschbares Snapshot-Intervall, oberer Rand der Klemme.
    pub snapshot_interval_ms: u32,
    /// Unterer Rand der Klemme für das clientseitig gewünschte Intervall.
    pub min_snapshot_interval_ms: u32,
    /// Zeit, die ein Client nach dem Verbinden für `Hello` hat, bevor der
    /// Daemon trennt.
    pub hello_timeout_ms: u32,
    /// Größe des Rings für `RecentAnomalies` (an neu verbundene Clients
    /// gesendet).
    pub recent_anomalies: usize,
    /// Größe des Rohzeilen-Rings für `GetContext`.
    pub context_lines: usize,
    /// Obergrenze für `before`/`after` in einer `GetContext`-Anfrage.
    pub context_max_lines: u16,
}

impl Default for SocketConfig {
    fn default() -> Self {
        Self {
            path: "/run/logsentry/collector.sock".to_string(),
            group: "logsentry".to_string(),
            mode: 0o660,
            max_clients: 8,
            snapshot_interval_ms: 1000,
            min_snapshot_interval_ms: 250,
            hello_timeout_ms: 5000,
            recent_anomalies: 200,
            context_lines: 2000,
            context_max_lines: 200,
        }
    }
}

/// Konfiguration des Aktions-Subsystems (Phase 8).
///
/// Siehe `docs/phase8-aktionen.md` Abschnitt 3. `allowed_kinds` ist bewusst
/// `Vec<String>` statt `Vec<ActionKind>`: ein unbekannter Wert in der
/// TOML-Datei soll die Konfiguration nicht scheitern lassen, sondern beim
/// Allow-List-Abgleich einfach nie matchen (Mapping in `daemon::actions`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ActionsConfig {
    /// Globaler Schalter (Regel 26): `true` protokolliert jede Aktion nur,
    /// ohne sie auszuführen. Fail-safe-Default `true` -- ein frisch
    /// installierter Daemon führt nichts aus, bis der Betreiber das
    /// bewusst per Konfiguration ändert.
    pub dry_run: bool,
    /// Erlaubte Aktionsarten (`"restart_unit"`, `"stop_unit"`,
    /// `"terminate_process"`, `"block_ip"`, `"mute_anomaly"`). Was hier
    /// fehlt, wird abgelehnt, unabhängig von allen anderen Feldern
    /// (Regel 9).
    pub allowed_kinds: Vec<String>,
    /// Units, die per `RestartUnit`/`StopUnit` angefasst werden dürfen.
    /// Exakter Namensvergleich, keine Muster.
    pub allowed_units: Vec<String>,
    /// Maximale Anzahl Versuche je Aktionsart und Ziel innerhalb von
    /// `rate_limit_window_minutes` (Regel 14).
    pub rate_limit_max_actions: u32,
    pub rate_limit_window_minutes: u64,
    /// Wie lange nach einer `RestartUnit`/`StopUnit`/`TerminateProcess`-
    /// Aktion deren eigene Journal-Zeilen von der Anomalie-Erkennung
    /// ausgenommen werden (Regel 13).
    pub self_filter_window_secs: u64,
    pub terminate_default_grace_secs: u16,
    pub terminate_max_grace_secs: u16,
    pub block_ip_min_duration_secs: u32,
    pub block_ip_max_duration_secs: u32,
    pub nftables_family: String,
    pub nftables_table: String,
    pub nftables_set_v4: String,
    pub nftables_set_v6: String,
    /// Pfad der JSON-Lines-Audit-Datei (ein Eintrag pro Versuch, auch
    /// abgelehnte/fehlgeschlagene).
    pub audit_log_path: String,
}

impl Default for ActionsConfig {
    fn default() -> Self {
        Self {
            dry_run: true,
            allowed_kinds: Vec::new(),
            allowed_units: Vec::new(),
            rate_limit_max_actions: 3,
            rate_limit_window_minutes: 10,
            self_filter_window_secs: 30,
            terminate_default_grace_secs: 5,
            terminate_max_grace_secs: 60,
            block_ip_min_duration_secs: 60,
            block_ip_max_duration_secs: 604_800,
            nftables_family: "inet".to_string(),
            nftables_table: "filter".to_string(),
            nftables_set_v4: "logsentry_blocked_v4".to_string(),
            nftables_set_v6: "logsentry_blocked_v6".to_string(),
            audit_log_path: "/var/lib/logsentry/audit.jsonl".to_string(),
        }
    }
}

/// Prometheus-Textfile-Export (Phase 10, optional): schreibt bei jedem
/// Socket-Snapshot eine `.prom`-Datei im node_exporter-Textfile-Format.
/// Deaktiviert per Default -- reines Opt-in für Installationen, die
/// bereits Prometheus/node_exporter betreiben.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PrometheusConfig {
    pub enabled: bool,
    /// Zielpfad, typischerweise das Textfile-Collector-Verzeichnis von
    /// node_exporter (z. B. `/var/lib/node_exporter/textfile_collector/`).
    /// Wird atomar geschrieben (temporäre Datei + `rename`), damit
    /// node_exporter nie eine unvollständige Datei liest.
    pub textfile_path: String,
}

impl Default for PrometheusConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            textfile_path: "/var/lib/logsentry/logsentry.prom".to_string(),
        }
    }
}

/// Eine Anomalie-Maske: Ereignisse, deren Nachricht auf `pattern` passt
/// (und, sofern gesetzt, deren Unit exakt `unit` entspricht), werden vor
/// der statistischen Analyse ausgefiltert und laufen nie durch
/// [`AnalysisEngine`](crate::AnalysisEngine).
///
/// Anders als das laufzeit-getriggerte `MuteAnomaly` (Phase 8, GUI-Aktion
/// je Template-ID) ist dies eine statische, in der Konfiguration gepflegte
/// Allow-List für bekannte, harmlose Wartungsmeldungen (tägliche/stündliche
/// Cron-Jobs, Backup-Mounts) -- diese Ereignisse erreichen wegen ihrer
/// niedrigen Frequenz nie das Vertrauensgewicht der Zeitprofil-Baseline
/// (Phase 4) und würden sonst bei jedem Auftreten erneut als Surprisal
/// gemeldet.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct QuietTemplateRule {
    /// Exakter `_SYSTEMD_UNIT`-Name, auf den die Regel eingeschränkt wird.
    /// `None` (Default) heißt: unabhängig von der Unit anwenden.
    pub unit: Option<String>,
    /// Regex gegen die rohe Journal-Nachricht (`MESSAGE`-Feld). Ungültige
    /// Muster führen nicht zum Absturz (Regel 16): [`crate::quiet::QuietFilter`]
    /// verwirft sie mit einer Warnung.
    pub pattern: String,
}

/// Konfiguration der Anomalie-Masken für wiederkehrende Wartungsmeldungen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct QuietConfig {
    /// Regeln in Prüfreihenfolge; die erste passende Regel entscheidet.
    pub templates: Vec<QuietTemplateRule>,
}

impl QuietConfig {
    /// Default-Masken für die auf dem Desktop identifizierten Wartungs-
    /// Templates (siehe Anomalie-Review vom 2026-09-21): Timeshift-Backup-
    /// Mounts, dpkg-db-backup, logrotate, man-db, flatpak-system-helper
    /// sowie die cron-internen `CMD`/`LIST`-Protokollzeilen für
    /// `run-parts`. Alle sind tages-/stundenperiodisch, treten dadurch nie
    /// oft genug für eine vertrauenswürdige Zeitprofil-Baseline auf und
    /// lösten deshalb bei jedem Lauf erneut Surprisal-Alarme aus (bis zu
    /// `critical`).
    fn default_maintenance_rules() -> Vec<QuietTemplateRule> {
        let rule = |pattern: &str| QuietTemplateRule {
            unit: None,
            pattern: pattern.to_string(),
        };
        vec![
            rule(r"^run-timeshift-\d+-backup\.mount: Deactivated successfully\.$"),
            rule(r"\bdpkg-db-backup\.service\b"),
            rule(r"\blogrotate\.service\b"),
            rule(r"\bman-db\.service\b"),
            rule(
                r"^flatpak-system-helper\.service: (Deactivated successfully\.|Consumed [0-9.]+s CPU time\.)$",
            ),
            rule(r"^\(root\) CMD \(cd / && run-parts --report /etc/cron\.(hourly|daily|weekly|monthly)\)$"),
            rule(r"^\(root\) LIST \(root\)$"),
        ]
    }
}

impl Default for QuietConfig {
    fn default() -> Self {
        Self {
            templates: Self::default_maintenance_rules(),
        }
    }
}

/// Einstellungen für den Wissensgraph-Tab der GUI (Phase 11, optional):
/// zeigt die von `graphify` erzeugte `graph.json` als langsam rotierende
/// 3D-Darstellung, statt dass dafür `graph.html` im Browser geöffnet werden
/// muss.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KnowledgeGraphConfig {
    /// Schaltet den Tab in der GUI ein/aus. Default `true`, da eine fehlende
    /// `graph.json` (siehe `graph_json_path`) im Tab selbst nur einen
    /// Hinweis statt eines Fehlers erzeugt (Regel 16: kein Absturz bei
    /// fehlender optionaler Datenquelle).
    pub enabled: bool,
    /// Pfad zur von `graphify` erzeugten `graph.json`. `~` am Anfang wird
    /// beim Laden durch `$HOME` ersetzt (wie bei `export_anomalies` in
    /// `gui/src/app.rs`), da dies -- anders als `socket.path` -- ein
    /// Pfad im Home-Verzeichnis des jeweiligen Benutzers ist.
    pub graph_json_path: String,
    /// Abstand zwischen zwei Prüfungen der `mtime` von `graph_json_path` in
    /// Sekunden, um ein `graphify --update` im Hintergrund zu erkennen und
    /// den Graphen neu zu laden.
    pub poll_interval_secs: u64,
    /// Geschwindigkeit der automatischen horizontalen Rotation in Grad pro
    /// Sekunde, solange nicht per Maus gedreht wird ("langsam" laut
    /// Auftrag -- Default entspricht einer vollen Umdrehung in 90 s).
    pub rotation_degrees_per_sec: f32,
    /// Wie viele Sekunden nach der letzten Drag-Interaktion vergehen,
    /// bevor die automatische Rotation wieder einsetzt.
    pub idle_resume_secs: f32,
    /// Umrechnung von Maus-Drag-Pixeln in Grad Rotation.
    pub drag_sensitivity_deg_per_px: f32,
    /// Anzahl Iterationen des 3D-Force-Layouts beim (Neu-)Laden eines
    /// Graphen. `graph.json` selbst enthält keine Positionen (siehe
    /// `layout`-Modul) -- mehr Iterationen ergeben ein stabileres Layout,
    /// kosten aber Zeit beim Laden.
    pub layout_iterations: usize,
    /// Zusätzliche, von `logsentry-graphsync` erzeugte Verknüpfungen
    /// (gleiches Format wie `graph.json`), die beim Laden in den Graphen
    /// eingemischt werden. Leer = keine. Eine fehlende Datei ist kein
    /// Fehler (Regel 16).
    pub links_overlay_path: String,
    /// Ob Dateien aus dem Overlay, die im Basisgraphen keinen Knoten haben,
    /// als neue Knoten hinzugefügt werden (`false` = nur bestehende Knoten
    /// verbinden).
    pub overlay_adds_nodes: bool,
    /// Obergrenze für neu hinzugefügte Overlay-Knoten (Regel 18): das
    /// 3D-Layout wächst quadratisch mit der Knotenzahl (2000 Knoten ≈
    /// 2,5 s im Release-Build). Vernetzte Dateien haben Vorrang.
    pub overlay_max_added_nodes: usize,
}

impl Default for KnowledgeGraphConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            graph_json_path: "~/.claude/activity-log/graphify-out/graph.json".to_string(),
            poll_interval_secs: 2,
            rotation_degrees_per_sec: 4.0,
            idle_resume_secs: 2.5,
            drag_sensitivity_deg_per_px: 0.3,
            layout_iterations: 300,
            links_overlay_path: DEFAULT_GRAPH_SYNC_OUTPUT.to_string(),
            overlay_adds_nodes: true,
            overlay_max_added_nodes: 1_500,
        }
    }
}

/// Quelle der zweiten Graph-Ansicht "Home-Übersicht". Darstellungs-
/// parameter (Rotation, Layout) werden vom [`KnowledgeGraphConfig`]
/// übernommen, damit beide Ansichten sich gleich anfühlen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HomeOverviewConfig {
    /// Schaltet die Ansicht ein/aus.
    pub enabled: bool,
    /// Pfad zur `graph.json` (`~` wird durch `$HOME` ersetzt).
    pub graph_json_path: String,
    /// Siehe [`KnowledgeGraphConfig::links_overlay_path`].
    pub links_overlay_path: String,
    /// Siehe [`KnowledgeGraphConfig::overlay_adds_nodes`]. Default `false`:
    /// die Home-Übersicht zeigt Ordner, einzelne Notizen sollen sie nicht
    /// überfluten -- es werden nur vorhandene Knoten verbunden.
    pub overlay_adds_nodes: bool,
}

impl Default for HomeOverviewConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            graph_json_path: "~/.local/share/homegraph/graph.json".to_string(),
            links_overlay_path: DEFAULT_GRAPH_SYNC_OUTPUT.to_string(),
            overlay_adds_nodes: false,
        }
    }
}

/// Karte "Eigene Dienste & Autostart": zeigt die User-Services und -Timer
/// (`systemctl --user`) sowie die Autostart-Einträge des Benutzers mit
/// Laufstatus. Die GUI liest das selbst unter dem Benutzerkonto (Regel 7),
/// der Daemon ist nicht beteiligt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ServicesConfig {
    /// Schaltet die Karte ein/aus.
    pub enabled: bool,
    /// Abstand zwischen zwei Abfragen in Sekunden.
    pub poll_interval_seconds: u64,
    /// Namenspräfixe von Desktop-Infrastruktur, die standardmäßig
    /// ausgeblendet wird (in der GUI per Schalter einblendbar).
    pub hide_prefixes: Vec<String>,
}

impl Default for ServicesConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval_seconds: 5,
            hide_prefixes: [
                "gvfs-",
                "xdg-",
                "evolution-",
                "dbus",
                "dconf",
                "gnome-",
                "gcr-",
                "gpg-agent",
                "dirmngr",
                "keyboxd",
                "flatpak-",
                "pk-",
                "speech-dispatcher",
                "obex",
            ]
            .iter()
            .map(ToString::to_string)
            .collect(),
        }
    }
}

/// Default-Ausgabepfad von `logsentry-graphsync`, zugleich Default-Overlay
/// beider Graph-Ansichten.
pub const DEFAULT_GRAPH_SYNC_OUTPUT: &str = "~/.local/share/logsentry/graphsync/links.json";

/// Einstellungen für `logsentry-graphsync` (Phase 14, optional): erkennt
/// geänderte Markdown-Dateien per Hash (Delta), extrahiert Verknüpfungen
/// und schreibt sie als Overlay für die Graph-Ansichten.
///
/// Läuft als eigener Benutzerprozess, nicht im Daemon: die Dateien liegen
/// im Home-Verzeichnis, der Daemon ist bewusst davon abgeschottet.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GraphSyncConfig {
    /// Schaltet die Synchronisation ein/aus.
    pub enabled: bool,
    /// Wurzelverzeichnisse, die rekursiv nach Dateien durchsucht werden
    /// (`~` wird durch `$HOME` ersetzt).
    pub source_dirs: Vec<String>,
    /// Berücksichtigte Dateiendungen (ohne Punkt, Groß-/Kleinschreibung egal).
    pub extensions: Vec<String>,
    /// Verzeichnisnamen, die beim Durchsuchen übersprungen werden.
    pub exclude_dir_names: Vec<String>,
    /// Versteckte Unterverzeichnisse (`.name`) überspringen, z. B. `.cargo`
    /// oder `.local`, wenn `~` als Quelle eingetragen ist. Die Wurzeln
    /// selbst dürfen versteckt sein (`~/.claude/activity-log`).
    pub skip_hidden_dirs: bool,
    /// Harte Obergrenze für die Anzahl erfasster Dateien (Regel 18).
    pub max_files: usize,
    /// Größere Dateien werden übersprungen (Bytes).
    pub max_file_bytes: u64,
    /// Abstand zwischen zwei Prüfläufen in Sekunden.
    pub scan_interval_secs: u64,
    /// Zustandsdatei (Hashes, extrahierte Links/Begriffe, KI-Ergebnisse).
    pub state_path: String,
    /// Ausgabedatei im `graph.json`-Format (wird von der GUI eingemischt).
    pub output_path: String,
    /// Mindestlänge eines Überschriften-Begriffs.
    pub min_term_len: usize,
    /// Begriffe, die in mehr Dateien vorkommen, gelten als zu allgemein
    /// und erzeugen keine Kanten (begrenzt zugleich die Paaranzahl).
    pub max_term_docs: usize,
    /// Mindestpunktzahl gemeinsamer Begriffe für eine Kante (gemeinsamer
    /// Tag = 2 Punkte, gemeinsames Überschriftenwort = 1 Punkt).
    pub min_shared_score: u32,
    /// Höchstzahl begriffsbasierter Kanten pro Datei.
    pub max_inferred_per_file: usize,
    /// Harte Obergrenze für die Kantenzahl der Ausgabe (Regel 18).
    pub max_edges: usize,
    /// KI-Stufe (semantische Verknüpfungen über `claude -p`).
    pub llm: GraphSyncLlmConfig,
}

impl Default for GraphSyncConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            source_dirs: vec!["~/.claude/activity-log".to_string()],
            extensions: vec!["md".to_string(), "markdown".to_string()],
            exclude_dir_names: [
                ".git",
                "node_modules",
                "target",
                ".cache",
                ".trash",
                ".obsidian",
                "graphify-out",
            ]
            .iter()
            .map(ToString::to_string)
            .collect(),
            skip_hidden_dirs: true,
            max_files: 20_000,
            max_file_bytes: 1_000_000,
            scan_interval_secs: 30,
            state_path: "~/.local/share/logsentry/graphsync/state.json".to_string(),
            output_path: DEFAULT_GRAPH_SYNC_OUTPUT.to_string(),
            min_term_len: 4,
            max_term_docs: 20,
            min_shared_score: 2,
            max_inferred_per_file: 5,
            max_edges: 50_000,
            llm: GraphSyncLlmConfig::default(),
        }
    }
}

/// KI-Stufe von `logsentry-graphsync`. **Standardmäßig aus**: ohne
/// ausdrückliches `enabled = true` wird nie ein KI-Aufruf gestartet und
/// kein Guthaben verbraucht. Eingeschaltet läuft sie automatisch, aber hart
/// begrenzt (Läufe und Kosten pro Tag, Dateien pro Lauf, Mindestabstand).
/// Ohne Netz scheitert der Aufruf nur und wird nach `failure_backoff_secs`
/// erneut versucht -- die Offline-Stufen laufen davon unberührt weiter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GraphSyncLlmConfig {
    /// Schaltet die KI-Stufe ein/aus (Default `false`: kein Guthabenverbrauch).
    pub enabled: bool,
    /// Programm, das direkt (ohne Shell) gestartet wird.
    pub command: String,
    /// Argumente; der Prompt geht über stdin. Default: Claude Code ohne
    /// Werkzeuge (`--tools ""`), damit Notizinhalte nie zu Aktionen führen.
    pub args: Vec<String>,
    /// Höchstzahl Aufrufe pro Kalendertag (auch fehlgeschlagene zählen).
    pub max_runs_per_day: u32,
    /// Kostenobergrenze pro Kalendertag in USD (laut `total_cost_usd`).
    pub max_usd_per_day: f64,
    /// Höchstzahl Dateien pro Aufruf.
    pub max_files_per_run: usize,
    /// Pro Datei werden höchstens so viele Zeichen gesendet.
    pub max_chars_per_file: usize,
    /// Höchstzahl bekannter Dateien, die als mögliche Ziele im Prompt stehen.
    pub max_known_files_in_prompt: usize,
    /// Eine Datei wird erst analysiert, wenn sie so lange unverändert ist
    /// (vermeidet Aufrufe während des Schreibens).
    pub min_stable_secs: u64,
    /// Mindestabstand zwischen zwei erfolgreichen Aufrufen in Sekunden.
    pub min_interval_secs: u64,
    /// Wartezeit nach einem fehlgeschlagenen Aufruf (z. B. kein Netz).
    pub failure_backoff_secs: u64,
    /// Zeitlimit pro Aufruf in Sekunden.
    pub timeout_secs: u64,
    /// Höchstzahl übernommener Kanten pro Aufruf.
    pub max_edges_per_run: usize,
    /// Höchstzahl gelesener Ausgabe-Bytes (Regel 18).
    pub max_output_bytes: usize,
}

impl Default for GraphSyncLlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            command: "claude".to_string(),
            args: [
                "-p",
                "--tools",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--output-format",
                "json",
                "--model",
                "sonnet",
            ]
            .iter()
            .map(ToString::to_string)
            .collect(),
            max_runs_per_day: 6,
            max_usd_per_day: 0.5,
            max_files_per_run: 10,
            max_chars_per_file: 6_000,
            max_known_files_in_prompt: 500,
            min_stable_secs: 600,
            min_interval_secs: 1_800,
            failure_backoff_secs: 1_800,
            timeout_secs: 300,
            max_edges_per_run: 200,
            max_output_bytes: 1_000_000,
        }
    }
}

/// Einstellungen für die Weltkarte im Systemzustands-Panel (Phase 12,
/// optional): zeigt, in welche Länder gerade aktive ausgehende
/// TCP-Verbindungen bestehen, per Länder-Zuordnung über die lokal
/// installierte `geoip-database` (siehe
/// `gui/src/network_map/geoip.rs`) -- kein Cloud-Dienst, keine externe
/// Anfrage pro Verbindung.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NetworkMapConfig {
    /// Schaltet die Karte ein/aus. Default `true`, da eine fehlende
    /// `GeoIP.dat` (siehe `geoip_database_path`) im Panel selbst nur
    /// einen Hinweis statt eines Fehlers erzeugt (Regel 16).
    pub enabled: bool,
    /// Pfad zur legacy MaxMind "GeoIP Country Edition"-Datenbank, wie sie
    /// das Debian/Ubuntu-Paket `geoip-database` installiert.
    pub geoip_database_path: String,
    /// Pfad zu einer Stadt-Datenbank im MaxMind-DB-Format (`.mmdb`), z. B. der
    /// kostenlosen *DB-IP City Lite* (CC BY 4.0, Namensnennung an DB-IP.com
    /// nötig, Quelle: <https://db-ip.com/db/download/ip-to-city-lite>) oder
    /// *GeoLite2-City*. Damit zeigt die Karte statt nur des Landes die Stadt
    /// der Gegenstelle, auch bei Privatanschlüssen. `~` wird durch `$HOME`
    /// ersetzt.
    ///
    /// Fehlt die Datei, bleibt es beim Verhalten ohne Stadtauflösung -- kein
    /// Fehler. Leer = ausdrücklich aus. Die Datei wird komplett in den
    /// Speicher gelesen; die Werte sind Näherungen (siehe
    /// `gui/src/network_map/citydb.rs`).
    pub city_database_path: String,
    /// Abstand zwischen zwei Scans von `/proc/net/tcp` in Sekunden.
    pub poll_interval_seconds: u64,
    /// ISO-3166-1-Alpha-2-Code für den "Zuhause"-Punkt auf der Karte.
    /// Leer = aus der Locale (`$LC_ALL`/`$LANG`) raten, z. B. `de_DE.UTF-8`
    /// -> `DE`; schlägt das fehl, wird kein Zuhause-Punkt gezeichnet.
    pub home_country_override: String,
    /// Genaue Koordinaten des eigenen Standorts. Sind beide gesetzt, steht
    /// der Zuhause-Punkt exakt dort, statt auf dem Mittelpunkt des Landes
    /// aus [`home_country_override`] zu liegen -- der kann je nach Land
    /// hunderte Kilometer danebenliegen.
    ///
    /// Bewusst eine Angabe des Betreibers und keine automatische
    /// Ermittlung: die eigene Position ließe sich nur über einen externen
    /// Dienst genau bestimmen, und die Karte kommt ohne Cloud-Abfrage aus.
    ///
    /// [`home_country_override`]: NetworkMapConfig::home_country_override
    pub home_latitude: Option<f32>,
    pub home_longitude: Option<f32>,
    /// Wie schnell die Kamera nach einer Leerlaufzeit ([`idle_resume_secs`])
    /// pro Sekunde zur "Zuhause"-Ursprungsansicht zurückdreht (exponentielle
    /// Glättung; höher = spürbar schnelleres Zurückschwenken).
    ///
    /// [`idle_resume_secs`]: NetworkMapConfig::idle_resume_secs
    pub camera_ease_per_second: f32,
    /// Wie viele Sekunden nach der letzten Drag-Interaktion vergehen, bevor
    /// die Kugel wieder zur Ursprungsansicht zurückdreht.
    pub idle_resume_secs: f32,
    /// Umrechnung von Maus-Drag-Pixeln in Grad Rotation (dieselbe Bedeutung
    /// wie bei [`KnowledgeGraphConfig::drag_sensitivity_deg_per_px`]).
    pub drag_sensitivity_deg_per_px: f32,
    /// Umrechnung von Scroll-Delta in Zoomstufen (Faktor auf den
    /// Kugelradius, siehe `network_map::globe::GlobeCamera::apply_zoom`).
    pub zoom_sensitivity: f32,
    /// Ob der tatsächliche Weg zu jeder Gegenstelle gemessen wird (`mtr`
    /// als Subprozess, siehe `gui/src/network_map/traceroute.rs`), um die
    /// Zwischenstationen statt nur einer direkten Linie zu zeichnen.
    ///
    /// Anders als der Rest der Karte ist das **nicht** rein passiv: es
    /// sendet Messpakete an jede neue Gegenstelle. Deshalb ein eigener
    /// Schalter -- wer nur passiv beobachten will, lässt ihn auf `false`.
    pub traceroute_enabled: bool,
    /// Obergrenze der gemessenen Zwischenstationen (`mtr --max-ttl`).
    pub traceroute_max_hops: u8,
    /// Harter Zeitdeckel je Messlauf in Sekunden. Nicht antwortende Hops
    /// kosten sonst je Hop die volle Wartezeit.
    pub traceroute_timeout_seconds: u64,
}

impl Default for NetworkMapConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            geoip_database_path: "/usr/share/GeoIP/GeoIP.dat".to_string(),
            city_database_path: "~/.local/share/logsentry/dbip-city-lite.mmdb".to_string(),
            poll_interval_seconds: 5,
            home_country_override: String::new(),
            home_latitude: None,
            home_longitude: None,
            camera_ease_per_second: 3.0,
            idle_resume_secs: 4.0,
            drag_sensitivity_deg_per_px: 0.3,
            zoom_sensitivity: 0.01,
            traceroute_enabled: true,
            traceroute_max_hops: 20,
            traceroute_timeout_seconds: 20,
        }
    }
}

/// Ein einzelner entfernter Host für den Fleet-Tab (Phase 13, optional).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RemoteHost {
    /// Anzeigename im Tab, z. B. "Heimserver".
    pub name: String,
    /// SSH-Ziel, wie an `ssh` übergeben -- `user@host` oder ein Eintrag aus
    /// `~/.ssh/config`. Kein eigenes Auth-Handling: SSH-Schlüssel/Agent des
    /// aufrufenden Benutzers gelten wie bei jedem anderen `ssh`-Aufruf.
    pub ssh_target: String,
    /// Pfad des Unix-Sockets auf dem entfernten Host.
    pub remote_socket_path: String,
    /// Lokaler TCP-Port für den Tunnel. `None` = deterministisch aus dem
    /// Index in `hosts` abgeleitet (`FLEET_BASE_LOCAL_PORT + index`), da
    /// `ssh -L` einen mit Port 0 gewählten Port nicht zurückmeldet.
    pub local_port: Option<u16>,
}

impl Default for RemoteHost {
    fn default() -> Self {
        Self {
            name: String::new(),
            ssh_target: String::new(),
            remote_socket_path: "/run/logsentry/collector.sock".to_string(),
            local_port: None,
        }
    }
}

/// Basis-Portnummer für die deterministische Portvergabe der SSH-Tunnel
/// (`FLEET_BASE_LOCAL_PORT + Index in hosts`), oberhalb des üblichen
/// dynamischen/privaten Portbereichs vieler Systeme gewählt, um Kollisionen
/// mit kurzlebigen ausgehenden Verbindungen unwahrscheinlich zu machen.
pub const FLEET_BASE_LOCAL_PORT: u16 = 17870;

/// Read-only Übersicht mehrerer logsentry-Daemon-Instanzen im eigenen
/// GUI-Tab (Phase 13, optional, außerhalb des ursprünglichen v1.0-Scopes,
/// siehe CLAUDE.md "Out of Scope"). Jeder entfernte Host wird über einen
/// SSH-Tunnel auf seinen eigenen Unix-Socket erreicht (`ssh -L
/// <lokaler_port>:<remote_socket_path> <ssh_target>`), niemals über rohes
/// TCP zum Daemon-Port -- das Protokoll hat keine eigene
/// Authentisierung/Verschlüsselung (Regel 11 wäre sonst verletzt).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FleetConfig {
    /// Schaltet den Tab ein/aus. Default `false` -- anders als
    /// Wissensgraph/Weltkarte hat eine leere `hosts`-Liste keinen
    /// sinnvollen "leerer Tab mit Hinweis"-Zustand, der ohne explizite
    /// Konfiguration Sinn ergibt.
    pub enabled: bool,
    pub hosts: Vec<RemoteHost>,
}

/// Erkennung anderer Geräte im Heimnetz per ARP-Tabelle (`ip neigh`),
/// optional per Ping-Sweep aufgefrischt, plus best-effort mDNS-Namensauf-
/// lösung -- reine Anwesenheitserkennung. Ein Fritz!Box-Paketmitschnitt
/// zur Traffic-Zuordnung wurde ausprobiert und wieder verworfen: die
/// dauerhafte Vollspiegelung des LAN-Verkehrs drückte auf einer echten
/// Box den Durchsatz von ~100 auf ~22 Mbit/s (2026-09-29/30, siehe
/// Commit-Historie) -- zu teuer für Consumer-Router-Hardware.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LanDevicesConfig {
    pub enabled: bool,
    /// Abstand zwischen zwei ARP-Tabellen-Scans in Sekunden.
    pub scan_interval_secs: u64,
    /// Vor jedem Scan einen `nmap -sn <subnet>`-Sweep ausführen, damit auch
    /// schlafende Geräte (die sonst nicht in der ARP-Tabelle auftauchen)
    /// erfasst werden. Erfordert `nmap`, ist deshalb eigens abschaltbar.
    pub ping_sweep_enabled: bool,
    /// Subnetz für den Ping-Sweep in CIDR-Notation (z. B.
    /// `192.168.178.0/24`), nur relevant wenn `ping_sweep_enabled = true`.
    /// Leer = kein automatisches Erraten -- lieber ein klar sichtbar
    /// wirkungsloser Sweep als ein Sweep im falschen Netz.
    pub ping_sweep_subnet: String,
}

impl Default for LanDevicesConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            scan_interval_secs: 30,
            ping_sweep_enabled: false,
            ping_sweep_subnet: String::new(),
        }
    }
}


impl Config {
    /// Lädt die Konfiguration aus einer TOML-Datei am gegebenen Pfad.
    ///
    /// Fehlende Felder in der Datei werden mit Defaults aufgefüllt.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let raw = std::fs::read_to_string(path)?;
        let config: Config = toml::from_str(&raw)?;
        Ok(config)
    }

    /// Lädt die Konfiguration aus einem TOML-String (z. B. für Tests).
    pub fn load_from_str(raw: &str) -> Result<Self, ConfigError> {
        let config: Config = toml::from_str(raw)?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_hat_erwartete_werte() {
        let config = Config::default();
        assert_eq!(config.ingestion.channel_capacity, 1024);
        assert_eq!(config.analysis.window_seconds, 60);
        assert_eq!(config.socket.path, "/run/logsentry/collector.sock");
    }

    #[test]
    fn default_socket_config_hat_erwartete_werte() {
        let config = Config::default();
        assert_eq!(config.socket.group, "logsentry");
        assert_eq!(config.socket.mode, 0o660);
        assert_eq!(config.socket.max_clients, 8);
        assert_eq!(config.socket.snapshot_interval_ms, 1000);
        assert_eq!(config.socket.min_snapshot_interval_ms, 250);
        assert_eq!(config.socket.hello_timeout_ms, 5000);
        assert_eq!(config.socket.recent_anomalies, 200);
        assert_eq!(config.socket.context_lines, 2000);
        assert_eq!(config.socket.context_max_lines, 200);
    }

    #[test]
    fn default_actions_config_ist_fail_safe() {
        let config = Config::default();
        assert!(config.actions.dry_run, "Default muss dry_run=true sein");
        assert!(config.actions.allowed_kinds.is_empty());
        assert!(config.actions.allowed_units.is_empty());
        assert_eq!(config.actions.rate_limit_max_actions, 3);
        assert_eq!(config.actions.rate_limit_window_minutes, 10);
        assert_eq!(config.actions.terminate_max_grace_secs, 60);
        assert_eq!(config.actions.block_ip_max_duration_secs, 604_800);
    }

    #[test]
    fn actions_config_teiluerberschreibung_laesst_restliche_defaults_stehen() {
        let raw = r#"
            [actions]
            dry_run = false
            allowed_kinds = ["restart_unit"]
            allowed_units = ["sshd.service"]
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert!(!config.actions.dry_run);
        assert_eq!(config.actions.allowed_kinds, vec!["restart_unit"]);
        assert_eq!(config.actions.allowed_units, vec!["sshd.service"]);
        // Nicht gesetzte Felder bleiben beim Default.
        assert_eq!(config.actions.rate_limit_max_actions, 3);
        assert_eq!(config.actions.self_filter_window_secs, 30);
    }

    #[test]
    fn default_prometheus_config_ist_deaktiviert() {
        let config = Config::default();
        assert!(!config.prometheus.enabled);
    }

    #[test]
    fn prometheus_config_kann_aktiviert_werden() {
        let raw = r#"
            [prometheus]
            enabled = true
            textfile_path = "/tmp/logsentry.prom"
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert!(config.prometheus.enabled);
        assert_eq!(config.prometheus.textfile_path, "/tmp/logsentry.prom");
    }

    #[test]
    fn socket_config_teiluerberschreibung_laesst_restliche_defaults_stehen() {
        let raw = r#"
            [socket]
            path = "/run/logsentry/dev.sock"
            max_clients = 2
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert_eq!(config.socket.path, "/run/logsentry/dev.sock");
        assert_eq!(config.socket.max_clients, 2);
        // Nicht gesetzte Felder bleiben beim Default.
        assert_eq!(config.socket.group, "logsentry");
        assert_eq!(config.socket.mode, 0o660);
    }

    #[test]
    fn leere_toml_ergibt_default_config() {
        let config = Config::load_from_str("").expect("leeres TOML muss parsbar sein");
        assert_eq!(config, Config::default());
    }

    #[test]
    fn teilweise_toml_ueberschreibt_nur_gesetzte_felder() {
        let raw = r#"
            [analysis]
            window_seconds = 120
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert_eq!(config.analysis.window_seconds, 120);
        // Nicht gesetzte Felder bleiben beim Default.
        assert_eq!(config.analysis.score_warn_threshold, 0.6);
        assert_eq!(config.ingestion.channel_capacity, 1024);
    }

    #[test]
    fn datei_laden_funktioniert() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file_path = dir.path().join("logsentry.toml");
        std::fs::write(
            &file_path,
            r#"
                [socket]
                path = "/run/logsentry/test.sock"
            "#,
        )
        .expect("schreiben");

        let config = Config::load_from_file(&file_path).expect("laden");
        assert_eq!(config.socket.path, "/run/logsentry/test.sock");
    }

    #[test]
    fn fehlende_datei_liefert_fehler_statt_panic() {
        let result = Config::load_from_file("/pfad/der/nicht/existiert.toml");
        assert!(result.is_err());
    }

    #[test]
    fn default_knowledge_graph_config_hat_erwartete_werte() {
        let config = Config::default();
        assert!(config.knowledge_graph.enabled);
        assert_eq!(
            config.knowledge_graph.graph_json_path,
            "~/.claude/activity-log/graphify-out/graph.json"
        );
        assert_eq!(config.knowledge_graph.poll_interval_secs, 2);
        assert_eq!(config.knowledge_graph.rotation_degrees_per_sec, 4.0);
        assert_eq!(config.knowledge_graph.idle_resume_secs, 2.5);
        assert_eq!(config.knowledge_graph.layout_iterations, 300);
    }

    #[test]
    fn dienste_default_blendet_desktop_infrastruktur_aus() {
        let config = Config::default();
        assert!(config.services.enabled);
        assert_eq!(config.services.poll_interval_seconds, 5);
        assert!(config.services.hide_prefixes.contains(&"gvfs-".to_string()));
        assert!(!config.services.hide_prefixes.iter().any(|p| "logsentry-graphsync.service".starts_with(p.as_str())));
    }

    #[test]
    fn home_overview_default_zeigt_auf_homegraph() {
        let config = Config::default();
        assert!(config.home_overview.enabled);
        assert_eq!(
            config.home_overview.graph_json_path,
            "~/.local/share/homegraph/graph.json"
        );
    }

    #[test]
    fn knowledge_graph_config_teiluerberschreibung_laesst_restliche_defaults_stehen() {
        let raw = r#"
            [knowledge_graph]
            enabled = false
            rotation_degrees_per_sec = 10.0
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert!(!config.knowledge_graph.enabled);
        assert_eq!(config.knowledge_graph.rotation_degrees_per_sec, 10.0);
        // Nicht gesetzte Felder bleiben beim Default.
        assert_eq!(config.knowledge_graph.poll_interval_secs, 2);
        assert_eq!(config.knowledge_graph.idle_resume_secs, 2.5);
    }

    #[test]
    fn graph_sync_teilkonfiguration_behaelt_ki_limits() {
        let raw = r#"
            [graph_sync]
            source_dirs = ["~/Notizen"]

            [graph_sync.llm]
            max_usd_per_day = 0.1
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert_eq!(config.graph_sync.source_dirs, vec!["~/Notizen".to_string()]);
        assert_eq!(config.graph_sync.llm.max_usd_per_day, 0.1);
        assert_eq!(config.graph_sync.llm.max_runs_per_day, 6);
        // Ohne ausdrückliches Einschalten kein KI-Aufruf, kein Guthaben.
        assert!(!config.graph_sync.llm.enabled);
        // Ohne Werkzeuge: Notizinhalte dürfen nie Aktionen auslösen.
        let args = &config.graph_sync.llm.args;
        let tools = args
            .iter()
            .position(|a| a == "--tools")
            .expect("--tools gesetzt");
        assert_eq!(args[tools + 1], "");
    }

    #[test]
    fn overlay_default_zeigt_auf_graphsync_ausgabe() {
        let config = Config::default();
        assert_eq!(
            config.knowledge_graph.links_overlay_path,
            config.graph_sync.output_path
        );
        assert_eq!(
            config.home_overview.links_overlay_path,
            config.graph_sync.output_path
        );
        assert!(config.knowledge_graph.overlay_adds_nodes);
        assert!(!config.home_overview.overlay_adds_nodes);
    }

    #[test]
    fn default_fleet_config_ist_deaktiviert_und_leer() {
        let config = Config::default();
        assert!(!config.fleet.enabled);
        assert!(config.fleet.hosts.is_empty());
    }

    #[test]
    fn fleet_config_mit_hosts_aus_toml() {
        let raw = r#"
            [fleet]
            enabled = true

            [[fleet.hosts]]
            name = "Heimserver"
            ssh_target = "max@heimserver.local"
            remote_socket_path = "/run/logsentry/collector.sock"

            [[fleet.hosts]]
            name = "Zweiter Test-Daemon"
            ssh_target = "localhost"
            remote_socket_path = "/run/user/1000/logsentry-test2/collector.sock"
            local_port = 18000
        "#;
        let config = Config::load_from_str(raw).expect("gueltiges TOML");
        assert!(config.fleet.enabled);
        assert_eq!(config.fleet.hosts.len(), 2);

        let first = &config.fleet.hosts[0];
        assert_eq!(first.name, "Heimserver");
        assert_eq!(first.ssh_target, "max@heimserver.local");
        assert_eq!(first.remote_socket_path, "/run/logsentry/collector.sock");
        assert_eq!(first.local_port, None);

        let second = &config.fleet.hosts[1];
        assert_eq!(second.local_port, Some(18000));
    }

    #[test]
    fn default_lan_devices_config_ist_deaktiviert() {
        let config = Config::default();
        assert!(!config.lan_devices.enabled);
        assert!(!config.lan_devices.ping_sweep_enabled);
        assert_eq!(config.lan_devices.scan_interval_secs, 30);
    }

    #[test]
    fn network_map_stadt_datenbank_hat_nutzerpfad_als_default() {
        let config = Config::default();
        assert_eq!(
            config.network_map.city_database_path,
            "~/.local/share/logsentry/dbip-city-lite.mmdb"
        );
    }

    #[test]
    fn network_map_stadt_datenbank_pfad_ist_per_toml_aenderbar_oder_abschaltbar() {
        let custom: Config = toml::from_str(
            r#"
            [network_map]
            city_database_path = "/opt/geo/GeoLite2-City.mmdb"
            "#,
        )
        .expect("gültiges TOML");
        assert_eq!(
            custom.network_map.city_database_path,
            "/opt/geo/GeoLite2-City.mmdb"
        );

        let off: Config = toml::from_str(
            r#"
            [network_map]
            city_database_path = ""
            "#,
        )
        .expect("gültiges TOML");
        assert!(off.network_map.city_database_path.is_empty());
    }
}
