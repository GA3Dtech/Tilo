//! Web demo: the simulated network in the browser, with the real Rust core.
//! Leptos UI, compiled to WebAssembly.

mod exemples;
mod i18n;
mod medias;
mod nouveaux;
mod ordinateur;
mod points;
mod visite;

use i18n::{t, t_dyn, tf};
use nouveaux::{Explorer, Messages, Reseau, Rue};

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;
use noyau::limites::RAYONS_KM;
use noyau::{Audience, Cercle, Choix, DroitAvance, GenreAvance, Groupe, IssueSignalement, Langue, Media, Motif, Palier};
use simulation::qui::*;
use simulation::{GenreEvenement, GenreTransfert, Monde, TypeAppareil, VueGenre, VuePost, VueVotation, HEURE, JOUR, MINUTE};
use wasm_bindgen::prelude::*;

thread_local! {
    static MONDE: RefCell<Monde> = RefCell::new(Monde::nouveau());
}

fn lire<R>(f: impl FnOnce(&Monde) -> R) -> R {
    MONDE.with(|m| f(&m.borrow()))
}

#[derive(Clone, Copy)]
struct Etat {
    version: RwSignal<u64>,
    lecture: RwSignal<bool>,
    etape: RwSignal<usize>,
    etapes_faites: RwSignal<usize>,
    message: RwSignal<Option<(String, bool)>>,
    occupe: RwSignal<Option<String>>,
}

impl Etat {
    fn rafraichir(&self) {
        self.version.update(|v| *v += 1);
    }

    fn suivre(&self) {
        self.version.track();
    }

    fn informer(&self, texte: impl Into<String>, erreur: bool) {
        self.message.set(Some((texte.into(), erreur)));
        let message = self.message;
        set_timeout(move || message.set(None), Duration::from_millis(4500));
    }

    fn agir<T>(&self, f: impl FnOnce(&mut Monde) -> noyau::Resultat<T>) -> Option<T> {
        let resultat = MONDE.with(|m| f(&mut m.borrow_mut()));
        self.rafraichir();
        match resultat {
            Ok(v) => Some(v),
            Err(e) => {
                self.informer(premiere_majuscule(&t_dyn(&e.to_string())), true);
                None
            }
        }
    }

    /// Advances the network by a few minutes so the action propagates.
    fn agir_et_propager<T>(&self, f: impl FnOnce(&mut Monde) -> noyau::Resultat<T>) -> Option<T> {
        self.agir(|m| {
            let r = f(m)?;
            m.avancer(MINUTE);
            Ok(r)
        })
    }

    fn agir_plus_tard(&self, attente: &str, f: impl FnOnce(&mut Monde) -> noyau::Resultat<()> + 'static) {
        let etat = *self;
        etat.occupe.set(Some(attente.to_string()));
        set_timeout(
            move || {
                etat.agir(f);
                etat.occupe.set(None);
            },
            Duration::from_millis(40),
        );
    }

    fn reinitialiser(&self, monde: Monde) {
        MONDE.with(|m| *m.borrow_mut() = monde);
        self.etape.set(0);
        self.etapes_faites.set(0);
        self.lecture.set(false);
        self.rafraichir();
    }
}

fn premiere_majuscule(texte: &str) -> String {
    let mut c = texte.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[wasm_bindgen(start)]
pub fn demarrer() {
    console_error_panic_hook::set_once();
    let racine = document().get_element_by_id("simulation").expect("élément #simulation");
    let racine: web_sys::HtmlElement = racine.dyn_into().expect("HtmlElement");
    if let Some(attente) = document().get_element_by_id("chargement") {
        attente.remove();
    }
    leptos::mount::mount_to(racine, App).forget();
}

const COULEURS: [&str; 8] = [
    "#d9822b", "#3a78b5", "#a04c9a", "#3f8a55", "#c2477a", "#2f8f8f", "#8a6d1f", "#5b5fc7",
];

fn couleur(personne: usize) -> &'static str {
    COULEURS.get(personne).copied().unwrap_or("#888")
}

fn prenom_de(nom: &str) -> String {
    nom.split(' ').next().unwrap_or(nom).to_string()
}

// --- Sizes ---

/// Size in bytes, with the unit and decimal separator of the current language.
fn taille(octets: usize) -> String {
    let brut = simulation::taille(octets);
    match brut.rsplit_once(' ') {
        Some((nombre, unite)) => {
            let nombre = if i18n::langue() == Langue::Francais { nombre.to_string() } else { nombre.replace(',', ".") };
            format!("{nombre} {}", t_dyn(unite))
        }
        None => brut,
    }
}

/// "Ordinateur d'Alice": French elision in French, `modele` (with `{0}` = the name) elsewhere.
fn avec_de(modele: &'static str, nom: &str) -> String {
    if i18n::langue() == Langue::Francais {
        modele.replace("{0}", &simulation::de(nom))
    } else {
        tf(modele, &[&nom])
    }
}

/// Audience summary, translated (same layout as `Audience::decrire`).
fn decrire_audience(a: &Audience) -> String {
    let mut parties: Vec<String> = a.cercles.iter().map(|c| format!("{} {}", t(c.groupe.nom()), c.niveau)).collect();
    if let Some(r) = a.rayon_km {
        parties.push(tf("{0} km à la ronde", &[&r]));
    }
    if a.publie_au_quartier() {
        parties.push(t("📍 quartier").to_string());
    }
    if parties.is_empty() {
        parties.push(t("Tous mes contacts").to_string());
    }
    for sujet in &a.sujets {
        parties.push(format!("#{sujet}"));
    }
    parties.join(" · ")
}

// --- Dates ---

fn date_lisible(ms: u64) -> String {
    let local = ms / 1000 + 3600;
    let jours = (local / 86_400) as i64;
    let (h, min) = ((local % 86_400) / 3600, (local % 3600) / 60);
    let (_, mois, jour) = civil(jours);
    let semaine = t(["jeu.", "ven.", "sam.", "dim.", "lun.", "mar.", "mer."][(jours.rem_euclid(7)) as usize]);
    let noms = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.",
    ];
    format!("{semaine} {jour} {} · {h:02}:{min:02}", t(noms[(mois - 1) as usize]))
}

fn civil(jours: i64) -> (i64, i64, i64) {
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let doe = z - ere * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = doy - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + ere * 400 + i64::from(mois <= 2), mois, jour)
}

fn duree_lisible(ms: u64) -> String {
    if ms >= JOUR {
        i18n::pluriel((ms / JOUR) as usize, "{0} jour", "{0} jours")
    } else if ms >= HEURE {
        tf("{0} h", &[&(ms / HEURE)])
    } else {
        tf("{0} min", &[&(ms / MINUTE).max(1)])
    }
}

fn il_y_a(maintenant: u64, quand: u64) -> String {
    let ecart = maintenant.saturating_sub(quand);
    if ecart < MINUTE {
        t("à l'instant").into()
    } else {
        tf("il y a {0}", &[&duree_lisible(ecart)])
    }
}

// --- Application ---

#[component]
fn App() -> impl IntoView {
    let etat = Etat {
        version: RwSignal::new(0),
        lecture: RwSignal::new(false),
        etape: RwSignal::new(0),
        etapes_faites: RwSignal::new(0),
        message: RwSignal::new(None),
        occupe: RwSignal::new(None),
    };
    provide_context(etat);
    let langue = RwSignal::new(i18n::langue_initiale());
    provide_context(langue);
    i18n::definir_langue(langue.get_untracked());

    let minuteur = set_interval_with_handle(
        move || {
            if etat.lecture.get_untracked() && etat.occupe.get_untracked().is_none() {
                MONDE.with(|m| m.borrow_mut().avancer(15 * MINUTE));
                etat.rafraichir();
            }
        },
        Duration::from_millis(1500),
    )
    .ok();
    on_cleanup(move || {
        if let Some(m) = minuteur {
            m.clear();
        }
    });

    // Changing language re-renders everything below (the world and the tour step are kept).
    move || {
        i18n::definir_langue(langue.get());
        view! { <Interface /> }
    }
}

#[component]
fn Interface() -> impl IntoView {
    view! {
        <Commandes />
        <div class="scene">
            <Visite />
            <Carte />
        </div>
        <Raccourcis />
        <div class="telephones" role="list">
            {(0..NOMBRE).map(|p| view! { <Telephone personne=p /> }).collect_view()}
        </div>
        <ordinateur::Ordinateur />
        <div class="bas">
            <Infrastructure />
            <Journal />
        </div>
        <Bandeau />
    }
}

#[component]
fn Commandes() -> impl IntoView {
    let etat = expect_context::<Etat>();
    let heure = move || {
        etat.suivre();
        date_lisible(lire(|m| m.heure()))
    };
    let avancer = move |duree: u64| {
        etat.agir(|m| {
            m.avancer(duree);
            Ok(())
        });
    };
    view! {
        <div class="commandes">
            <div class="horloge" aria-live="polite">
                <span class="horloge-titre">{t("Heure simulée")}</span>
                <strong>{heure}</strong>
            </div>
            <div class="boutons-temps">
                <button class="principal" on:click=move |_| etat.lecture.update(|l| *l = !*l)>
                    {move || if etat.lecture.get() { t("⏸ Pause") } else { t("▶ Laisser filer le temps") }}
                </button>
                <button on:click=move |_| avancer(HEURE)>{t("+1 heure")}</button>
                <button on:click=move |_| avancer(JOUR)>{t("+1 jour")}</button>
                <button on:click=move |_| avancer(7 * JOUR)>{t("+1 semaine")}</button>
                <button class="discret" on:click=move |_| etat.reinitialiser(Monde::nouveau())>{t("Recommencer")}</button>
                <ChoixLangue />
                <ChoixTheme />
            </div>
        </div>
    }
}

/// Interface language picker (the six languages of Tilo).
#[component]
fn ChoixLangue() -> impl IntoView {
    let langue = expect_context::<RwSignal<Langue>>();
    view! {
        <label class="choix-langue">
            <span class="sr">{t("Langue de l'interface")}</span>
            <span aria-hidden="true">"🌐"</span>
            <select
                on:change=move |ev| {
                    if let Some(l) = Langue::depuis_code(&event_target_value(&ev)) {
                        langue.set(l);
                    }
                }
                prop:value=move || langue.get().code()
            >
                {Langue::TOUTES
                    .into_iter()
                    .map(|l| view! { <option value=l.code() selected=l == i18n::langue()>{l.nom_natif()}</option> })
                    .collect_view()}
            </select>
        </label>
    }
}

/// Appearance: like the system, light or dark. Kept in this browser only (a convenience).
#[component]
fn ChoixTheme() -> impl IntoView {
    const CLE: &str = "tilo-theme";
    let stockage = || web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    let appliquer = |valeur: &str| {
        if let Some(racine) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
            let _ = match valeur {
                "light" | "dark" => racine.set_attribute("data-theme", valeur),
                _ => racine.remove_attribute("data-theme"),
            };
        }
    };
    let initial = stockage().and_then(|s| s.get_item(CLE).ok().flatten()).unwrap_or_else(|| "system".into());
    appliquer(&initial);
    let choix = RwSignal::new(initial);
    view! {
        <label class="choix-langue">
            <span class="sr">{t("Apparence")}</span>
            <span aria-hidden="true">"◐"</span>
            <select
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    appliquer(&v);
                    if let Some(s) = stockage() {
                        let _ = s.set_item(CLE, &v);
                    }
                    choix.set(v);
                }
                prop:value=move || choix.get()
            >
                <option value="system">{t("Comme le système")}</option>
                <option value="light">{t("Clair")}</option>
                <option value="dark">{t("Sombre")}</option>
            </select>
        </label>
    }
}

/// Short label of a language, for badges.
fn etiquette_langue(l: Langue) -> &'static str {
    match l {
        Langue::Francais => "FR",
        Langue::Italien => "IT",
        Langue::Allemand => "DE",
        Langue::SuisseAllemand => "CH-DE",
        Langue::Anglais => "EN",
        Langue::Espagnol => "ES",
    }
}

fn nom_palier(p: Palier) -> &'static str {
    t(p.nom())
}

fn nom_genre(g: GenreAvance) -> &'static str {
    match g {
        GenreAvance::Discussion => t("Discussion"),
        GenreAvance::Article => t("Article"),
        GenreAvance::Votation => t("Votation"),
    }
}

