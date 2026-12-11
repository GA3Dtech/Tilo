//! Heure du réseau. Par défaut l'horloge système ; la simulation peut la
//! remplacer par une heure virtuelle (pour faire avancer le temps d'un clic).

use std::cell::Cell;

thread_local! {
    /// 0 = pas d'heure simulée. Propre à chaque thread : la simulation (un seul
    /// thread dans le navigateur) et les tests en parallèle ne se gênent pas.
    static HEURE_SIMULEE: Cell<u64> = const { Cell::new(0) };
}

/// Heure actuelle en millisecondes depuis l'époque Unix.
pub fn maintenant_ms() -> u64 {
    let simulee = HEURE_SIMULEE.with(|h| h.get());
    if simulee != 0 {
        return simulee;
    }
    heure_systeme()
}

/// Fixe l'heure virtuelle (simulation). `None` revient à l'horloge système.
pub fn regler_heure_simulee(ms: Option<u64>) {
    HEURE_SIMULEE.with(|h| h.set(ms.unwrap_or(0)));
}

#[cfg(not(target_arch = "wasm32"))]
fn heure_systeme() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Dans le navigateur, `SystemTime` n'existe pas : la simulation fournit toujours l'heure.
#[cfg(target_arch = "wasm32")]
fn heure_systeme() -> u64 {
    0
}
