//! La visite guidée vit dans la simulation (vérifiée par ses tests) ; on la réexporte ici.

pub use simulation::scenario::ETAPES;

/// L'étape qui publie la photo d'exemple (il faut la fabriquer avant).
pub fn est_etape_photo(i: usize) -> bool {
    ETAPES.get(i).is_some_and(|e| e.titre == "Une photo, mais légère")
}