#[component]
fn Visite() -> impl IntoView {
    let etat = expect_context::<Etat>();
    let total = visite::ETAPES.len();
    let etape = move || etat.etape.get().min(total);
    let faire = move |_| {
        let i = etat.etape.get_untracked();
        if i >= total {
            return;
        }
        let action = visite::ETAPES[i].action;
        etat.lecture.set(false);
        let attente = if visite::est_etape_photo(i) {
            t("Fabrication et allègement de la photo…")
        } else {
            t("Un instant…")
        };
        etat.agir_plus_tard(attente, move |m| {
            if visite::est_etape_photo(i) && m.photo_exemple.is_none() {
                m.photo_exemple = medias::photo().ok();
            }
            action(m)
        });
        etat.etapes_faites.update(|f| *f = (*f).max(i + 1));
        etat.etape.set(i + 1);
    };
    view! {
        <section class="visite" aria-label=t("Visite guidée")>
            <div class="visite-tete">
                <span class="pastille">
                    {move || if etape() < total { tf("Étape {0} sur {1}", &[&(etape() + 1), &total]) } else { t("À vous de jouer").into() }}
                </span>
                <div class="progression" aria-hidden="true">
                    {(0..total)
                        .map(|i| view! { <span class:fait=move || { i < etat.etapes_faites.get() } class:ici=move || { i == etape() }></span> })
                        .collect_view()}
                </div>
            </div>
            {move || {
                let i = etape();
                if i < total {
                    let e = &visite::ETAPES[i];
                    view! {
                        <h2>{t(e.titre)}</h2>
                        <p>{t(e.texte)}</p>
                        <div class="visite-actions">
                            <button class="principal" on:click=faire disabled=move || etat.occupe.get().is_some()>
                                {t(e.bouton)}
                            </button>
                            <button class="discret" on:click=move |_| etat.etape.set(total)>{t("Passer la visite")}</button>
                        </div>
                    }
                        .into_any()
                } else {
                    view! {
                        <h2>{t("Le réseau est à vous")}</h2>
                        <p>
                            {t("Chaque téléphone fonctionne vraiment : publiez pour un groupe ou à la ronde, suivez un sujet, signalez, jugez comme juré·e, mettez un profil en pause ou laissez filer le temps. Tout tourne dans votre navigateur, avec le même code Rust que l'appli.")}
                        </p>
                        <div class="visite-actions">
                            <button class="principal" on:click=move |_| etat.reinitialiser(Monde::anime())>{t("Partir d'un réseau déjà animé")}</button>
                            <button class="discret" on:click=move |_| etat.reinitialiser(Monde::nouveau())>{t("Refaire la visite")}</button>
                        </div>
                    }
                        .into_any()
                }
            }}
            {move || etat.occupe.get().map(|t| view! { <p class="occupe">{t}</p> })}
        </section>
    }
}

// --- Region map ---

/// Position of the devices on the map (viewBox 900 × 520).
fn position(appareil: usize) -> (f64, f64) {
    match appareil {
        0 => (445.0, 292.0),  // Alice, Lausanne
        1 => (342.0, 306.0),  // Alice's personal node
        2 => (540.0, 282.0),  // Bob, Lausanne
        3 => (525.0, 190.0),  // Carole, Lausanne-Chailly
        4 => (290.0, 215.0),  // David, Renens
        5 => (650.0, 322.0),  // Emma, Pully
        6 => (135.0, 318.0),  // Farid, Morges
        7 => (800.0, 372.0),  // Gaëlle, Vevey
        8 => (450.0, 72.0),   // Hugo, Yverdon
        10 => (585.0, 118.0), // linked device
        _ => (720.0, 115.0),  // community relay
    }
}

#[component]
fn Carte() -> impl IntoView {
    let etat = expect_context::<Etat>();
    let liens = move || {
        etat.suivre();
        lire(|m| {
            let mut lignes = Vec::new();
            for a in 0..NOMBRE {
                for b in (a + 1)..NOMBRE {
                    if !m.personnes[a].debranchee && !m.personnes[b].debranchee && m.est_contact(a, b) {
                        let ((x1, y1), (x2, y2)) = (position(m.telephone(a)), position(m.telephone(b)));
                        let en_ligne = m.contacts(a).iter().any(|c| c.personne == Some(b) && !c.en_vrai);
                        lignes.push(view! {
                            <line class="lien" class:en-ligne=en_ligne x1=x1.to_string() y1=y1.to_string() x2=x2.to_string() y2=y2.to_string() />
                        });
                    }
                }
            }
            lignes.collect_view()
        })
    };
    let transferts = move || {
        let version = etat.version.get();
        lire(|m| {
            m.transferts_du_tour()
                .into_iter()
                .map(|t| {
                    let ((x1, y1), (x2, y2)) = (position(t.de), position(t.vers));
                    let classe = match t.genre {
                        GenreTransfert::Posts => "flux posts",
                        GenreTransfert::Retraits => "flux retraits",
                        GenreTransfert::Interne => "flux interne",
                        GenreTransfert::Hebergement => "flux hebergement",
                        GenreTransfert::Sujet => "flux sujet",
                        GenreTransfert::Message => "flux message",
                        GenreTransfert::Pilotage => "flux pilotage",
                        GenreTransfert::Refus => "flux refus",
                    };
                    let chemin = format!("path('M {x1} {y1} L {x2} {y2}')");
                    view! {
                        <g class=classe data-v=version.to_string()>
                            <line x1=x1.to_string() y1=y1.to_string() x2=x2.to_string() y2=y2.to_string() />
                            <circle r="6" style=format!("offset-path:{chemin}") />
                        </g>
                    }
                })
                .collect_view()
        })
    };
    let noeuds = move || {
        etat.suivre();
        lire(|m| {
            (0..m.appareils.len())
                .map(|i| {
                    let app = &m.appareils[i];
                    let (x, y) = position(i);
                    let (posts, poids) = m.stockage(i);
                    let pause = app.proprietaire.is_some_and(|p| app.type_appareil == TypeAppareil::Telephone && m.en_pause(p));
                    let actif = app.en_ligne && !app.hors_service;
                    let teinte = app.proprietaire.map(couleur).unwrap_or("#6b6b5e");
                    let titre = match app.type_appareil {
                        TypeAppareil::Telephone => app.proprietaire.map(|p| m.personnes[p].prenom.clone()).unwrap_or_default(),
                        TypeAppareil::NoeudPerso => t("Nœud perso").into(),
                        TypeAppareil::Relais => t("Relais communautaire").into(),
                        TypeAppareil::Ordinateur => match app.proprietaire {
                            Some(p) => avec_de("Ordinateur {0}", &m.personnes[p].prenom),
                            None => t("Ordinateur").into(),
                        },
                    };
                    let detail = if app.hors_service {
                        t("a quitté le réseau").to_string()
                    } else if !app.en_ligne {
                        t("en veille").to_string()
                    } else if app.type_appareil == TypeAppareil::Ordinateur {
                        if app.proprietaire.is_some() { t("lié · ne stocke rien").to_string() } else { t("pas encore lié").to_string() }
                    } else if pause {
                        t("profil en pause").to_string()
                    } else {
                        format!("{} · {}", i18n::pluriel(posts, "{0} post", "{0} posts"), taille(poids))
                    };
                    let aria = format!("{} : {}", app.nom, detail);
                    let forme = match app.type_appareil {
                        TypeAppareil::Telephone => view! {
                            <rect x=(x - 11.0).to_string() y=(y - 18.0).to_string() width="22" height="36" rx="5" fill=teinte />
                            <rect x=(x - 7.5).to_string() y=(y - 13.0).to_string() width="15" height="23" rx="2" class="ecran" />
                        }
                        .into_any(),
                        TypeAppareil::NoeudPerso => view! {
                            <rect x=(x - 20.0).to_string() y=(y - 12.0).to_string() width="40" height="24" rx="4" fill=teinte />
                            <circle cx=(x - 10.0).to_string() cy=y.to_string() r="3" class="voyant" />
                            <rect x=(x - 2.0).to_string() y=(y - 5.0).to_string() width="16" height="10" rx="2" class="ecran" />
                        }
                        .into_any(),
                        TypeAppareil::Ordinateur => view! {
                            <rect x=(x - 20.0).to_string() y=(y - 16.0).to_string() width="40" height="26" rx="3" fill=teinte />
                            <rect x=(x - 16.0).to_string() y=(y - 12.0).to_string() width="32" height="18" rx="1" class="ecran" />
                            <rect x=(x - 26.0).to_string() y=(y + 10.0).to_string() width="52" height="5" rx="2" fill=teinte />
                        }
                        .into_any(),
                        TypeAppareil::Relais => view! {
                            <rect x=(x - 26.0).to_string() y=(y - 15.0).to_string() width="52" height="30" rx="6" fill=teinte />
                            <line x1=(x - 17.0).to_string() y1=(y - 5.0).to_string() x2=(x + 17.0).to_string() y2=(y - 5.0).to_string() class="fente" />
                            <line x1=(x - 17.0).to_string() y1=(y + 5.0).to_string() x2=(x + 17.0).to_string() y2=(y + 5.0).to_string() class="fente" />
                        }
                        .into_any(),
                    };
                    let dy = if app.type_appareil == TypeAppareil::Telephone { 32.0 } else { 29.0 };
                    view! {
                        <g
                            class="appareil"
                            class:eteint=!actif
                            class:pause=pause
                            role="button"
                            tabindex="0"
                            aria-label=aria
                            on:click=move |_| {
                                etat.agir(|m| {
                                    m.basculer_en_ligne(i);
                                    Ok(())
                                });
                            }
                        >
                            {forme}
                            <text x=x.to_string() y=(y + dy).to_string() class="nom" text-anchor="middle">{titre}</text>
                            <text x=x.to_string() y=(y + dy + 14.0).to_string() class="detail" text-anchor="middle">{detail}</text>
                        </g>
                    }
                })
                .collect_view()
        })
    };
    view! {
        <section class="plan" aria-label=t("Carte du réseau")>
            <svg viewBox="0 0 900 520" role="img" aria-label=t("Les appareils de la région et leurs échanges, sans serveur central")>
                <g class="fond" aria-hidden="true">
                    <path class="lac" d="M0 398 C 120 392, 200 404, 300 400 S 470 392, 560 400 S 720 410, 820 418 S 880 425, 900 430 L 900 520 L 0 520 Z" />
                    <text x="560" y="470" class="nom-lac" text-anchor="middle">{t("Lac Léman")}</text>
                    <text x="450" y="30" class="ville">{t("Yverdon · 29 km")}</text>
                    <text x="290" y="168" class="ville" text-anchor="middle">{t("Renens")}</text>
                    <text x="135" y="272" class="ville" text-anchor="middle">{t("Morges")}</text>
                    <text x="470" y="370" class="ville" text-anchor="middle">{t("Lausanne")}</text>
                    <text x="650" y="384" class="ville" text-anchor="middle">{t("Pully")}</text>
                    <text x="800" y="438" class="ville" text-anchor="middle">{t("Vevey")}</text>
                    <g transform="translate(175 130)">
                        <rect x="-5" y="2" width="10" height="26" rx="3" class="tronc" />
                        <circle cx="0" cy="-8" r="22" class="feuillage" />
                        <circle cx="-14" cy="6" r="13" class="feuillage clair" />
                        <circle cx="15" cy="5" r="14" class="feuillage clair" />
                        <circle cx="-6" cy="-16" r="3" class="fleur" />
                        <circle cx="8" cy="-4" r="3" class="fleur" />
                    </g>
                    <text x="175" y="176" class="legende-place" text-anchor="middle">{t("Aucun serveur central")}</text>
                </g>
                {liens}
                {transferts}
                {noeuds}
            </svg>
            <p class="legende">
                <span><i class="cle posts"></i>{t("nouveaux posts")}</span>
                <span><i class="cle retraits"></i>{t("copies effacées")}</span>
                <span><i class="cle sujet"></i>{t("via un sujet ou le quartier")}</span>
                <span><i class="cle message"></i>{t("message direct")}</span>
                <span><i class="cle pilotage"></i>{t("ordre de l'ordinateur")}</span>
                <span><i class="cle interne"></i>{t("vers le nœud perso")}</span>
                <span><i class="cle hebergement"></i>{t("copie sur le relais")}</span>
                <span>{t("Pointillés : contacts. Touchez un appareil pour le mettre en veille.")}</span>
            </p>
        </section>
    }
}

