//! The guided tour lives in the simulation (checked by its tests); it is re-exported here.

pub use simulation::scenario::ETAPES;

/// The step that publishes the sample photo (it must be generated first).
pub fn est_etape_photo(i: usize) -> bool {
    ETAPES.get(i).is_some_and(|e| e.titre == "Une photo, mais légère")
}
