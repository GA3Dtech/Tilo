//! Network time. By default the system clock; the simulation can replace it
//! with a virtual time (to advance time with a click).

use std::cell::Cell;

thread_local! {
    /// 0 = no simulated time. Per thread: the simulation (a single thread in
    /// the browser) and parallel tests do not interfere with each other.
    static HEURE_SIMULEE: Cell<u64> = const { Cell::new(0) };
}

/// Current time in milliseconds since the Unix epoch.
pub fn maintenant_ms() -> u64 {
    let simulee = HEURE_SIMULEE.with(|h| h.get());
    if simulee != 0 {
        return simulee;
    }
    heure_systeme()
}

/// Sets the virtual time (simulation). `None` goes back to the system clock.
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

/// In the browser, `SystemTime` does not exist: the simulation always provides the time.
#[cfg(target_arch = "wasm32")]
fn heure_systeme() -> u64 {
    0
}