#[component]
fn Raccourcis() -> impl IntoView {
    let etat = expect_context::<Etat>();
    view! {
        <nav class="raccourcis" aria-label=t("Aller à un téléphone")>
            {(0..NOMBRE)
                .map(|p| {
                    let prenom = lire(|m| m.personnes[p].prenom.clone());
                    let ville = lire(|m| m.personnes[p].ville.clone());
                    let alertes = move || {
                        etat.suivre();
                        lire(|m| {
                            m.dossiers_a_juger(p).iter().filter(|d| d.mon_choix.is_none()).count() + m.propositions_pour(p).len()
                        })
                    };
                    view! {
                        <button
                            style=format!("--perso:{}", couleur(p))
                            on:click=move |_| {
                                if let Some(el) = document().get_element_by_id(&format!("tel-{p}")) {
                                    let options = web_sys::ScrollIntoViewOptions::new();
                                    options.set_behavior(web_sys::ScrollBehavior::Smooth);
                                    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                                    options.set_inline(web_sys::ScrollLogicalPosition::Start);
                                    el.scroll_into_view_with_scroll_into_view_options(&options);
                                }
                            }
                        >
                            <span class="pastille-perso"></span>
                            {prenom}
                            <small>{ville}</small>
                            {move || (alertes() > 0).then(|| view! { <b class="alerte">{alertes()}</b> })}
                        </button>
                    }
                })
                .collect_view()}
        </nav>
    }
}

// --- Phones ---

#[derive(Clone, Copy, PartialEq)]
enum Onglet {
    Fil,
    Rue,
    Messages,
    Reseau,
    Explorer,
    Publier,
    Contacts,
    Profil,
}

impl Onglet {
    const TOUS: [(Onglet, &'static str, &'static str); 8] = [
        (Onglet::Fil, "☰", "Fil"),
        (Onglet::Rue, "⌂", "Rue"),
        (Onglet::Messages, "✉", "Messages"),
        (Onglet::Reseau, "⌖", "Réseau"),
        (Onglet::Explorer, "#", "Explorer"),
        (Onglet::Publier, "✎", "Publier"),
        (Onglet::Contacts, "☺", "Contacts"),
        (Onglet::Profil, "⚙", "Profil"),
    ];
}

