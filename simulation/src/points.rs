//! Tilo points in the simulated world (`docs/design/points-tilo.md`): a sale, a lost cat,
//! a place question, a book box. Points are printed (a `pt1.…` code) and "scanned" by people
//! standing in front of them; their channels travel like topics.

use noyau::points::IdPoint;

use crate::Monde;

impl Monde {
    /// Title of a point as `personne` knows it (or a short id).
    pub fn titre_point(&self, personne: usize, id: &IdPoint) -> String {
        self.compte(personne)
            .point(id)
            .ok()
            .flatten()
            .map(|c| c.point().contenu.titre.clone())
            .unwrap_or_else(|| id.hex()[..8].to_string())
    }
}
