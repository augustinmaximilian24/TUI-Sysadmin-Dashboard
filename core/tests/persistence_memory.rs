//! Regressionstest: Wiederholtes Sichern des vollen Bestands darf den
//! Prozessspeicher nicht aufblähen (der Daemon läuft mit `MemoryMax=256M`).
//!
//! Eigene Testdatei mit genau einem Test, weil der Speicher des ganzen
//! Prozesses gemessen wird und parallele Tests das Ergebnis verfälschen
//! würden.
#![cfg(target_os = "linux")]

use logsentry_core::baseline::{
    BaselineDb, BaselineKey, CountHistogram, DecayParams, HistogramConfig, PersistedState, Slot,
};
use logsentry_core::TemplateId;

/// Entspricht dem Standardwert von `max_baselines`.
const HISTOGRAMS: u64 = 20_000;
/// Mit unbegrenztem redb-Cache waren es über 100 MB, mit 16 MiB unter 25 MB.
const MAX_GROWTH_KB: u64 = 50 * 1024;

fn anon_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("RssAnon:"))
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn wiederholtes_sichern_haelt_speicher_begrenzt() {
    let config = HistogramConfig {
        decay: DecayParams::from_buckets(10_000.0),
        max_bins: 32,
    };
    let mut histogram = CountHistogram::default();
    for count in 1..=6 {
        histogram.observe(count, 1_000, &config);
    }
    let mut state = PersistedState::default();
    for i in 0..HISTOGRAMS {
        // Multiplikative Streuung: echte Template-IDs sind Hashes.
        let key = BaselineKey {
            unit_key: i % 97,
            template_id: TemplateId(i.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            slot: Slot((i % 48) as u8),
        };
        state.baselines.histograms.push((key, histogram.clone()));
    }

    let dir = tempfile::tempdir().unwrap();
    let db = BaselineDb::open(&dir.path().join("baselines.redb"), "test", 60).unwrap();
    let before = anon_rss_kb();
    for _ in 0..4 {
        db.save(&state).unwrap();
    }
    let growth = anon_rss_kb().saturating_sub(before);

    assert!(
        growth < MAX_GROWTH_KB,
        "Speicher wuchs beim Sichern um {growth} kB (erlaubt: {MAX_GROWTH_KB} kB)"
    );
}