#[component]
fn Telephone(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let onglet = RwSignal::new(Onglet::Fil);
    // A person's page (showcase and current posts), opened from the street or contacts.
    let page: RwSignal<Option<usize>> = RwSignal::new(None);
    // Conversation open in the Messages tab.
    let discussion: RwSignal<Option<usize>> = RwSignal::new(None);
    let tel = lire(|m| m.telephone(personne));
    let prenom = lire(|m| m.personnes[personne].prenom.clone());
    let nom = lire(|m| m.personnes[personne].nom.clone());
    let en_ligne = move || {
        etat.suivre();
        lire(|m| m.appareils[tel].en_ligne)
    };
    // Memo: the tabs are only recreated when this boolean changes, not on every
    // simulation tick (otherwise their local state, filter or input, would be lost).
    let parti = Memo::new(move |_| {
        etat.suivre();
        lire(|m| m.personnes[personne].debranchee)
    });
    let pause = move || {
        etat.suivre();
        lire(|m| !m.personnes[personne].debranchee && m.en_pause(personne))
    };
    let sous_titre = move || {
        etat.suivre();
        lire(|m| {
            let parrains: Vec<String> = m.parrains(personne).iter().map(|n| prenom_de(n)).collect();
            let ville = &m.personnes[personne].ville;
            if parrains.is_empty() {
                tf("{0} · pas encore parrainé·e", &[&ville])
            } else {
                tf("{0} · parrainé·e par {1}", &[&ville, &parrains.join(", ")])
            }
        })
    };
    let heure_courte = move || {
        etat.suivre();
        let d = date_lisible(lire(|m| m.heure()));
        d.rsplit(' ').next().unwrap_or("").to_string()
    };
    let alertes = move || {
        etat.suivre();
        lire(|m| {
            m.dossiers_a_juger(personne)
                .iter()
                .filter(|d| d.mon_choix.is_none())
                .count()
        })
    };
    let alertes_contacts = move || {
        etat.suivre();
        lire(|m| m.propositions_pour(personne).len())
    };
    let non_lus = move || {
        etat.suivre();
        lire(|m| {
            if m.personnes[personne].debranchee {
                0
            } else {
                m.non_lus(personne)
            }
        })
    };
    let pastille = move |o: Onglet| match o {
        Onglet::Profil => alertes(),
        Onglet::Contacts => alertes_contacts(),
        Onglet::Messages => non_lus(),
        _ => 0,
    };
    view! {
        <article
            class="telephone"
            id=format!("tel-{personne}")
            role="listitem"
            style=format!("--perso:{}", couleur(personne))
            class:dort=move || !en_ligne()
        >
            <div class="barre-etat">
                <span>{heure_courte}</span>
                <span class="encoche"></span>
                <span>{move || if en_ligne() { t("● en ligne") } else { t("○ veille") }}</span>
            </div>
            <header class="tel-tete">
                <span class="avatar">{prenom.chars().next().unwrap_or('?').to_string()}</span>
                <div class="tel-nom">
                    <strong>{nom}</strong>
                    <small>{sous_titre}</small>
                </div>
                <button
                    class="veille"
                    title=t("Mettre en veille ou réveiller ce téléphone")
                    disabled=move || parti.get()
                    on:click=move |_| {
                        etat.agir(|m| {
                            m.basculer_en_ligne(tel);
                            Ok(())
                        });
                    }
                >
                    {move || if en_ligne() { t("Veille") } else { t("Réveiller") }}
                </button>
            </header>
            {move || pause().then(|| view! { <p class="bandeau-pause">{t("Profil en pause : personne ne voit vos posts")}</p> })}
            <nav class="onglets" aria-label=t("Onglets")>
                {Onglet::TOUS
                    .into_iter()
                    .map(|(o, icone, nom)| {
                        view! {
                            <button
                                class:actif=move || onglet.get() == o
                                aria-label=t(nom)
                                on:click=move |_| {
                                    if o == Onglet::Rue {
                                        page.set(None);
                                    }
                                    onglet.set(o)
                                }
                            >
                                <span class="icone" aria-hidden="true">{icone}</span>
                                <span class="libelle">{t(nom)}</span>
                                {move || (pastille(o) > 0).then(|| view! { <b class="alerte">{pastille(o)}</b> })}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
            <div class="tel-corps">
                {move || {
                    if parti.get() {
                        return view! {
                            <div class="vide">
                                <strong>{t("Compte débranché")}</strong>
                                <p>{t("Il ne reste rien de ce compte dans le réseau : ni posts, ni copies, ni profil.")}</p>
                            </div>
                        }
                        .into_any();
                    }
                    match onglet.get() {
                        Onglet::Fil => view! { <Fil personne=personne /> }.into_any(),
                        Onglet::Rue => view! { <Rue personne=personne page=page /> }.into_any(),
                        Onglet::Messages => view! { <Messages personne=personne discussion=discussion /> }.into_any(),
                        Onglet::Reseau => view! { <Reseau personne=personne /> }.into_any(),
                        Onglet::Explorer => view! { <Explorer personne=personne /> }.into_any(),
                        Onglet::Publier => view! { <Publier personne=personne onglet=onglet /> }.into_any(),
                        Onglet::Contacts => view! { <Contacts personne=personne onglet=onglet page=page discussion=discussion /> }.into_any(),
                        Onglet::Profil => view! { <Profil personne=personne /> }.into_any(),
                    }
                }}
            </div>
        </article>
    }
}

/// Feed filter: a name and hashtags.
type Filtre = Option<(String, Vec<String>)>;

#[component]
fn Fil(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let filtre: RwSignal<Filtre> = RwSignal::new(None);
    let edition: RwSignal<Option<(String, String)>> = RwSignal::new(None);
    let signalement: RwSignal<Option<String>> = RwSignal::new(None);
    let puces = move || {
        etat.suivre();
        let (groupes, sujets) = lire(|m| (m.groupes_interets(personne), m.sujets_suivis(personne)));
        let mut puces: Vec<(String, Vec<String>)> =
            vec![(t("📍 Autour de moi").into(), vec![simulation::FILTRE_AUTOUR.into()])];
        puces.extend(groupes);
        for s in sujets {
            puces.push((format!("#{s}"), vec![s]));
        }
        puces
    };
    let langues_fil = move || {
        etat.suivre();
        lire(|m| m.filtre_langues(personne))
    };
    let basculer_langue = move |l: Option<Langue>| {
        etat.agir(move |m| {
            let mut liste = m.filtre_langues(personne);
            match l {
                None => liste.clear(),
                Some(l) if liste.contains(&l) => liste.retain(|x| *x != l),
                Some(l) => liste.push(l),
            }
            m.definir_filtre_langues(personne, &liste)
        });
    };
    view! {
        <div class="fil">
            <div class="puces langues" role="group" aria-label=t("Langues du fil")>
                <span class="puces-titre">"🌐"</span>
                <button class:actif=move || langues_fil().is_empty() on:click=move |_| basculer_langue(None)>
                    {t("Toutes les langues")}
                </button>
                {Langue::TOUTES
                    .into_iter()
                    .map(|l| {
                        view! {
                            <button
                                class:actif=move || langues_fil().contains(&l)
                                title=l.nom_natif()
                                on:click=move |_| basculer_langue(Some(l))
                            >
                                {etiquette_langue(l)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            {move || {
                let puces = puces();
                (!puces.is_empty())
                    .then(|| {
                        view! {
                            <div class="puces">
                                <button class:actif=move || filtre.with(|f| f.is_none()) on:click=move |_| filtre.set(None)>{t("Tout")}</button>
                                {puces
                                    .into_iter()
                                    .map(|(nom, tags)| {
                                        let n2 = nom.clone();
                                        view! {
                                            <button
                                                class:actif=move || filtre.with(|f| f.as_ref().is_some_and(|(x, _)| *x == n2))
                                                on:click=move |_| filtre.set(Some((nom.clone(), tags.clone())))
                                            >
                                                {nom.clone()}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                    })
            }}
            {move || {
                etat.suivre();
                let tags = filtre.get().map(|(_, t)| t);
                let (posts, maintenant) = lire(|m| (m.fil(personne, tags.as_deref()), m.heure()));
                if posts.is_empty() {
                    return view! {
                        <div class="vide">
                            <strong>{t("Rien pour l'instant")}</strong>
                            <p>{t("Le fil ne montre que vos posts, ceux de vos contacts, les sujets que vous suivez et, si vous le suivez, votre quartier. Du plus récent au plus ancien : pas d'algorithme, pas de publicité.")}</p>
                        </div>
                    }
                    .into_any();
                }
                posts.into_iter().map(|v| carte(personne, v, maintenant, edition, signalement)).collect_view().into_any()
            }}
        </div>
    }
}

fn carte(
    personne: usize,
    v: VuePost,
    maintenant: u64,
    edition: RwSignal<Option<(String, String)>>,
    signalement: RwSignal<Option<String>>,
) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let image = v.media.as_ref().and_then(|m| {
        let cle = v.id_origine.clone();
        medias::url(&cle, m.est_gif, || lire(|monde| monde.media(personne, &cle)))
    });
    let teinte = v.auteur_personne.map(couleur).unwrap_or("#777");
    let chaine = (!v.chaine.is_empty()).then(|| {
        let prenoms: Vec<String> = v.chaine.iter().map(|n| prenom_de(n)).collect();
        tf("Relayé par {0}", &[&prenoms.join(" → ")])
    });
    let expiration = v.expire_dans.map(|ms| tf("expire dans {0}", &[&duree_lisible(ms)]));
    let id = v.id.clone();
    let est_relais_a_moi = v.de_moi && !v.chaine.is_empty();
    let original_a_moi = v.de_moi && v.chaine.is_empty();
    let media_info = v.media.as_ref().map(|m| {
        format!(
            "{} · {}×{} · {}",
            if m.est_gif { "GIF" } else { t("Photo") },
            m.largeur,
            m.hauteur,
            taille(m.octets)
        )
    });
    let (id_edit, id_sig) = (id.clone(), id.clone());
    let texte_initial = v.texte.clone();
    let en_edition = move || edition.with(|e| e.as_ref().is_some_and(|(i, _)| *i == id_edit));
    let en_signalement = move || signalement.with(|s| s.as_deref() == Some(id_sig.as_str()));
    let (id1, id2, id3, id4, id5, id6) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let raison = v.raison_pas_relais.clone().unwrap_or_default();
    let auteur_personne = v.auteur_personne;
    let est_votation = matches!(v.genre, VueGenre::Votation(_));
    let entete_genre = match &v.genre {
        VueGenre::Post => None,
        VueGenre::Discussion { titre, .. } => Some(("💬", t("Discussion"), titre.clone())),
        VueGenre::Article { titre } => Some(("📰", t("Article"), titre.clone())),
        VueGenre::Votation(_) => Some(("🗳", t("Votation"), String::new())),
        VueGenre::Reponse => Some(("↳", t("Réponse dans une discussion"), String::new())),
    };
    let long = matches!(v.genre, VueGenre::Article { .. }) && v.texte.chars().count() > 280;
    let deplie = RwSignal::new(false);
    let corps_genre = corps_genre(personne, &v, maintenant);
    view! {
        <div
            class="carte"
            class:indirect=!v.lien_direct
            class:sujet=v.via_sujet
            class:retenu=v.suspendu || v.en_moderation
            style=format!("--auteur:{teinte}")
        >
            {chaine.map(|c| view! { <p class="chaine">"↻ " {c}</p> })}
            {v.commentaire.clone().map(|c| view! { <p class="commentaire">"« " {c} " »"</p> })}
            <div class="carte-tete">
                <span class="point"></span>
                <strong>{if original_a_moi { t("Vous").to_string() } else { v.auteur.clone() }}</strong>
                <span class="quand">{il_y_a(maintenant, v.horodatage)}</span>
            </div>
            {(!original_a_moi).then(|| view! { <p class="confiance">{v.confiance.clone()}</p> })}
            {original_a_moi.then(|| view! { <p class="pour">{t("Pour :")} " " {v.audience.clone()}</p> })}
            {v.etat.clone().map(|e| view! { <p class="etat-post">{e}</p> })}
            {entete_genre.map(|(icone, genre, titre)| {
                view! {
                    <p class="genre">
                        <span class="genre-nom">{icone} " " {genre}</span>
                        {(!titre.is_empty()).then(|| view! { <strong class="genre-titre">{titre}</strong> })}
                    </p>
                }
            })}
            {move || {
                if en_edition() {
                    let i = id1.clone();
                    view! {
                        <div class="edition">
                            <textarea
                                rows="4"
                                maxlength="500"
                                prop:value=move || edition.with(|e| e.as_ref().map(|(_, t)| t.clone()).unwrap_or_default())
                                on:input=move |ev| edition.update(|e| if let Some((_, t)) = e { *t = event_target_value(&ev) })
                            ></textarea>
                            <div class="actions">
                                <button
                                    class="principal"
                                    on:click=move |_| {
                                        let texte = edition.with_untracked(|e| e.as_ref().map(|(_, t)| t.clone()).unwrap_or_default());
                                        let id = i.clone();
                                        if etat.agir_et_propager(move |m| m.modifier(personne, &id, &texte)).is_some() {
                                            edition.set(None);
                                        }
                                    }
                                >
                                    {t("Enregistrer")}
                                </button>
                                <button class="discret" on:click=move |_| edition.set(None)>{t("Annuler")}</button>
                            </div>
                        </div>
                    }
                    .into_any()
                } else {
                    let texte = texte_initial.clone();
                    let affiche = if long && !deplie.get() {
                        texte.chars().take(280).collect::<String>() + "…"
                    } else {
                        texte
                    };
                    (!texte_initial.is_empty())
                        .then(|| {
                            view! {
                                <p class="texte" class:article=long>{affiche}</p>
                                {long
                                    .then(|| {
                                        view! {
                                            <button class="lien-bouton" on:click=move |_| deplie.update(|d| *d = !*d)>
                                                {move || if deplie.get() { t("Réduire") } else { t("Lire la suite") }}
                                            </button>
                                        }
                                    })}
                            }
                        })
                        .into_any()
                }
            }}
            {image.map(|src| view! { <img src=src alt="" loading="lazy" /> })}
            {media_info.map(|i| view! { <p class="media-info">{i}</p> })}
            {corps_genre}
            <div class="badges">
                {v.langue.map(|l| view! { <span class="badge langue" title=l.nom_natif()>{etiquette_langue(l)}</span> })}
                {v.sujets.iter().map(|s| view! { <span class="badge sujet">{tf("#{0} · public", &[s])}</span> }).collect_view()}
                {v.modifie.then(|| view! { <span class="badge">{t("Modifié")}</span> })}
                {(!v.relayable).then(|| view! { <span class="badge cadenas">{t("🔒 Non relayable")}</span> })}
                {v.en_vitrine.then(|| view! { <span class="badge vitrine">{t("★ En vitrine")}</span> })}
                {v.juge_acceptable.then(|| view! { <span class="badge juge">{t("Jugé acceptable")}</span> })}
                {expiration.map(|e| view! { <span class="badge discret">{e}</span> })}
                <span class="badge discret">{taille(v.poids)}</span>
            </div>
            <div class="actions">
                {(!v.de_moi)
                    .then(|| {
                        view! {
                            <button
                                disabled=!v.peut_relayer
                                title=if v.peut_relayer { t("Relayer vers vos contacts").to_string() } else { raison.clone() }
                                on:click=move |_| {
                                    let id = id2.clone();
                                    etat.agir_et_propager(move |m| m.relayer(personne, &id, ""));
                                }
                            >
                                {t("↻ Relayer")}
                            </button>
                            <button class="discret" on:click=move |_| signalement.set(Some(id3.clone()))>{t("Signaler")}</button>
                        }
                    })}
                {(v.via_sujet && auteur_personne.is_some())
                    .then(|| {
                        let a = auteur_personne.unwrap_or(0);
                        view! {
                            <button on:click=move |_| { etat.agir(move |m| m.proposer_contact(personne, a)); }>{t("Proposer un contact")}</button>
                        }
                    })}
                {auteur_personne
                    .filter(|&a| a != personne && !v.de_moi && !v.via_sujet)
                    .map(|a| {
                        view! {
                            <button class="discret" title=t("Ne plus voir ses posts (il ou elle ne le saura pas)") on:click=move |_| { etat.agir(move |m| m.masquer(personne, a, true)); }>
                                {t("Masquer")}
                            </button>
                        }
                    })}
                {original_a_moi
                    .then(|| {
                        let (dedans, suspendu, moderation) = (v.en_vitrine, v.suspendu, v.en_moderation);
                        let texte = v.texte.clone();
                        let (i_vitrine, i_susp, i_suppr) = (id4.clone(), id5.clone(), id6.clone());
                        let i_edit = id.clone();
                        view! {
                            {(!est_votation)
                                .then(|| {
                                    view! { <button on:click=move |_| edition.set(Some((i_edit.clone(), texte.clone())))>{t("Modifier")}</button> }
                                })}
                            {(!moderation)
                                .then(|| {
                                    view! {
                                        <button on:click=move |_| {
                                            let id = i_susp.clone();
                                            etat.agir_et_propager(move |m| m.suspendre(personne, &id, !suspendu));
                                        }>{if suspendu { t("Réactiver") } else { t("Suspendre") }}</button>
                                    }
                                })}
                            {(!suspendu && !moderation)
                                .then(|| {
                                    view! {
                                        <button on:click=move |_| {
                                            let id = i_vitrine.clone();
                                            etat.agir_et_propager(move |m| m.basculer_vitrine(personne, &id).map(|_| ()));
                                        }>{if dedans { t("Sortir de la vitrine") } else { t("★ Vitrine") }}</button>
                                    }
                                })}
                            <button class="discret" on:click=move |_| {
                                let id = i_suppr.clone();
                                etat.agir_et_propager(move |m| m.retirer(personne, &id));
                            }>{t("Supprimer")}</button>
                        }
                    })}
                {est_relais_a_moi
                    .then(|| {
                        let i = id.clone();
                        view! {
                            <button class="discret" on:click=move |_| {
                                let id = i.clone();
                                etat.agir_et_propager(move |m| m.retirer(personne, &id));
                            }>{t("Retirer mon relais")}</button>
                        }
                    })}
            </div>
            {move || {
                en_signalement()
                    .then(|| {
                        let id = id.clone();
                        view! {
                            <div class="signalement">
                                <p>{t("Pourquoi signaler ce post ? Il disparaîtra pour vous seul·e, et un jury tiré au sort autour de son auteur le jugera, sans savoir qui l'a signalé.")}</p>
                                {Motif::TOUS
                                    .into_iter()
                                    .map(|motif| {
                                        let id = id.clone();
                                        view! {
                                            <button on:click=move |_| {
                                                let id = id.clone();
                                                if let Some(issue) = etat.agir_et_propager(move |m| m.signaler(personne, &id, motif, "")) {
                                                    signalement.set(None);
                                                    etat.informer(texte_issue(&issue), false);
                                                }
                                            }>{t_dyn(motif.nom())}</button>
                                        }
                                    })
                                    .collect_view()}
                                <button class="discret" on:click=move |_| signalement.set(None)>{t("Annuler")}</button>
                            </div>
                        }
                    })
            }}
        </div>
    }
}

/// What a discussion or a votation adds below the text: replies, ballot, results.
fn corps_genre(personne: usize, v: &VuePost, maintenant: u64) -> Option<AnyView> {
    let etat = expect_context::<Etat>();
    let id = v.id.clone();
    match v.genre.clone() {
        VueGenre::Discussion { reponses, .. } => {
            let reponse = RwSignal::new(String::new());
            let nombre = reponses.len();
            Some(
                view! {
                    <div class="reponses">
                        <p class="note">{i18n::pluriel(nombre, "{0} réponse", "{0} réponses")}</p>
                        {reponses
                            .into_iter()
                            .map(|r| {
                                let teinte = r.auteur_personne.map(couleur).unwrap_or("#777");
                                view! {
                                    <div class="reponse" style=format!("--auteur:{teinte}")>
                                        <strong>{if r.de_moi { t("Vous").to_string() } else { prenom_de(&r.auteur) }}</strong>
                                        <span class="quand">{il_y_a(maintenant, r.horodatage)}</span>
                                        <p>{r.texte}</p>
                                    </div>
                                }
                            })
                            .collect_view()}
                        <div class="repondre">
                            <input
                                type="text"
                                maxlength="500"
                                placeholder=t("Votre réponse…")
                                prop:value=move || reponse.get()
                                on:input=move |ev| reponse.set(event_target_value(&ev))
                            />
                            <button
                                disabled=move || reponse.with(|r| r.trim().is_empty())
                                on:click=move |_| {
                                    let texte = reponse.get_untracked();
                                    let id = id.clone();
                                    if etat.agir_et_propager(move |m| m.repondre_discussion(personne, &id, &texte)).is_some() {
                                        reponse.set(String::new());
                                    }
                                }
                            >
                                {t("Répondre")}
                            </button>
                        </div>
                    </div>
                }
                .into_any(),
            )
        }
        VueGenre::Votation(r) => Some(vue_votation(personne, id, r)),
        _ => None,
    }
}

fn vue_votation(personne: usize, id: String, r: VueVotation) -> AnyView {
    let etat = expect_context::<Etat>();
    let total: usize = r.voix.iter().sum();
    let peut_voter = !r.cloturee && r.mon_choix.is_none();
    let fin = if r.cloturee {
        tf("Votation close · {0}", &[&i18n::pluriel(r.votants, "{0} votant", "{0} votants")])
    } else {
        tf(
            "Ouverte jusqu'au {0} · {1}",
            &[&date_lisible(r.cloture), &i18n::pluriel(r.votants, "{0} votant", "{0} votants")],
        )
    };
    view! {
        <div class="votation">
            {r.options
                .iter()
                .enumerate()
                .map(|(i, option)| {
                    let id = id.clone();
                    let choisi = r.mon_choix == Some(i as u8);
                    let voix = r.voix.get(i).copied();
                    let part = voix.map(|v| if total > 0 { v * 100 / total } else { 0 });
                    view! {
                        <div class="option" class:choisie=choisi>
                            {if peut_voter {
                                view! {
                                    <button on:click=move |_| {
                                        let id = id.clone();
                                        etat.agir_et_propager(move |m| m.voter_votation(personne, &id, i as u8));
                                    }>{option.clone()}</button>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <span class="option-nom">{if choisi { "✓ " } else { "" }} {option.clone()}</span>
                                }
                                .into_any()
                            }}
                            {part.map(|p| {
                                view! {
                                    <span class="barre" style=format!("--part:{p}%")></span>
                                    <span class="voix">{format!("{} · {p} %", voix.unwrap_or(0))}</span>
                                }
                            })}
                        </div>
                    }
                })
                .collect_view()}
            <p class="note">{fin}</p>
            {r.mon_bulletin_omis
                .then(|| view! { <p class="note erreur">{t("Votre bulletin manque dans le résultat signé par l'auteur : il n'a pas été compté.")}</p> })}
            {(!r.cloturee)
                .then(|| view! { <p class="note">{t("Les résultats s'affichent à la clôture : chacun vote sans suivre la foule.")}</p> })}
        </div>
    }
    .into_any()
}

/// Kind of publication chosen in the composer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Genre {
    Post,
    Avance(GenreAvance),
}

#[component]
fn Publier(personne: usize, onglet: RwSignal<Onglet>) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let texte = RwSignal::new(String::new());
    let relayable = RwSignal::new(true);
    let niveaux: [RwSignal<u8>; 4] = std::array::from_fn(|_| RwSignal::new(0u8));
    let rayon = RwSignal::new(0u16);
    let sujets = RwSignal::new(String::new());
    let media: RwSignal<Option<(usize, Arc<Media>)>> = RwSignal::new(None);
    let attente = RwSignal::new(None::<String>);
    let genre = RwSignal::new(Genre::Post);
    let titre = RwSignal::new(String::new());
    let options: [RwSignal<String>; 5] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let duree = RwSignal::new(7u64);
    let langue_post = RwSignal::new(lire(|m| m.langue(personne)));
    let limite = move || match genre.get() {
        Genre::Avance(GenreAvance::Article) => noyau::limites::ARTICLE_MAX_CARACTERES,
        Genre::Avance(GenreAvance::Votation) => noyau::limites::VOTATION_QUESTION_MAX_CARACTERES,
        _ => noyau::limites::TEXTE_MAX_CARACTERES,
    };
    let compte = move || texte.with(|t| t.chars().count());
    let droits = move || {
        etat.suivre();
        lire(|m| m.droits_avances(personne))
    };

    let audience = move || {
        let cercles: Vec<Cercle> = Groupe::TOUS
            .iter()
            .zip(niveaux.iter())
            .filter_map(|(g, n)| {
                let n = n.get();
                (n > 0).then_some(Cercle { groupe: *g, niveau: n })
            })
            .collect();
        let r = rayon.get();
        let liste: Vec<String> = sujets
            .get()
            .split([',', ' '])
            .map(noyau::normaliser_sujet)
            .filter(|s| !s.is_empty())
            .collect();
        Audience {
            cercles,
            rayon_km: (r > 0).then_some(r),
            sujets: liste,
            points: vec![],
        }
    };
    let cercles_choisis = move || niveaux.iter().any(|n| n.get() > 0);
    let cercles_choisis_hors = move || niveaux.iter().any(|n| n.get_untracked() > 0);
    let suggestions = move || {
        let deja = sujets.get();
        noyau::hashtags(&texte.get())
            .into_iter()
            .filter(|h| !deja.contains(h.as_str()))
            .collect::<Vec<_>>()
    };

    let charger_exemple = move |gif: bool| {
        attente.set(Some(if gif {
            t("Fabrication et allègement du GIF…").into()
        } else {
            t("Fabrication et allègement de la photo…").into()
        }));
        set_timeout(
            move || {
                match if gif { medias::gif() } else { medias::photo() } {
                    Ok((poids, m)) => media.set(Some((poids, Arc::new(m)))),
                    Err(e) => etat.informer(t_dyn(&e.to_string()), true),
                }
                attente.set(None);
            },
            Duration::from_millis(40),
        );
    };

    let choisir_fichier = move |ev: leptos::ev::Event| {
        let entree: web_sys::HtmlInputElement = event_target(&ev);
        let Some(fichier) = entree.files().and_then(|f| f.get(0)) else {
            return;
        };
        attente.set(Some(tf("Allègement de « {0} »…", &[&fichier.name()])));
        spawn_local(async move {
            let octets = match wasm_bindgen_futures::JsFuture::from(fichier.array_buffer()).await {
                Ok(t) => js_sys::Uint8Array::new(&t).to_vec(),
                Err(_) => {
                    etat.informer(t("Impossible de lire ce fichier"), true);
                    attente.set(None);
                    return;
                }
            };
            set_timeout(
                move || {
                    match noyau::media::preparer(&octets) {
                        Ok(m) => media.set(Some((octets.len(), Arc::new(m)))),
                        Err(e) => etat.informer(premiere_majuscule(&t_dyn(&e.to_string())), true),
                    }
                    attente.set(None);
                },
                Duration::from_millis(30),
            );
        });
    };

    let publier_avance = move |g: GenreAvance| {
        let contenu = texte.get_untracked();
        let t_titre = titre.get_untracked();
        let opts: Vec<String> = options
            .iter()
            .map(|o| o.get_untracked().trim().to_string())
            .filter(|o| !o.is_empty())
            .collect();
        let jours = duree.get_untracked();
        let aud = audience();
        let l = langue_post.get_untracked();
        let fait = etat.agir_et_propager(move |m| {
            m.definir_langue(personne, l)?;
            match g {
                GenreAvance::Discussion => m.publier_discussion(personne, &t_titre, &contenu, aud),
                GenreAvance::Article => m.publier_article(personne, &t_titre, &contenu, aud),
                GenreAvance::Votation => {
                    let refs: Vec<&str> = opts.iter().map(|s| s.as_str()).collect();
                    m.publier_votation(personne, &contenu, &refs, jours, aud)
                }
            }
        });
        if fait.is_some() {
            etat.informer(tf("Publié : {0}.", &[&nom_genre(g)]), false);
            texte.set(String::new());
            titre.set(String::new());
            options.iter().for_each(|o| o.set(String::new()));
            genre.set(Genre::Post);
            onglet.set(Onglet::Fil);
        }
    };

    let publier = move |_| {
        if let Genre::Avance(g) = genre.get_untracked() {
            publier_avance(g);
            return;
        }
        let contenu = texte.get_untracked();
        let m = media.get_untracked();
        let aud = audience();
        let rel = relayable.get_untracked();
        let l = langue_post.get_untracked();
        let fait = etat.agir_et_propager(move |monde| {
            monde.definir_langue(personne, l)?;
            let (poids, med) = match m {
                Some((p, a)) => (Some(p), Some((*a).clone())),
                None => (None, None),
            };
            monde.publier_media(personne, &contenu, med, poids, rel, aud)
        });
        if let Some(publication) = fait {
            match (publication.poids_fichier, publication.media.as_ref()) {
                (Some(avant), Some(apres)) => etat.informer(
                    tf(
                        "Publié. {0} : {1} → {2}",
                        &[
                            &t(if apres.est_gif {
                                "GIF allégé"
                            } else {
                                "Photo allégée"
                            }),
                            &taille(avant),
                            &taille(apres.octets),
                        ],
                    ),
                    false,
                ),
                _ => etat.informer(tf("Publié ({0}).", &[&taille(publication.poids_post)]), false),
            }
            texte.set(String::new());
            media.set(None);
            sujets.set(String::new());
            onglet.set(Onglet::Fil);
        }
    };

    let avance = move || matches!(genre.get(), Genre::Avance(_));
    let avec_titre = move || matches!(genre.get(), Genre::Avance(GenreAvance::Discussion | GenreAvance::Article));
    let est_votation = move || genre.get() == Genre::Avance(GenreAvance::Votation);
    view! {
        <div class="publier">
            <div class="types" role="radiogroup" aria-label=t("Type de publication")>
                <button class:actif=move || genre.get() == Genre::Post on:click=move |_| genre.set(Genre::Post)>
                    "✎ " {t("Post")}
                </button>
                {GenreAvance::TOUS
                    .into_iter()
                    .map(|g| {
                        let droit = move || droits().into_iter().find(|d| d.genre == g);
                        let ouvert = move || droit().is_some_and(|d| d.restants() > 0);
                        let icone = match g {
                            GenreAvance::Discussion => "💬",
                            GenreAvance::Article => "📰",
                            GenreAvance::Votation => "🗳",
                        };
                        view! {
                            <button
                                class:actif=move || genre.get() == Genre::Avance(g)
                                class:verrouille=move || !ouvert()
                                title=move || droit().map(|d| explication_droit(&d)).unwrap_or_default()
                                on:click=move |_| genre.set(Genre::Avance(g))
                            >
                                {move || if ouvert() { icone } else { "🔒" }} " " {nom_genre(g)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            {move || {
                let Genre::Avance(g) = genre.get() else { return None };
                let d = droits().into_iter().find(|d| d.genre == g)?;
                Some(view! { <p class="note droit" class:bloque=d.restants() == 0>{explication_droit(&d)}</p> })
            }}
            {move || {
                avec_titre()
                    .then(|| {
                        view! {
                            <input
                                class="titre"
                                type="text"
                                maxlength=noyau::limites::TITRE_MAX_CARACTERES.to_string()
                                placeholder=t("Titre")
                                prop:value=move || titre.get()
                                on:input=move |ev| titre.set(event_target_value(&ev))
                            />
                        }
                    })
            }}
            <label class="sr" for=format!("texte-{personne}")>{t("Votre message")}</label>
            <textarea
                id=format!("texte-{personne}")
                rows=move || if genre.get() == Genre::Avance(GenreAvance::Article) { "10" } else { "4" }
                maxlength=move || limite().to_string()
                placeholder=move || match genre.get() {
                    Genre::Avance(GenreAvance::Discussion) => t("Lancez la discussion : votre question ou votre idée."),
                    Genre::Avance(GenreAvance::Article) => t("Votre article…"),
                    Genre::Avance(GenreAvance::Votation) => t("Votre question au groupe choisi"),
                    Genre::Post => t("Quoi de neuf ? Les #hashtags aident à retrouver vos posts."),
                }
                prop:value=move || texte.get()
                on:input=move |ev| texte.set(event_target_value(&ev))
            ></textarea>
            <p class="compteur" class:presque=move || { compte() + 50 > limite() }>{move || format!("{} / {}", compte(), limite())}</p>
            {move || {
                est_votation()
                    .then(|| {
                        view! {
                            <div class="options-votation">
                                {options
                                    .iter()
                                    .enumerate()
                                    .map(|(i, o)| {
                                        let o = *o;
                                        view! {
                                            <input
                                                type="text"
                                                maxlength=noyau::limites::VOTATION_OPTION_MAX_CARACTERES.to_string()
                                                placeholder=tf("Réponse possible {0}", &[&(i + 1)])
                                                prop:value=move || o.get()
                                                on:input=move |ev| o.set(event_target_value(&ev))
                                            />
                                        }
                                    })
                                    .collect_view()}
                                <label>
                                    <span>{t("Durée")}</span>
                                    <select on:change=move |ev| duree.set(event_target_value(&ev).parse().unwrap_or(7)) prop:value=move || duree.get().to_string()>
                                        {[1u64, 3, 7, 14]
                                            .into_iter()
                                            .map(|j| view! { <option value=j.to_string()>{i18n::pluriel(j as usize, "{0} jour", "{0} jours")}</option> })
                                            .collect_view()}
                                    </select>
                                </label>
                            </div>
                        }
                    })
            }}
            <label class="langue-post">
                <span>{t("Langue de la publication")}</span>
                <select
                    on:change=move |ev| {
                        if let Some(l) = Langue::depuis_code(&event_target_value(&ev)) {
                            langue_post.set(l);
                        }
                    }
                    prop:value=move || langue_post.get().code()
                >
                    {Langue::TOUTES
                        .into_iter()
                        .map(|l| view! { <option value=l.code() selected=move || langue_post.get() == l>{l.nom_natif()}</option> })
                        .collect_view()}
                </select>
            </label>
            {move || {
                media.get().map(|(avant, m)| {
                    let info = format!("{} → {} · {}×{}", taille(avant), taille(m.donnees.len()), m.largeur, m.hauteur);
                    view! {
                        <div class="apercu">
                            <img src=medias::url_directe(&m) alt=t("Aperçu") />
                            <p>{t("Allégé :")} " " {info}</p>
                            <button class="discret" on:click=move |_| media.set(None)>{t("Retirer")}</button>
                        </div>
                    }
                })
            }}
            {move || attente.get().map(|t| view! { <p class="occupe">{t}</p> })}
            <div class="choix-media" class:cache=avance>
                <button on:click=move |_| charger_exemple(false)>{t("Photo d'exemple")}</button>
                <button on:click=move |_| charger_exemple(true)>{t("GIF d'exemple")}</button>
                <label class="bouton">
                    {t("Votre image…")}
                    <input type="file" accept="image/jpeg,image/png,image/webp,image/gif" on:change=choisir_fichier />
                </label>
            </div>
            <fieldset class="audience">
                <legend>{t("Qui le voit ?")}</legend>
                <div class="grille-groupes">
                    {Groupe::TOUS
                        .iter()
                        .zip(niveaux)
                        .map(|(g, n)| {
                            view! {
                                <label>
                                    <span>{t(g.nom())}</span>
                                    <select
                                        on:change=move |ev| {
                                            let avant = cercles_choisis_hors();
                                            n.set(event_target_value(&ev).parse().unwrap_or(0));
                                            // First group chosen: relay disabled by default, must be explicitly allowed.
                                            if !avant && cercles_choisis_hors() {
                                                relayable.set(false);
                                            }
                                        }
                                        prop:value=move || n.get().to_string()
                                    >
                                        <option value="0">"—"</option>
                                        <option value="1">{t("niveau 1")}</option>
                                        <option value="2">{t("jusqu'au 2")}</option>
                                        <option value="3">{t("jusqu'au 3")}</option>
                                    </select>
                                </label>
                            }
                        })
                        .collect_view()}
                    <label>
                        <span>{t("À la ronde")}</span>
                        <select on:change=move |ev| rayon.set(event_target_value(&ev).parse().unwrap_or(0)) prop:value=move || rayon.get().to_string()>
                            <option value="0">"—"</option>
                            {RAYONS_KM.iter().map(|r| view! { <option value=r.to_string()>{format!("{r} km")}</option> }).collect_view()}
                        </select>
                    </label>
                </div>
                <label class="sujets">
                    <span>{t("Publier aussi sur un sujet (public)")}</span>
                    <input
                        type="text"
                        placeholder=t("ex. rust, jardin")
                        prop:disabled=cercles_choisis
                        prop:value=move || sujets.get()
                        on:input=move |ev| sujets.set(event_target_value(&ev))
                    />
                </label>
                {move || {
                    let s = suggestions();
                    (!s.is_empty() && !cercles_choisis())
                        .then(|| {
                            view! {
                                <div class="suggestions">
                                    {s.into_iter()
                                        .map(|h| {
                                            let h2 = h.clone();
                                            view! {
                                                <button class="discret" on:click=move |_| sujets.update(|x| { if !x.is_empty() { x.push_str(", "); } x.push_str(&h2); })>
                                                    {format!("+ #{h}")}
                                                </button>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                            }
                        })
                }}
                <p class="resume">{t("Destinataires :")} " " <strong>{move || decrire_audience(&audience())}</strong></p>
            </fieldset>
            <label class="interrupteur" class:cache=avance>
                <input type="checkbox" prop:checked=move || relayable.get() on:change=move |ev| relayable.set(event_target_checked(&ev)) />
                <span>
                    {move || match (cercles_choisis(), relayable.get()) {
                        (true, true) => t("Relais autorisé : vos proches pourront le faire circuler au-delà du groupe"),
                        (true, false) => t("Autoriser le relais (pour l'instant, il reste dans le groupe)"),
                        _ => t("Autoriser le relais"),
                    }}
                </span>
            </label>
            {move || {
                etat.suivre();
                let a = audience();
                let public = a.publie_au_quartier() || !a.sujets.is_empty();
                let sans_parrain = lire(|m| m.parrains(personne).is_empty());
                if public && sans_parrain {
                    Some(view! { <p class="etat-post">{t("Vous n'êtes pas encore parrainé·e : seuls vos contacts verront ce post. Il ne partira ni dans « Autour de moi » ni sur un sujet tant que personne ne s'est porté garant de vous.")}</p> }.into_any())
                } else if a.publie_au_quartier() {
                    Some(view! { <p class="note">{t("📍 Publié aussi dans « Autour de moi » : les voisins parrainés inscrits dans ce rayon le verront, même sans vous connaître.")}</p> }.into_any())
                } else {
                    None
                }
            }}
            <button
                class="principal large"
                disabled=move || (texte.with(|t| t.trim().is_empty()) && media.with(|m| m.is_none())) || attente.get().is_some()
                on:click=publier
            >
                {move || match genre.get() {
                    Genre::Post => t("Publier"),
                    Genre::Avance(GenreAvance::Discussion) => t("Ouvrir la discussion"),
                    Genre::Avance(GenreAvance::Article) => t("Publier l'article"),
                    Genre::Avance(GenreAvance::Votation) => t("Lancer la votation"),
                }}
            </button>
        </div>
    }
}

/// "2 left this week" or "Unlocked at the Linden tier: 35 points to go".
fn explication_droit(d: &DroitAvance) -> String {
    if d.quota == 0 {
        tf(
            "Débloqué au palier « {0} » : encore {1} points. On peut plus quand on fait bien.",
            &[&nom_palier(d.palier_requis), &d.points_manquants],
        )
    } else if d.restants() == 0 {
        tf("Quota atteint : {0} par semaine à votre palier.", &[&d.quota])
    } else {
        tf(
            "Encore {0} sur {1} cette semaine. À utiliser avec réflexion.",
            &[&d.restants(), &d.quota],
        )
    }
}

fn groupe_depuis(code: &str) -> Option<Groupe> {
    Groupe::TOUS.iter().copied().find(|g| g.nom() == code)
}

#[component]
fn Contacts(
    personne: usize,
    onglet: RwSignal<Onglet>,
    page: RwSignal<Option<usize>>,
    discussion: RwSignal<Option<usize>>,
) -> impl IntoView {
    let etat = expect_context::<Etat>();
    // Filter: "tous", "recents", "a_classer", "g:<group>" or "#<hashtag>"; newest first or by name.
    let filtre = RwSignal::new(String::from("tous"));
    let tri_recent = RwSignal::new(false);
    let edition_tags: RwSignal<Option<(usize, String)>> = RwSignal::new(None);
    let sans_reseau = RwSignal::new(false);
    view! {
        <div class="contacts">
            {move || {
                etat.suivre();
                let tags_connus = lire(|m| m.etiquettes_utilisees(personne));
                let (contacts, a_rencontrer, propositions, moi) = lire(|m| {
                    let contacts = m.contacts(personne);
                    let a_rencontrer: Vec<(usize, String)> = (0..NOMBRE)
                        .filter(|&p| p != personne && !m.personnes[p].debranchee && !contacts.iter().any(|c| c.personne == Some(p) && c.en_vrai))
                        .map(|p| (p, m.personnes[p].prenom.clone()))
                        .collect();
                    let propositions: Vec<(usize, String)> = m.propositions_pour(personne).into_iter().map(|p| (p, m.personnes[p].nom.clone())).collect();
                    (contacts, a_rencontrer, propositions, m.personnes[personne].nom.clone())
                });
                view! {
                    {(!propositions.is_empty()).then(|| view! {
                        <h3>{t("Propositions de contact")}</h3>
                        {propositions.into_iter().map(|(p, nom)| view! {
                            <div class="proposition">
                                <p>{tf("{0} vous a croisé·e sur un sujet et propose de faire connaissance.", &[&nom])}</p>
                                <button class="principal" on:click=move |_| { etat.agir(move |m| m.repondre_proposition(personne, p, true)); }>{t("Accepter")}</button>
                                <button class="discret" on:click=move |_| { etat.agir(move |m| m.repondre_proposition(personne, p, false)); }>{t("Décliner")}</button>
                            </div>
                        }).collect_view()}
                    })}
                    <h3>{tf("Contacts ({0})", &[&contacts.len()])}</h3>
                    {contacts.is_empty().then(|| view! { <p class="note">{t("On n'ajoute que des gens rencontrés en vrai, ou acceptés depuis un sujet.")}</p> })}
                    {
                        let recents = contacts.iter().filter(|c| c.recent).count();
                        let a_classer = contacts.iter().filter(|c| c.a_classer).count();
                        let mut puces: Vec<(String, String)> = vec![("tous".into(), t("Tous").into())];
                        if recents > 0 { puces.push(("recents".into(), tf("Récents ({0})", &[&recents]))); }
                        if a_classer > 0 { puces.push(("a_classer".into(), tf("À classer ({0})", &[&a_classer]))); }
                        for g in Groupe::TOUS { puces.push((format!("g:{}", g.nom()), t(g.nom()).into())); }
                        for e in &tags_connus { puces.push((format!("#{e}"), format!("#{e}"))); }
                        view! {
                            <div class="filtres-contacts">
                                {puces.into_iter().map(|(valeur, libelle)| {
                                    let v = valeur.clone();
                                    view! { <button class="puce" class:active=move || filtre.get() == valeur on:click=move |_| filtre.set(v.clone())>{libelle}</button> }
                                }).collect_view()}
                                <button class="puce discret" on:click=move |_| tri_recent.update(|r| *r = !*r)>
                                    {move || if tri_recent.get() { t("Trier par nom") } else { t("Les plus récents d'abord") }}
                                </button>
                            </div>
                        }
                    }
                    <ul>
                        {{
                            let f = filtre.get();
                            let mut contacts: Vec<_> = contacts.into_iter().filter(|c| match f.as_str() {
                                "recents" => c.recent,
                                "a_classer" => c.a_classer,
                                g if g.starts_with("g:") => c.groupe.map(|x| x.nom()) == Some(&g[2..]),
                                e if e.starts_with('#') => c.etiquettes.iter().any(|x| *x == e[1..]),
                                _ => true,
                            }).collect();
                            if tri_recent.get() || f == "recents" {
                                contacts.sort_by(|a, b| b.ajoute_le.cmp(&a.ajoute_le));
                            }
                            contacts
                        }
                            .into_iter()
                            .map(|c| {
                                let cible = c.personne;
                                let prenoms: Vec<String> = c.parrains.iter().map(|n| prenom_de(n)).collect();
                                let parrains = if prenoms.is_empty() { t("pas encore parrainé·e").to_string() } else { tf("parrainé·e par {0}", &[&prenoms.join(", ")]) };
                                let distance = c.distance_km.map(|d| format!(" · {:.0} km", d)).unwrap_or_default();
                                let deja_garant = c.parrains.iter().any(|p| *p == moi);
                                let (masque, restreint, en_vrai, groupe, niveau) = (c.masque, c.restreint, c.en_vrai, c.groupe, c.niveau);
                                let (tags, etiquetable) = (c.etiquettes.clone(), c.etiquetable);
                                let rencontre_le = c.rencontre_le.map(|ms| tf("rencontre signée le {0}", &[&date_lisible(ms)]));
                                let etiquettes = [
                                    c.en_attente.then_some(t("rencontre en attente de sa signature")),
                                    c.a_confirmer.then_some(t("rencontré·e avant 0.7 : rencontre à confirmer")),
                                    (!en_vrai && !c.a_confirmer && !c.en_attente).then_some(t("connu·e en ligne")),
                                    c.en_pause.then_some(t("profil en pause")),
                                    masque.then_some(t("masqué·e")),
                                    restreint.then_some(t("restreint·e")),
                                    c.a_classer.then_some(t("à classer")),
                                ]
                                .into_iter()
                                .flatten()
                                .collect::<Vec<_>>()
                                .join(" · ");
                                view! {
                                    <li>
                                        <span class="point" style=format!("background:{}", cible.map(couleur).unwrap_or("#888"))></span>
                                        <div>
                                            <strong>{c.nom.clone()}</strong>
                                            <small>{format!("{}{distance} · {parrains}", c.ville)}</small>
                                            {rencontre_le.map(|r| view! { <small>{r}</small> })}

                                            {(!etiquettes.is_empty()).then(|| view! { <small class="protege">{etiquettes}</small> })}
                                            {(!tags.is_empty()).then(|| view! {
                                                <small class="tags">
                                                    {tags.iter().map(|e| {
                                                        let v = format!("#{e}");
                                                        view! { <button class="lien-bouton" on:click=move |_| filtre.set(v.clone())>{format!("#{e}")}</button> }
                                                    }).collect_view()}
                                                </small>
                                            })}
                                            {cible.filter(|_| etiquetable).map(|cible| {
                                                let initial = tags.iter().map(|e| format!("#{e}")).collect::<Vec<_>>().join(" ");
                                                view! {
                                                    {move || match edition_tags.get() {
                                                        Some((qui, texte)) if qui == cible => view! {
                                                            <div class="edition-tags">
                                                                <input
                                                                    placeholder="#plombier #chorale"
                                                                    aria-label=t("Hashtags…")
                                                                    prop:value=texte
                                                                    on:input=move |ev| edition_tags.set(Some((cible, event_target_value(&ev))))
                                                                />
                                                                <button class="principal" on:click=move |_| {
                                                                    let texte = edition_tags.get().map(|(_, x)| x).unwrap_or_default();
                                                                    let liste: Vec<String> = texte.split([' ', ',', ';']).filter(|x| !x.trim().is_empty()).map(String::from).collect();
                                                                    if etat.agir(move |m| m.definir_etiquettes(personne, cible, &liste)).is_some() {
                                                                        edition_tags.set(None);
                                                                    }
                                                                }>{t("Enregistrer")}</button>
                                                                <small class="note">{t("Pour retrouver ce contact plus tard (#plombier, #chorale…). Ils restent sur votre téléphone : personne ne les voit, pas même la personne.")}</small>
                                                            </div>
                                                        }.into_any(),
                                                        _ => {
                                                            let initial = initial.clone();
                                                            view! { <button class="lien-bouton" on:click=move |_| edition_tags.set(Some((cible, initial.clone())))>{t("Hashtags…")}</button> }.into_any()
                                                        }
                                                    }}
                                                }
                                            })}
                                        </div>
                                        {cible.map(|cible| {
                                            view! {
                                                <div class="classement">
                                                    <select
                                                        aria-label=t("Groupe")
                                                        prop:value=groupe.map(|g| g.nom()).unwrap_or("").to_string()
                                                        on:change=move |ev| {
                                                            let g = groupe_depuis(&event_target_value(&ev));
                                                            etat.agir_et_propager(move |m| m.classer(personne, cible, g, niveau));
                                                        }
                                                    >
                                                        <option value="">{t("Sans groupe")}</option>
                                                        {Groupe::TOUS.iter().map(|g| view! { <option value=g.nom()>{t(g.nom())}</option> }).collect_view()}
                                                    </select>
                                                    <select
                                                        aria-label=t("Niveau")
                                                        prop:value=niveau.to_string()
                                                        on:change=move |ev| {
                                                            let n: u8 = event_target_value(&ev).parse().unwrap_or(3);
                                                            etat.agir_et_propager(move |m| m.classer(personne, cible, groupe, n));
                                                        }
                                                    >
                                                        <option value="1">{t("Niveau 1 · proche")}</option>
                                                        <option value="2">{t("Niveau 2")}</option>
                                                        <option value="3">{t("Niveau 3 · éloigné")}</option>
                                                    </select>
                                                </div>
                                                <div class="mini-actions">
                                                    <button on:click=move |_| { page.set(Some(cible)); onglet.set(Onglet::Rue); }>{t("Sa vitrine")}</button>
                                                    <button on:click=move |_| { discussion.set(Some(cible)); etat.agir(move |m| { m.marquer_lu(personne, cible); Ok(()) }); onglet.set(Onglet::Messages); }>{t("Écrire")}</button>
                                                    {(en_vrai && !deja_garant).then(|| view! {
                                                        <button title=t("Se porter garant de cette personne") on:click=move |_| { etat.agir(move |m| m.parrainer(personne, cible)); }>{t("Parrainer")}</button>
                                                    })}
                                                    <button
                                                        class="discret"
                                                        title=t("Restreindre : plus rien ne lui est envoyé, et ce qu'il ou elle a déjà disparaît")
                                                        on:click=move |_| { etat.agir_et_propager(move |m| m.restreindre(personne, cible, !restreint)); }
                                                    >
                                                        {if restreint { t("Ne plus restreindre") } else { t("Restreindre") }}
                                                    </button>
                                                    {masque.then(|| view! {
                                                        <button class="discret" on:click=move |_| { etat.agir_et_propager(move |m| m.masquer(personne, cible, false)); }>{t("Démasquer")}</button>
                                                    })}
                                                </div>
                                            }
                                        })}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                    {(!a_rencontrer.is_empty()).then(|| view! {
                        <h3>{t("Rencontrer en vrai")}</h3>
                        <p class="note">{t("En face à face : l'un montre son QR code, l'autre le scanne, les deux écrans affichent les mêmes 4 chiffres, puis la rencontre est signée par les deux.")}</p>
                        <label class="note">
                            <input type="checkbox" prop:checked=move || sans_reseau.get() on:change=move |ev| sans_reseau.set(event_target_checked(&ev)) />
                            " " {t("Sans réseau (deux scans)")}
                        </label>
                        <div class="rencontres">
                            {a_rencontrer
                                .into_iter()
                                .map(|(p, n)| view! {
                                    <button style=format!("--perso:{}", couleur(p)) on:click=move |_| {
                                        // The person met shows the code, the current person scans it.
                                        if sans_reseau.get_untracked() {
                                            if let Some(code) = etat.agir(move |m| m.rencontrer_sans_reseau(p, personne)) {
                                                etat.informer(tf("Sans réseau, deux scans : les deux écrans affichent {0}. L'autre signature arrive à la prochaine synchronisation.", &[&code]), false);
                                            }
                                        } else if let Some(code) = etat.agir_et_propager(move |m| m.rencontrer(p, personne)) {
                                            etat.informer(tf("Les deux écrans affichent {0} : rencontre signée par les deux.", &[&code]), false);
                                        }
                                    }>
                                        {tf("Rencontrer {0}", &[&n])}
                                    </button>
                                })
                                .collect_view()}
                        </div>
                    })}
                }
            }}
        </div>
    }
}

#[component]
fn Profil(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let nouveau_sujet = RwSignal::new(String::new());
    let nom_groupe = RwSignal::new(String::new());
    let tags_groupe = RwSignal::new(String::new());
    let propositions_vote = RwSignal::new(t("Reformule sans viser personne").to_string());
    let vu_par = move || {
        etat.suivre();
        lire(|m| m.vu_par(personne))
    };
    let phrase = RwSignal::new(String::new());
    let scan = RwSignal::new(false);
    let fichier: RwSignal<Option<String>> = RwSignal::new(None);
    view! {
        <div class="profil">
            {move || {
                etat.suivre();
                let (score, sauvegarde) = lire(|m| (m.score(personne), m.sauvegarde_de(personne)));
                let (lies, code_ordi) = lire(|m| (m.appareils_lies(personne), m.code_ordinateur()));
                let (pause, parrains, a_juger, mes_signalements, decisions, sujets, groupes) = lire(|m| {
                    (
                        m.en_pause(personne),
                        m.parrains(personne),
                        m.dossiers_a_juger(personne),
                        m.mes_signalements(personne),
                        m.decisions_sur(personne),
                        m.sujets_suivis(personne),
                        m.groupes_interets(personne),
                    )
                });
                view! {
                    <div class="interrupteur-general" class:pause=pause>
                        <div>
                            <strong>{if pause { t("Profil en pause") } else { t("Profil actif") }}</strong>
                            <small>{if pause { t("Personne ne voit vos posts ni votre profil.") } else { t("Un geste suffit pour tout masquer, et tout revient ensuite.") }}</small>
                        </div>
                        <button
                            role="switch"
                            aria-checked=(!pause).to_string()
                            class="bascule"
                            on:click=move |_| { etat.agir_et_propager(move |m| m.mettre_en_pause(personne, !pause)); }
                        >
                            <span></span>
                        </button>
                    </div>

                    <div class="score" class:bloque=score.bloque_jours.is_some() class:negatif={score.points < 0}>
                        <div class="score-tete">
                            <strong>{tf("{0} points", &[&score.points])}</strong>
                            <span class="palier">{t_dyn(&score.palier)}</span>
                        </div>
                        <small>{tf(
                            "Vitrine : {0} / {1} places · l'activité rapporte au plus 10 points par jour",
                            &[&score.en_vitrine, &score.capacite_vitrine],
                        )}</small>
                        {score.bloque_jours.map(|j| view! {
                            <p class="etat-post">{tf("Compte bloqué encore {0} : ni publication, ni relais, ni message.", &[&i18n::pluriel(j as usize, "{0} jour", "{0} jours")])}</p>
                        })}
                        {(!score.sanctions.is_empty()).then(|| view! {
                            <ul class="sanctions">
                                {score.sanctions.iter().map(|(motif, pts)| view! { <li>{format!("{pts} · {}", t_dyn(motif))}</li> }).collect_view()}
                            </ul>
                        })}
                    </div>

                    <h3>{t("Mes parrains")}</h3>
                    <p class="note">
                        {if parrains.is_empty() { t("Personne ne s'est encore porté garant de vous.").to_string() } else { parrains.iter().map(|p| prenom_de(p)).collect::<Vec<_>>().join(", ") }}
                    </p>

                    <h3>{t("Comme vous voient vos contacts")}</h3>
                    <p class="note">{t("Chacun calcule votre palier lui-même, à partir des rencontres et parrainages signés qu'il peut vérifier : c'est ce palier qui décide s'il accepte vos discussions, articles et votations.")}</p>
                    <ul class="vu-par">
                        {vu_par()
                            .into_iter()
                            .map(|(nom, palier, points)| view! {
                                <li>{tf("{0} : {1} ({2} points)", &[&prenom_de(&nom), &t_dyn(palier.nom()), &points])}</li>
                            })
                            .collect_view()}
                    </ul>

                    <h3>{t("Juré·e : dossiers à juger")}</h3>
                    {a_juger.is_empty().then(|| view! { <p class="note">{t("Aucun dossier. Un jour, vous serez peut-être tiré·e au sort pour juger le post de quelqu'un que vous ne connaissez pas directement.")}</p> })}
                    {a_juger
                        .into_iter()
                        .map(|d| {
                            let n = d.id;
                            view! {
                                <div class="dossier">
                                    <p><strong>{avec_de("Post {0} :", &d.auteur)}</strong> " « " {d.texte.clone()} " »"</p>
                                    <small>{tf("Motif : {0} · jury de {1} personnes", &[&t_dyn(d.motif.nom()), &d.taille])}</small>
                                    {(!d.precision.is_empty()).then(|| view! { <small>" « " {d.precision.clone()} " »"</small> })}
                                    <p class="note">{t("Signalé par quelqu'un qui a reçu ce post : son nom ne vous est jamais montré.")}</p>
                                    {match d.mon_choix.clone() {
                                        None => view! {
                                            <div class="votes">
                                                <button on:click=move |_| { etat.agir_et_propager(move |m| m.juger(personne, &n, Choix::Maintenir)); }>{t("Maintenir")}</button>
                                                <button on:click=move |_| { etat.agir_et_propager(move |m| m.juger(personne, &n, Choix::Retirer)); }>{t("Retirer")}</button>
                                                <input type="text" prop:value=move || propositions_vote.get() on:input=move |ev| propositions_vote.set(event_target_value(&ev)) />
                                                <button on:click=move |_| {
                                                    let p = propositions_vote.get_untracked();
                                                    etat.agir_et_propager(move |m| m.juger(personne, &n, Choix::Modifier(p)));
                                                }>{t("Demander une modification")}</button>
                                            </div>
                                        }
                                        .into_any(),
                                        Some(c) => view! { <p class="etat-dossier">{tf("Votre verdict : {0}", &[&libelle_choix(&c)])}</p> }.into_any(),
                                    }}
                                </div>
                            }
                        })
                        .collect_view()}

                    {(!mes_signalements.is_empty()).then(|| view! {
                        <h3>{t("Mes signalements")}</h3>
                        {mes_signalements.into_iter().map(|d| {
                            let etat_texte = match (&d.issue, d.non_juge) {
                                (Some(c), _) => tf("Décision du jury : {0}", &[&libelle_choix(c)]),
                                (None, true) => t("Clos sans majorité en 7 jours : non jugé").to_string(),
                                (None, false) => tf("Jury de {0} personnes · {1} verdicts reçus", &[&d.taille, &d.verdicts]),
                            };
                            view! {
                                <div class="dossier">
                                    <p><strong>{avec_de("Post {0} :", &d.auteur)}</strong> " « " {d.texte.clone()} " »"</p>
                                    <p class="etat-dossier">{etat_texte}</p>
                                </div>
                            }
                        }).collect_view()}
                    })}

                    {(!decisions.is_empty()).then(|| view! {
                        <h3>{t("Décisions sur mes posts")}</h3>
                        {decisions.into_iter().map(|d| view! {
                            <div class="dossier">
                                <p>"« " {d.texte.clone()} " »"</p>
                                <p class="etat-dossier">
                                    {if d.contestee { t("Contestée : sans effet").to_string() } else { libelle_choix(&d.issue) }}
                                    " · "
                                    {tf("jury de {0} personnes", &[&d.jures])}
                                </p>
                            </div>
                        }).collect_view()}
                    })}

                    <h3>{t("Sujets suivis")}</h3>
                    <p class="note">{t("Les posts publiés sur ces sujets vous arrivent, même de gens que vous ne connaissez pas (tous parrainés).")}</p>
                    <div class="puces">
                        {sujets
                            .into_iter()
                            .map(|s| {
                                let s2 = s.clone();
                                view! {
                                    <button class="puce-sujet" title=t("Ne plus suivre") on:click=move |_| {
                                        let s = s2.clone();
                                        etat.agir_et_propager(move |m| m.suivre(personne, &s, false));
                                    }>{format!("#{s} ×")}</button>
                                }
                            })
                            .collect_view()}
                    </div>
                    <form class="ligne" on:submit=move |ev| {
                        ev.prevent_default();
                        let s = nouveau_sujet.get_untracked();
                        if etat.agir_et_propager(move |m| m.suivre(personne, &s, true)).is_some() {
                            nouveau_sujet.set(String::new());
                        }
                    }>
                        <input type="text" placeholder=t("ex. rust, céramique") prop:value=move || nouveau_sujet.get() on:input=move |ev| nouveau_sujet.set(event_target_value(&ev)) />
                        <button type="submit">{t("Suivre")}</button>
                    </form>

                    <h3>{t("Groupes d'intérêts")}</h3>
                    <p class="note">{t("Regroupez des hashtags pour filtrer votre fil (ex. Jardin : potager, compost).")}</p>
                    <ul class="groupes">
                        {groupes
                            .into_iter()
                            .map(|(nom, tags)| {
                                let n2 = nom.clone();
                                view! {
                                    <li>
                                        <strong>{nom.clone()}</strong>
                                        <small>{tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ")}</small>
                                        <button class="discret" on:click=move |_| {
                                            let n = n2.clone();
                                            etat.agir(move |m| m.definir_groupe_interets(personne, &n, &[]));
                                        }>{t("Supprimer")}</button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                    <form class="ligne" on:submit=move |ev| {
                        ev.prevent_default();
                        let nom = nom_groupe.get_untracked();
                        let tags: Vec<String> = tags_groupe.get_untracked().split([',', ' ']).map(noyau::normaliser_sujet).filter(|t| !t.is_empty()).collect();
                        if nom.trim().is_empty() || tags.is_empty() {
                            etat.informer(t("Donnez un nom et au moins un hashtag"), true);
                            return;
                        }
                        if etat.agir(move |m| m.definir_groupe_interets(personne, nom.trim(), &tags)).is_some() {
                            nom_groupe.set(String::new());
                            tags_groupe.set(String::new());
                        }
                    }>
                        <input type="text" placeholder=t("Nom") prop:value=move || nom_groupe.get() on:input=move |ev| nom_groupe.set(event_target_value(&ev)) />
                        <input type="text" placeholder=t("hashtags") prop:value=move || tags_groupe.get() on:input=move |ev| tags_groupe.set(event_target_value(&ev)) />
                        <button type="submit">{t("Créer")}</button>
                    </form>

                    <h3>{t("Ordinateurs liés")}</h3>
                    <p class="note">{t("Utiliser l'appli depuis le navigateur d'un ordinateur. Vos données restent ici ; ce téléphone doit rester en ligne.")}</p>
                    <ul class="lies">
                        {lies
                            .into_iter()
                            .map(|a| {
                                let cle = a.cle_session;
                                let droits = if a.droits == noyau::Droits::Lecture { t("lecture seule") } else { t("accès complet") };
                                view! {
                                    <li>
                                        <div>
                                            <strong>{a.nom_appareil.clone()}</strong>
                                            <small>{tf("{0} · actif {1}", &[&droits, &il_y_a(lire(|m| m.heure()), a.derniere_activite)])}</small>
                                        </div>
                                        <button class="discret" on:click=move |_| { etat.agir(move |m| m.delier(personne, &cle)); }>{t("Délier")}</button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                    {move || {
                        if !scan.get() {
                            return view! {
                                <button on:click=move |_| {
                                    if lire(|m| m.ordinateur_lie_a().is_none()) {
                                        scan.set(true)
                                    } else {
                                        etat.informer(t("L'ordinateur de la démo est déjà lié : fermez d'abord son onglet."), true)
                                    }
                                }>{t("Scanner le code d'un ordinateur")}</button>
                            }
                            .into_any();
                        }
                        view! {
                            <div class="scan">
                                <p>{t("Code scanné. Vérifiez que l'ordinateur affiche les mêmes chiffres :")}</p>
                                <p class="empreinte">{code_ordi.1.clone()}</p>
                                <div class="votes">
                                    <button class="principal" on:click=move |_| { if etat.agir(move |m| m.lier_ordinateur(personne, noyau::Droits::Complet)).is_some() { scan.set(false); } }>{t("Lier, accès complet")}</button>
                                    <button on:click=move |_| { if etat.agir(move |m| m.lier_ordinateur(personne, noyau::Droits::Lecture)).is_some() { scan.set(false); } }>{t("Lecture seule")}</button>
                                    <button class="discret" on:click=move |_| scan.set(false)>{t("Annuler")}</button>
                                </div>
                            </div>
                        }
                        .into_any()
                    }}

                    <h3>{t("Sauvegarde")}</h3>
                    <p class="note">
                        {match sauvegarde {
                            Some(h) => tf("Dernière sauvegarde : {0}. Identité, contacts, vitrine et messages, chiffrés par votre phrase. Vous en êtes responsable.", &[&date_lisible(h)]),
                            None => t("Aucune sauvegarde. Sans elle (ni nœud perso), perdre son téléphone fait perdre ses contacts.").to_string(),
                        }}
                    </p>
                    <form class="ligne" on:submit=move |ev| {
                        ev.prevent_default();
                        let ph = phrase.get_untracked();
                        if let Some(octets) = etat.agir(move |m| m.sauvegarder(personne, &ph)) {
                            fichier.set(Some(format!("data:application/octet-stream;base64,{}", medias::base64(&octets))));
                            etat.informer(t("Sauvegarde chiffrée enregistrée sur la clé USB (simulée)."), false);
                        }
                    }>
                        <input type="password" placeholder=t("Phrase secrète (16 caractères et 3 mots ou plus)") aria-label=t("Phrase secrète") autocomplete="off" prop:value=move || phrase.get() on:input=move |ev| phrase.set(event_target_value(&ev)) />
                        <button type="submit">{t("Sauvegarder")}</button>
                    </form>
                    {move || fichier.get().map(|url| view! {
                        <a class="bouton" href=url download=format!("tilo-{}.sauvegarde", prenom_de(&lire(|m| m.personnes[personne].prenom.clone())).to_lowercase())>{t("Télécharger le fichier chiffré")}</a>
                    })}
                    {sauvegarde.is_some().then(|| view! {
                        <button class="discret" on:click=move |_| {
                            let ph = phrase.get_untracked();
                            if etat.agir(move |m| m.restaurer(personne, &ph)).is_some() {
                                etat.informer(t("Nouveau téléphone restauré depuis la sauvegarde."), false);
                            }
                        }>{t("J'ai perdu mon téléphone : restaurer (même phrase)")}</button>
                    })}

                    <button class="danger" on:click=move |_| { etat.agir(move |m| m.debrancher(personne)); }>{t("Débrancher mon compte, définitivement")}</button>
                }
            }}
        </div>
    }
}

fn libelle_choix(choix: &Choix) -> String {
    match choix {
        Choix::Maintenir => t("Jugé acceptable").into(),
        Choix::Retirer => t("Retiré par un jury").into(),
        Choix::Modifier(p) => tf("Modification demandée : « {0} »", &[p]),
    }
}

fn texte_issue(issue: &IssueSignalement) -> String {
    match issue {
        IssueSignalement::JuryConvoque { taille } => tf(
            "Signalé : un jury de {0} personnes est convoqué par courrier scellé. Le post disparaît pour vous ; la décision arrivera en quelques heures.",
            &[taille],
        ),
        IssueSignalement::PasDeJury => t("Signalé : trop peu de personnes indépendantes autour de l'auteur pour former un jury. Le post disparaît pour vous seul·e, personne n'est sanctionné.").into(),
        IssueSignalement::DejaEnCours => t("Déjà signalé : le post reste masqué pour vous.").into(),
        IssueSignalement::DejaJuge(_) => t("Déjà jugé : il n'est pas rejugé, mais il disparaît pour vous.").into(),
    }
}

// --- Infrastructure and log ---

#[component]
fn Infrastructure() -> impl IntoView {
    let etat = expect_context::<Etat>();
    view! {
        <section class="infra" aria-label=t("Nœud perso et relais")>
            {move || {
                etat.suivre();
                lire(|m| {
                    let noeud = &m.appareils[NOEUD_ALICE];
                    let relais = &m.appareils[RELAIS];
                    let (np, npoids) = m.stockage(NOEUD_ALICE);
                    let hebergements = m.hebergements();
                    let noeud_etat = if noeud.hors_service { t("éteint") } else if noeud.en_ligne { t("en ligne") } else { t("débranché") };
                    view! {
                        <div class="boitier">
                            <h3>{t("Nœud perso d'Alice")}</h3>
                            <p class="note">{t("Un Raspberry Pi à la maison (3 à 5 W), copie fidèle du téléphone d'Alice. Il sert ses posts quand son téléphone dort.")}</p>
                            <p><strong>{noeud_etat}</strong> {format!(" · {} · {}", i18n::pluriel(np, "{0} post", "{0} posts"), taille(npoids))}</p>
                            <button disabled=noeud.hors_service on:click=move |_| { etat.agir(|m| { m.basculer_en_ligne(NOEUD_ALICE); Ok(()) }); }>
                                {if noeud.en_ligne { t("Débrancher le nœud") } else { t("Rebrancher le nœud") }}
                            </button>
                        </div>
                        <div class="boitier">
                            <h3>{t("Relais communautaire")}</h3>
                            <p class="note">{t("Tenu par une association. Il offre 7 jours de persistance aux nouveaux membres, puis efface tout. Dans la vraie appli, il ne garde que du chiffré.")}</p>
                            {if hebergements.is_empty() {
                                view! { <p>{t("Aucun hébergement en cours.")}</p> }.into_any()
                            } else {
                                hebergements.into_iter().map(|(qui, reste)| view! { <p>{tf("Héberge {0} encore {1}", &[&qui, &duree_lisible(reste)])}</p> }).collect_view().into_any()
                            }}
                            <button on:click=move |_| { etat.agir(|m| { m.basculer_en_ligne(RELAIS); Ok(()) }); }>
                                {if relais.en_ligne { t("Couper le relais") } else { t("Rallumer le relais") }}
                            </button>
                        </div>
                    }
                })
            }}
        </section>
    }
}

#[component]
fn Journal() -> impl IntoView {
    let etat = expect_context::<Etat>();
    view! {
        <section class="journal" aria-label=t("Journal des événements")>
            <h3>{t("Ce qui se passe")}</h3>
            <ol aria-live="polite">
                {move || {
                    etat.suivre();
                    lire(|m| {
                        m.journal
                            .iter()
                            .rev()
                            .take(60)
                            .map(|e| {
                                let classe = match e.genre {
                                    GenreEvenement::Rencontre => "rencontre",
                                    GenreEvenement::Publication => "publication",
                                    GenreEvenement::Reception => "reception",
                                    GenreEvenement::Appareil => "appareil",
                                    GenreEvenement::Expiration => "expiration",
                                    GenreEvenement::Protection => "protection",
                                    GenreEvenement::Moderation => "moderation",
                                    GenreEvenement::Sujet => "sujet",
                                    GenreEvenement::Message => "message",
                                    GenreEvenement::Information => "information",
                                };
                                view! {
                                    <li class=classe>
                                        <time>{date_lisible(e.heure)}</time>
                                        <span>{e.texte.clone()}</span>
                                    </li>
                                }
                            })
                            .collect_view()
                    })
                }}
            </ol>
        </section>
    }
}

#[component]
fn Bandeau() -> impl IntoView {
    let etat = expect_context::<Etat>();
    view! {
        {move || etat.message.get().map(|(texte, erreur)| view! { <div class="bandeau" class:erreur=erreur role="status">{texte}</div> })}
    }
}
