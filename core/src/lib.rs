//! Le moteur de Balai, sans interface : mesurer les disques, conseiller, nettoyer.

pub mod advice;
pub mod clean;
pub mod clues;
pub mod drives;
pub mod scan;
pub mod trash;
pub mod twins;

use std::time::{SystemTime, UNIX_EPOCH};

/// Secondes depuis 1970.
pub fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn now() -> u64 {
    secs(SystemTime::now())
}

/// La date la plus récente entre création et modification : un vieux fichier copié hier, ou
/// sorti hier d'une archive, est un fichier d'hier.
pub(crate) fn when(m: &std::fs::Metadata) -> u64 {
    let s = |t: std::io::Result<SystemTime>| t.map_or(0, secs);
    s(m.modified()).max(s(m.created()))
}

/// « 13,5 Go », compté comme l'Explorateur de Windows.
pub fn human(bytes: u64) -> String {
    let (mut v, mut unit) = (bytes as f64, "o");
    for u in ["Ko", "Mo", "Go", "To"] {
        if v < 1000.0 {
            break;
        }
        (v, unit) = (v / 1024.0, u);
    }
    if unit == "o" || v >= 99.95 {
        format!("{v:.0} {unit}")
    } else {
        format!("{v:.1} {unit}").replace('.', ",")
    }
}

/// « il y a 3 jours », « il y a 2 mois ».
pub fn ago(then: u64, now: u64) -> String {
    match days(then, now) {
        0 => "aujourd'hui".into(),
        1 => "hier".into(),
        d => format!("il y a {}", span(d)),
    }
}

/// « 3 jours », « 2 mois », « 4 ans ».
pub fn span(days: u64) -> String {
    match days {
        0..=1 => "un jour".into(),
        2..=59 => format!("{days} jours"),
        60..=729 => format!("{} mois", days / 30),
        _ => format!("{} ans", days / 365),
    }
}

pub fn days(then: u64, now: u64) -> u64 {
    now.saturating_sub(then) / 86_400
}
