//! Mon réseau, vu depuis mon appareil : les personnes que je connais, où elles sont
//! à peu près (zone de 5 km), et qui s'est porté garant de qui.
//! Tout est calculé avec ce que j'ai déjà : mes contacts et les parrainages signés.

use crate::{geohash, CleAuteur, Compte, Groupe, Resultat};

#[derive(Clone, Debug, PartialEq)]
pub struct NoeudReseau {
    pub cle: CleAuteur,
    pub nom: String,
    /// Zone de 5 km, si je la connais (contacts et moi).
    pub zone: Option<String>,
    /// Centre approximatif de la zone.
    pub lat_lon: Option<(f64, f64)>,
    pub moi: bool,
    pub contact: bool,
    pub groupe: Option<Groupe>,
    pub niveau: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LienReseau {
    /// Moi → un contact (rencontré en vrai ou non).
    Contact { en_vrai: bool },
    /// Parrain → filleul.
    Parrainage,
}

#[derive(Clone, Debug, Default)]
pub struct Reseau {
    pub noeuds: Vec<NoeudReseau>,
    /// (de, vers, nature)
    pub liens: Vec<(CleAuteur, CleAuteur, LienReseau)>,
}

impl Reseau {
    fn noeud(&mut self, cle: CleAuteur, nom: &str) -> &mut NoeudReseau {
        if let Some(i) = self.noeuds.iter().position(|n| n.cle == cle) {
            return &mut self.noeuds[i];
        }
        self.noeuds.push(NoeudReseau {
            cle,
            nom: nom.to_string(),
            zone: None,
            lat_lon: None,
            moi: false,
            contact: false,
            groupe: None,
            niveau: 3,
        });
        self.noeuds.last_mut().expect("ajouté")
    }

    fn lier(&mut self, de: CleAuteur, vers: CleAuteur, nature: LienReseau) {
        if !self
            .liens
            .iter()
            .any(|(a, b, n)| *a == de && *b == vers && *n == nature)
        {
            self.liens.push((de, vers, nature));
        }
    }
}

impl Compte {
    pub fn reseau(&self) -> Resultat<Reseau> {
        let mut r = Reseau::default();
        let moi = self.cle();
        let zone = self.identite.zone.clone();
        {
            let n = r.noeud(moi, &self.identite.nom);
            n.moi = true;
            n.lat_lon = geohash::centre(&zone);
            n.zone = Some(zone);
        }
        for p in self.parrainages_recus()? {
            r.noeud(p.contenu.parrain, &p.contenu.nom_parrain);
            r.lier(p.contenu.parrain, moi, LienReseau::Parrainage);
        }
        for c in self.contacts()? {
            {
                let n = r.noeud(c.cle, &c.nom);
                n.contact = true;
                n.groupe = c.groupe;
                n.niveau = c.niveau;
                n.lat_lon = geohash::centre(&c.zone);
                n.zone = Some(c.zone.clone());
            }
            r.lier(
                moi,
                c.cle,
                LienReseau::Contact {
                    en_vrai: c.rencontre_en_vrai,
                },
            );
            for p in &c.parrainages {
                r.noeud(p.contenu.parrain, &p.contenu.nom_parrain);
                r.lier(p.contenu.parrain, c.cle, LienReseau::Parrainage);
            }
        }
        Ok(r)
    }
}
