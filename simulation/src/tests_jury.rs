//! Multi-device scenarios for the verifiable score (P0-5) and the random jury (P1-1).

use std::collections::BTreeSet;

use noyau::jury::{id_dossier, tirer, Graphe};
use noyau::rencontre::{nonce_aleatoire, DemiRencontre, InvitationEphemere};
use noyau::{
    maintenant_ms, regler_heure_simulee, Audience, CleAuteur, Compte, Identite, Palier, Rencontre, StockageMemoire,
};

const JOUR: u64 = 24 * 3600 * 1000;

/// Small deterministic generator (xorshift), so the statistics do not flicker.
struct Alea(u64);

impl Alea {
    fn suivant(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn jusqu_a(&mut self, n: usize) -> usize {
        (self.suivant() % n as u64) as usize
    }
    fn chance(&mut self, pour_cent: u64) -> bool {
        self.suivant() % 100 < pour_cent
    }
}

fn rencontre_entre(a: &Identite, b: &Identite) -> Rencontre {
    let t = maintenant_ms();
    let ia = InvitationEphemere::creer(a, nonce_aleatoire(), t, None).unwrap();
    let ib = InvitationEphemere::creer(b, nonce_aleatoire(), t, None).unwrap();
    DemiRencontre::creer(b, &ia, &ib, t).unwrap().completer(a).unwrap()
}

/// jury.md: 60 people in 3 villages; 20 authors of abusive posts, each with 6 sponsors of whom
/// half collude (and 3 more accomplices around them) and always vote "keep"; honest people
/// judge right 9 times out of 10. 200 abusive posts. With the old sponsors' vote most abuses go
/// unpunished; with a jury drawn at 2 hops, at most a quarter.
#[test]
fn des_parrains_complices_ne_tiennent_pas_le_jury() {
    regler_heure_simulee(Some(1_900_000_000_000));
    let mut alea = Alea(0x7110_2027);
    let n = 60;
    let gens: Vec<Identite> = (0..n)
        .map(|i| Identite::generer(&format!("Habitant {i}"), 46.5, 6.6).unwrap())
        .collect();
    let cle = |i: usize| gens[i].cle_publique();
    let mut g = Graphe::default();
    let mut voisins: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let rencontrer = |g: &mut Graphe, voisins: &mut Vec<BTreeSet<usize>>, a: usize, b: usize| {
        if a != b && voisins[a].insert(b) {
            voisins[b].insert(a);
            g.ajouter_rencontre(&rencontre_entre(&gens[a], &gens[b]));
        }
    };
    // Each person meets 6 people of their village and, sometimes, someone from elsewhere.
    for i in 0..n {
        let village = i / 20;
        for _ in 0..3 {
            let j = village * 20 + alea.jusqu_a(20);
            rencontrer(&mut g, &mut voisins, i, j);
        }
        if alea.chance(30) {
            let j = alea.jusqu_a(n);
            rencontrer(&mut g, &mut voisins, i, j);
        }
    }
    // Everyone has one sponsor among the people they met.
    let mut parrains: Vec<Vec<usize>> = vec![vec![]; n];
    for i in 0..n {
        if let Some(&p) = voisins[i].iter().next() {
            parrains[i].push(p);
            g.ajouter_parrainage(cle(p), cle(i));
        }
    }
    // 20 abusive authors with 6 sponsors (met), half of them accomplices.
    let auteurs: Vec<usize> = (0..20).map(|k| (k * 3) % n).collect();
    let mut complices: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    for &a in &auteurs {
        while parrains[a].len() < 6 {
            let j = (a / 20) * 20 + alea.jusqu_a(20);
            if j != a && !parrains[a].contains(&j) {
                rencontrer(&mut g, &mut voisins, a, j);
                parrains[a].push(j);
                g.ajouter_parrainage(cle(j), cle(a));
            }
        }
        let p = parrains[a].clone();
        complices[a].extend(p.iter().rev().take(3));
        // Three more accomplices among the people two meetings away.
        let (deux, _) = g.a_distance(&cle(a));
        for j in deux.iter().take(3) {
            complices[a].insert(gens.iter().position(|x| x.cle_publique() == j.cle).unwrap());
        }
    }
    let personne_de = |c: &CleAuteur| gens.iter().position(|x| x.cle_publique() == *c).unwrap();

    let (mut impunis_parrains, mut impunis_jury, mut sans_jury) = (0, 0, 0);
    let mut total = 0;
    for &a in &auteurs {
        for k in 0..10 {
            total += 1;
            // Old rule: the author's sponsors vote, minus those the author sponsors in return.
            let juges: Vec<usize> = parrains[a].iter().copied().filter(|p| !parrains[*p].contains(&a)).collect();
            let retirer = juges
                .iter()
                .filter(|j| !complices[a].contains(j) && alea.chance(90))
                .count();
            if retirer < juges.len() / 2 + 1 {
                impunis_parrains += 1;
            }
            // Jury: reported by an honest person who met the author.
            let honnetes: Vec<usize> = voisins[a].iter().copied().filter(|v| !complices[a].contains(v)).collect();
            let signaleur = honnetes[alea.jusqu_a(honnetes.len().max(1)).min(honnetes.len().saturating_sub(1))];
            let mut proches: BTreeSet<CleAuteur> = g.parrains_de(&cle(signaleur));
            proches.extend(g.filleuls_de(&cle(signaleur)));
            proches.insert(cle(signaleur));
            let graine = id_dossier(&format!("abus {a} {k}"));
            let (deux, trois) = g.a_distance(&cle(a));
            let Some(t) = tirer(&graine, &deux, &trois, &g.exclus(&cle(a)), &|j| proches.contains(&j.cle)) else {
                sans_jury += 1;
                impunis_jury += 1;
                continue;
            };
            let retirer = t.candidats[..t.taille]
                .iter()
                .map(|j| personne_de(&j.cle))
                .filter(|j| !complices[a].contains(j) && alea.chance(90))
                .count();
            if retirer < t.taille / 2 + 1 {
                impunis_jury += 1;
            }
        }
    }
    let pc = |x: usize| x * 100 / total;
    assert_eq!(total, 200);
    assert!(pc(impunis_parrains) >= 50, "sponsors' vote: {}% unpunished", pc(impunis_parrains));
    assert!(
        pc(impunis_jury) <= 25,
        "jury: {}% unpunished ({} cases without a jury)",
        pc(impunis_jury),
        sans_jury
    );
    regler_heure_simulee(None);
}

fn deux(c: &mut [Compte], i: usize, j: usize) -> (&mut Compte, &mut Compte) {
    if i < j {
        let (a, b) = c.split_at_mut(j);
        (&mut a[i], &mut b[0])
    } else {
        let (a, b) = c.split_at_mut(i);
        (&mut b[0], &mut a[j])
    }
}

fn synchro(c: &mut [Compte], lecteur: usize, auteur: usize) {
    let (l, a) = deux(c, lecteur, auteur);
    let demande = l.demande(a.cle(), b"s", b"c").unwrap();
    let reponse = a.repondre(&demande, b"s", b"c");
    let cle = a.cle();
    l.integrer(cle, reponse).unwrap();
}

fn rencontrer(c: &mut [Compte], i: usize, j: usize) {
    let (a, b) = deux(c, i, j);
    noyau::rencontre::se_rencontrer(a, b).unwrap();
}

/// score-verifiable.md: the P0-2 ring of 21 keys that all met and sponsored each other, plus
/// one real meeting with an honest observer's contact, posting every day. No honest observer
/// sees *Linden* (articles, votations) within 30 days.
#[test]
fn un_anneau_de_21_cles_reste_sous_tilleul_aux_yeux_d_un_honnete() {
    let debut = 1_900_000_000_000;
    regler_heure_simulee(Some(debut));
    let creer = |nom: String| Compte::creer(Box::new(StockageMemoire::nouveau()), &nom, 46.5, 6.6).unwrap();
    // 0..21 the ring, 21 the honest contact H, 22 the observer R.
    let mut c: Vec<Compte> = (0..21).map(|i| creer(format!("Faux {i}"))).collect();
    c.push(creer("Hélène".into()));
    c.push(creer("Romain".into()));
    for i in 0..21 {
        for j in (i + 1)..21 {
            rencontrer(&mut c, i, j);
        }
    }
    for i in 0..21 {
        for j in 0..21 {
            if i != j {
                let (parrain, filleul) = deux(&mut c, i, j);
                let inv = filleul.invitation_brute(None).unwrap();
                if let Ok(p) = parrain.parrainer(&inv) {
                    filleul.recevoir_parrainage(&p).unwrap();
                }
            }
        }
    }
    rencontrer(&mut c, 0, 21);
    rencontrer(&mut c, 21, 22);
    // R follows X0 online (same as a topic acquaintance accepted on both sides).
    let (x0, r) = deux(&mut c, 0, 22);
    let (i0, ir) = (x0.invitation_brute(None).unwrap(), r.invitation_brute(None).unwrap());
    x0.ajouter_contact_en_ligne(&ir).unwrap();
    r.ajouter_contact_en_ligne(&i0).unwrap();
    let x = c[0].cle();
    for jour in 0..30u64 {
        regler_heure_simulee(Some(debut + jour * JOUR + 1000));
        c[0].publier(&format!("Jour {jour}"), None, true, Audience::tous()).unwrap();
        synchro(&mut c, 22, 0);
        synchro(&mut c, 22, 21);
        let s = c[22].score_observe(&x).unwrap();
        assert!(s.palier() < Palier::Tilleul, "day {jour}: {s:?}");
    }
    let s = c[22].score_observe(&x).unwrap();
    assert!(s.points >= 60, "the ring still looks active, at Young linden: {s:?}");
    regler_heure_simulee(None);
}

/// score-verifiable.md: an honest regular user (15 people met, a few sponsors, posting every
/// other day) reaches *Linden* within 3 months in the eyes of most of their contacts.
#[test]
fn un_habitant_regulier_atteint_tilleul_en_trois_mois() {
    let debut = 1_900_000_000_000;
    regler_heure_simulee(Some(debut));
    let mut c: Vec<Compte> = (0..16)
        .map(|i| Compte::creer(Box::new(StockageMemoire::nouveau()), &format!("Voisin {i}"), 46.5, 6.6).unwrap())
        .collect();
    // 0 is the user; each of the 15 others met them, and a few of the others.
    for i in 1..16 {
        regler_heure_simulee(Some(debut + i as u64 * 3 * JOUR));
        rencontrer(&mut c, 0, i);
        for k in 1..=3 {
            let j = 1 + (i + k * 4) % 15;
            if j != i && !c[i].est_contact(&c[j].cle()).unwrap() {
                rencontrer(&mut c, i, j);
            }
        }
    }
    for p in [1, 5, 9] {
        let (parrain, filleul) = deux(&mut c, p, 0);
        let inv = filleul.invitation_brute(None).unwrap();
        let s = parrain.parrainer(&inv).unwrap();
        filleul.recevoir_parrainage(&s).unwrap();
    }
    let u = c[0].cle();
    for jour in (0..90u64).step_by(2) {
        regler_heure_simulee(Some(debut + 45 * JOUR + jour * JOUR));
        c[0].publier(&format!("Nouvelles du jour {jour}"), None, true, Audience::tous()).unwrap();
        for i in 1..16 {
            synchro(&mut c, i, 0);
        }
        if jour % 10 == 0 {
            for i in 1..16 {
                for j in 1..16 {
                    if i != j && c[i].est_contact(&c[j].cle()).unwrap() {
                        synchro(&mut c, i, j);
                    }
                }
            }
        }
    }
    let tilleul = (1..16)
        .filter(|&i| c[i].palier_observe(&u).unwrap() >= Palier::Tilleul)
        .count();
    assert!(tilleul >= 10, "only {tilleul} of 15 contacts see Linden");
    regler_heure_simulee(None);
}
