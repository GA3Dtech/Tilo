//! Tilo points in the street (`docs/design/points-tilo.md`, `docs/ADOPTION.md` §9): shop
//! windows under the arches, market stalls, notices on the fountain, a question under the
//! linden, a book box. A simulated camera scans the posters around the person and shows the
//! signer card first; a small form prints a point (QR, three-word fingerprint, promises).
//! Scanners can answer a point (contact the seller, "I saw it", vote on a question): that opens
//! a passage contact, always labelled as a stranger, limited, expiring after 30 days.

use leptos::prelude::*;
use noyau::points::{BrouillonPoint, FormatQr, GenreLieu, GenrePoint, IdPoint, MotifRetrait, QuoiRecherche};
use noyau::{CarteSignataire, Langue, LienSignataire, TypePoint};
use simulation::VuePoint;

use crate::i18n::{langue, t, t_dyn, tf};
use crate::{date_lisible, lire, Etat};

/// Where a point stands in the arcaded street, its icon and its place's name.
fn element_rue(genre: &GenrePoint) -> (&'static str, &'static str, &'static str) {
    match genre {
        GenrePoint::Vitrine { .. } => ("vitrine-arche", "🏪", "Vitrine sous les arcades"),
        GenrePoint::Annonce { pret: true, .. } => ("etal", "🧰", "Étal : objet à prêter"),
        GenrePoint::Annonce { .. } => ("etal", "⛺", "Étal du marché"),
        GenrePoint::Recherche { .. } => ("fontaine", "⛲", "Avis sur la fontaine"),
        GenrePoint::Question { .. } => ("tilleul", "🌳", "Question sous le tilleul"),
        GenrePoint::Article { .. } => ("cave", "📜", "Soupirail de la cave"),
        GenrePoint::Lieu { lieu, .. } => match lieu {
            GenreLieu::BoiteALivres => ("lieu", "📚", "Boîte à livres"),
            GenreLieu::Pilier => ("lieu", "🪧", "Pilier public"),
            GenreLieu::Evenement => ("lieu", "🏮", "Lampions de la fête"),
            GenreLieu::Sentier | GenreLieu::Cabane => ("lieu", "🥾", "Poteau de randonnée"),
            GenreLieu::Immeuble => ("lieu", "🚪", "Porte d'immeuble"),
            GenreLieu::Club | GenreLieu::Autre => ("lieu", "📍", "Lieu"),
        },
    }
}

fn nom_type(t_: TypePoint) -> &'static str {
    match t_ {
        TypePoint::Annonce => "Annonce",
        TypePoint::Recherche => "Perdu / trouvé",
        TypePoint::Vitrine => "Vitrine",
        TypePoint::Lieu => "Lieu",
        TypePoint::Question => "Question",
        TypePoint::Article => "Article",
    }
}

fn lien(carte: &CarteSignataire) -> String {
    match &carte.lien {
        LienSignataire::Moi => t("Vous").into(),
        LienSignataire::Contact => t("Un de vos contacts").into(),
        LienSignataire::VerifieVia(d) => tf("Vérifié via {0}", &[d]),
        LienSignataire::ConnuVia(n) => tf("Connu·e via {0}", &[n]),
        LienSignataire::ParraineParConnu(n) => tf("Parrainé·e par {0}, que vous connaissez", &[n]),
        LienSignataire::Inconnu => t("Personne que vous connaissez ne s'en porte garant").into(),
    }
}

fn etat_point(v: &VuePoint, maintenant: u64) -> String {
    match v.retrait {
        Some(MotifRetrait::Vendu) => t("Vendu").into(),
        Some(MotifRetrait::Trouve) => t("Retrouvé").into(),
        Some(MotifRetrait::Retire) => t("Retiré").into(),
        None if v.expire_le <= maintenant => tf("Expiré le {0}", &[&date_lisible(v.expire_le)]),
        None => tf("Expire le {0}", &[&date_lisible(v.expire_le)]),
    }
}

/// The QR code of a text, as an SVG drawing (dark modules on white, with a quiet zone).
pub fn qr_svg(texte: &str) -> String {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(texte.as_bytes(), qrcode::EcLevel::M) else {
        return String::new();
    };
    let n = code.width();
    let mut chemin = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            chemin.push_str(&format!("M{} {}h1v1h-1z", i % n + 2, i / n + 2));
        }
    }
    let cote = n + 4;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {cote} {cote}" shape-rendering="crispEdges"><rect width="{cote}" height="{cote}" fill="#fff"/><path d="{chemin}" fill="#1e3b17"/></svg>"##
    )
}

/// The signer card: always shown before anything else (anti fake sticker).
fn vue_carte(carte: CarteSignataire, langue_point: Langue) -> impl IntoView {
    let mots = carte.mots(langue()).join(" · ");
    let mots_point = carte.mots(langue_point).join(" · ");
    let parrains = (!carte.parrains.is_empty() && !matches!(carte.lien, LienSignataire::ParraineParConnu(_)))
        .then(|| tf("Parrainé·e par {0}", &[&carte.parrains.join(", ")]));
    view! {
        <div class="carte-signataire" class:alerte=carte.alerte_autocollant.is_some() class:prudence=carte.avertissement()>
            <small>{t("Signé par")}</small>
            <strong class="signataire">{carte.nom.clone()}</strong>
            <p class="empreinte-mots" title=t("Empreinte : trois mots tirés de la clé, imprimés sous chaque QR")>{mots.clone()}</p>
            {(mots_point != mots).then(|| view! { <p class="note">{tf("Sur l'affiche : {0}", &[&mots_point])}</p> })}
            <p>{lien(&carte)}</p>
            {parrains.map(|p| view! { <p class="note">{p}</p> })}
            {carte.alerte_autocollant.as_ref().map(|a| view! {
                <p class="bandeau-alerte">{tf("Attention : la dernière fois, ce lieu était signé par {0}. Autocollant collé par-dessus ?", &[&a.nom])}</p>
            })}
            {carte.compte_recent.then(|| view! { <p class="bandeau-prudence">{t("Nouveau compte : connu depuis moins de 30 jours.")}</p> })}
            {carte.retrait.is_some().then(|| view! { <p class="bandeau-prudence">{t("Ce point a été retiré par son auteur.")}</p> })}
            {carte.expire.then(|| view! { <p class="bandeau-prudence">{tf("Expiré le {0}", &[&date_lisible(carte.expire_le)])}</p> })}
            <p class="note">{tf("{0} · signé le {1} · zone {2}", &[&t(nom_type(carte.type_point)), &date_lisible(carte.signe_le), &carte.zone])}</p>
        </div>
    }
}

/// The printed version of one of my points: QR, title, signer, fingerprint, dates, promises.
fn vue_impression(personne: usize, id: IdPoint, v: &VuePoint) -> impl IntoView {
    let url = lire(|m| m.url_point(personne, &id, FormatQr::Affiche)).unwrap_or_default();
    let langue_point = lire(|m| {
        m.compte(personne)
            .point(&id)
            .ok()
            .flatten()
            .map(|c| c.point().contenu.langue)
            .unwrap_or_default()
    });
    let mots = lire(|m| noyau::carte::texte_empreinte(&m.compte(personne).cle(), langue_point));
    let svg = qr_svg(&url);
    let taille = url.split('#').nth(1).map(|c| c.len()).unwrap_or(0);
    view! {
        <div class="affiche">
            <div class="qr" inner_html=svg></div>
            <strong>{v.titre.clone()}</strong>
            <small>{format!("{} · {}", v.auteur, mots)}</small>
            <small>{tf("Signé le {0} · expire le {1}", &[&date_lisible(v.signe_le), &date_lisible(v.expire_le)])}</small>
            <ul class="promesses-point">
                <li>{t("Pas de publicité.")}</li>
                <li>{t("Vos données restent sur votre téléphone.")}</li>
                <li>{t("Des publications qui s'effacent après 7 jours.")}</li>
            </ul>
            <small class="note">{t("Scannez pour voir, sans rien installer.")}</small>
            <details>
                <summary>{tf("Le code ({0} caractères, aucune adresse personnelle)", &[&taille])}</summary>
                <code class="code-point">{url}</code>
            </details>
        </div>
    }
}

#[component]
pub fn PointsRue(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let derniere_carte: RwSignal<Option<(CarteSignataire, IdPoint, Langue)>> = RwSignal::new(None);
    let ouvert: RwSignal<Option<IdPoint>> = RwSignal::new(None);
    let code_colle = RwSignal::new(String::new());
    let nouvelle = RwSignal::new(String::new());
    let reponse = RwSignal::new(String::new());

    let scanner = move |texte: String| {
        let Ok(partage) = noyau::PointPartage::decoder(&texte) else {
            etat.informer(t("Ce n'est pas un point Tilo valide."), true);
            return;
        };
        let id = partage.point.id();
        let langue_point = partage.point.contenu.langue;
        if let Some(carte) = etat.agir(move |m| m.scanner_point(personne, &texte)) {
            derniere_carte.set(Some((carte, id, langue_point)));
            ouvert.set(Some(id));
        }
    };

    view! {
        <section class="points-rue">
            <h3>{t("Points Tilo dans la rue")}</h3>
            <p class="note">{t("Des objets signés, accrochés à un lieu ou à une chose : un étal, une vitrine, un avis sur la fontaine. Scanner ne contacte personne ; le QR ne contient jamais d'adresse.")}</p>
            // The camera: posters around me.
            {move || {
                etat.suivre();
                let affiches = lire(|m| m.affiches_autour(personne));
                (!affiches.is_empty()).then(|| view! {
                    <div class="camera">
                        <small>{t("📷 Autour de vous, des affiches à scanner :")}</small>
                        <div class="puces">
                            {affiches.into_iter().map(|a| {
                                let (_, icone, _) = element_rue(&a.genre);
                                let auteur = a.auteur;
                                let id = a.id;
                                view! {
                                    <button on:click=move |_| {
                                        if let Ok(url) = lire(|m| m.url_point(auteur, &id, FormatQr::Affiche)) {
                                            scanner(url);
                                        }
                                    }>{format!("{icone} {}", a.titre)}</button>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                })
            }}
            <div class="coller-code">
                <input
                    type="text"
                    placeholder=t("…ou collez un lien https://…#pt1.…")
                    prop:value=move || code_colle.get()
                    on:input=move |ev| code_colle.set(event_target_value(&ev))
                />
                <button on:click=move |_| {
                    let c = code_colle.get_untracked();
                    if !c.trim().is_empty() {
                        scanner(c);
                        code_colle.set(String::new());
                    }
                }>{t("Scanner")}</button>
            </div>
            {move || derniere_carte.get().map(|(carte, id, lp)| {
                let suivi = lire(|m| m.compte(personne).points_suivis().unwrap_or_default().contains(&id));
                view! {
                    <div class="scan">
                        {vue_carte(carte, lp)}
                        <div class="actions">
                            {(!suivi).then(|| view! {
                                <button class="principal" on:click=move |_| { etat.agir(move |m| m.suivre_point(personne, &id, true)); }>{t("Suivre ce point")}</button>
                            })}
                            <button class="discret" on:click=move |_| derniere_carte.set(None)>{t("Fermer")}</button>
                        </div>
                    </div>
                }
            })}
            // The street: what this person knows.
            {move || {
                etat.suivre();
                let maintenant = lire(|m| m.heure());
                let points = lire(|m| m.points(personne));
                if points.is_empty() {
                    return view! { <p class="note">{t("Aucun point pour l'instant : scannez une affiche, ou imprimez le vôtre.")}</p> }.into_any();
                }
                view! {
                    <div class="elements-rue">
                        {points.into_iter().map(|v| {
                            let (classe, icone, lieu) = element_rue(&v.genre);
                            let id = v.id;
                            let est_ouvert = move || ouvert.get() == Some(id);
                            let etat_txt = etat_point(&v, maintenant);
                            let fin = match v.genre {
                                GenrePoint::Recherche { .. } => MotifRetrait::Trouve,
                                GenrePoint::Annonce { pret: false, .. } => MotifRetrait::Vendu,
                                _ => MotifRetrait::Retire,
                            };
                            let fin_txt = match fin {
                                MotifRetrait::Vendu => "Marquer vendu",
                                MotifRetrait::Trouve => "Marquer retrouvé",
                                MotifRetrait::Retire => "Retirer",
                            };
                            let v2 = v.clone();
                            let options = match &v.genre {
                                GenrePoint::Question { options, cloture } => Some((options.join(" · "), *cloture)),
                                _ => None,
                            };
                            let prix = match v.genre {
                                GenrePoint::Annonce { prix_centimes: Some(c), .. } => Some(format!("CHF {}.{:02}", c / 100, c % 100)),
                                GenrePoint::Annonce { don: true, .. } => Some(t("À donner").to_string()),
                                _ => None,
                            };
                            view! {
                                <div class=format!("element {classe}") class:eteint=!v.vivant>
                                    <button class="element-tete" on:click=move |_| ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) })>
                                        <span class="icone" aria-hidden="true">{icone}</span>
                                        <span>
                                            <strong>{v.titre.clone()}</strong>
                                            <small>{format!("{} · {} · {}", t_dyn(lieu), v.auteur, etat_txt)}</small>
                                        </span>
                                    </button>
                                    {move || est_ouvert().then(|| {
                                        let v = v2.clone();
                                        view! {
                                            <div class="element-corps">
                                                {(!v.texte.is_empty()).then(|| view! { <p>{v.texte.clone()}</p> })}
                                                {prix.clone().map(|p| view! { <p><strong>{p}</strong></p> })}
                                                {options.clone().map(|(o, c)| view! {
                                                    <p class="note">{tf("Consultatif · {0} · clôture le {1}", &[&o, &date_lisible(c)])}</p>
                                                })}
                                                {vue_vote(personne, &v)}
                                                {vue_repondre(personne, &v, reponse)}
                                                {(!v.nouvelles.is_empty()).then(|| view! {
                                                    <ul class="nouvelles">{v.nouvelles.iter().take(3).map(|n| view! { <li>{n.clone()}</li> }).collect_view()}</ul>
                                                })}
                                                <div class="actions">
                                                    {(!v.de_moi && v.vivant).then(|| {
                                                        let suivi = v.suivi;
                                                        view! {
                                                            <button on:click=move |_| { etat.agir(move |m| m.suivre_point(personne, &id, !suivi)); }>
                                                                {if suivi { t("Ne plus suivre") } else { t("Suivre ce point") }}
                                                            </button>
                                                        }
                                                    })}
                                                    {(v.de_moi && v.vivant).then(|| view! {
                                                        <button on:click=move |_| { etat.agir_et_propager(move |m| m.retirer_point(personne, &id, fin)); }>{t(fin_txt)}</button>
                                                    })}
                                                </div>
                                                {(v.vivant && (v.de_moi || matches!(v.genre, GenrePoint::Lieu { .. }))).then(|| view! {
                                                    <div class="coller-code">
                                                        <input type="text" maxlength="200" placeholder=t("Une nouvelle pour ceux qui suivent")
                                                            prop:value=move || nouvelle.get()
                                                            on:input=move |ev| nouvelle.set(event_target_value(&ev)) />
                                                        <button on:click=move |_| {
                                                            let texte = nouvelle.get_untracked();
                                                            if !texte.trim().is_empty() && etat.agir_et_propager(move |m| m.publier_dans_point(personne, &id, &texte)).is_some() {
                                                                nouvelle.set(String::new());
                                                            }
                                                        }>{t("Publier")}</button>
                                                    </div>
                                                })}
                                                {v.de_moi.then(|| vue_impression(personne, id, &v))}
                                            </div>
                                        }
                                    })}
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }
                .into_any()
            }}
            <Passages personne=personne />
            <AssembleeSalle personne=personne />
            <ImprimerPoint personne=personne />
        </section>
    }
}

/// Voting on a place question from the poster (scanner), or the tally (author).
fn vue_vote(personne: usize, v: &VuePoint) -> Option<AnyView> {
    let GenrePoint::Question { options, .. } = &v.genre else {
        return None;
    };
    let etat = expect_context::<Etat>();
    let id = v.id;
    if v.de_moi {
        let votes = lire(|m| m.votes_point(personne, &id))?;
        return Some(
            view! {
                <div class="votes">
                    <p class="note">{tf("{0} votes reçus, dont {1} de vos contacts (signés, consultatifs).", &[&votes.votants.to_string(), &votes.votants_connus.to_string()])}</p>
                    <ul>{votes.options.iter().zip(votes.voix.iter()).map(|(o, n)| view! { <li>{format!("{o} : {n}")}</li> }).collect_view()}</ul>
                </div>
            }
            .into_any(),
        );
    }
    if !v.vivant {
        return None;
    }
    let mon_vote = lire(|m| m.compte(personne).mon_vote_point(&id).ok().flatten());
    Some(match mon_vote {
        Some(c) => view! { <p class="note">{tf("Vous avez voté : {0}", &[&options.get(c as usize).cloned().unwrap_or_default()])}</p> }.into_any(),
        None => view! {
            <div class="actions">
                <small>{t("Votre vote est visible de l'auteur (comme à main levée).")}</small>
                {options.iter().enumerate().map(|(i, o)| {
                    let o = o.clone();
                    view! { <button on:click=move |_| { etat.agir_et_propager(move |m| m.voter_point(personne, &id, i as u8)); }>{o}</button> }
                }).collect_view()}
            </div>
        }
        .into_any(),
    })
}

/// Contact the author of someone else's point, or say "I saw it" on a lost/found point.
fn vue_repondre(personne: usize, v: &VuePoint, reponse: RwSignal<String>) -> Option<AnyView> {
    if v.de_moi || !v.vivant || matches!(v.genre, GenrePoint::Question { .. }) {
        return None;
    }
    let etat = expect_context::<Etat>();
    let id = v.id;
    let vu = matches!(v.genre, GenrePoint::Recherche { .. });
    let (indice, bouton) = if vu {
        ("Où et quand l'avez-vous vu ?", "J'ai vu !")
    } else if matches!(v.genre, GenrePoint::Annonce { .. }) {
        ("Votre message au vendeur", "Contacter le vendeur")
    } else {
        ("Votre message à l'auteur", "Écrire à l'auteur")
    };
    Some(
        view! {
            <div class="coller-code">
                <input type="text" maxlength="500" placeholder=t(indice)
                    prop:value=move || reponse.get()
                    on:input=move |ev| reponse.set(event_target_value(&ev)) />
                <button on:click=move |_| {
                    let texte = reponse.get_untracked();
                    if texte.trim().is_empty() {
                        return;
                    }
                    let fait = etat.agir_et_propager(move |m| {
                        if vu { m.signaler_vu(personne, &id, &texte) } else { m.contacter_point(personne, &id, &texte) }
                    });
                    if fait.is_some() {
                        reponse.set(String::new());
                    }
                }>{t(bouton)}</button>
            </div>
            <p class="note">{t("Message scellé : seul l'auteur du point peut le lire. Il passe par un contact commun ou la boîte aux lettres du quartier.")}</p>
        }
        .into_any(),
    )
}

/// Passage contacts: strangers I exchange with about a point.
#[component]
fn Passages(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let brouillon = RwSignal::new(String::new());
    move || {
        etat.suivre();
        let passages = lire(|m| m.passages(personne));
        (!passages.is_empty()).then(|| view! {
            <div class="passages">
                <h4>{t("Contacts de passage")}</h4>
                <p class="bandeau-prudence">{t("Vous ne connaissez pas ces personnes : personne que vous connaissez ne s'en porte garant.")}</p>
                <p class="note">{t("Conseils : rencontrez-vous dans un lieu public, ne payez jamais d'avance. Tilo n'a pas de paiement et n'en aura jamais.")}</p>
                {passages.into_iter().map(|p| {
                    let autre = p.personne;
                    let titre = p.titre_point.clone();
                    view! {
                        <div class="passage">
                            <p>
                                <strong>{p.nom.clone()}</strong>
                                <small>{format!(" · « {titre} » · {}", tf("expire le {0}", &[&date_lisible(p.expire_le)]))}</small>
                            </p>
                            {p.connu_via.clone().map(|via| view! { <p class="note">{tf("Message porté par {0}, qui connaît cette personne.", &[&via])}</p> })}
                            <ul class="nouvelles">
                                {p.messages.iter().map(|(moi, texte)| view! {
                                    <li class:de-moi=*moi>{format!("{} {texte}", if *moi { "→" } else { "←" })}</li>
                                }).collect_view()}
                            </ul>
                            {autre.map(|a| view! {
                                <div class="coller-code">
                                    <input type="text" maxlength="500" placeholder=tf("{0} messages encore cette semaine", &[&p.restants.to_string()])
                                        prop:value=move || brouillon.get()
                                        on:input=move |ev| brouillon.set(event_target_value(&ev)) />
                                    <button on:click=move |_| {
                                        let texte = brouillon.get_untracked();
                                        if !texte.trim().is_empty() && etat.agir_et_propager(move |m| m.ecrire_passage(personne, a, &texte)).is_some() {
                                            brouillon.set(String::new());
                                        }
                                    }>{t("Répondre")}</button>
                                    <button class="discret" on:click=move |_| { etat.agir(move |m| m.terminer_passage(personne, a)); }>{t("Terminer")}</button>
                                </div>
                            })}
                            <p class="note">{t("Rencontrez-vous en vrai pour en faire un vrai contact ; sinon tout s'efface après 30 jours.")}</p>
                        </div>
                    }
                }).collect_view()}
            </div>
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sorte {
    Vente,
    Pret,
    ChatPerdu,
    BoiteALivres,
    Vitrine,
    Question,
}

impl Sorte {
    const TOUTES: [(Sorte, &'static str); 6] = [
        (Sorte::Vente, "⛺ Vendre un objet"),
        (Sorte::Pret, "🧰 Prêter un objet"),
        (Sorte::ChatPerdu, "⛲ Animal perdu"),
        (Sorte::BoiteALivres, "📚 Boîte à livres"),
        (Sorte::Vitrine, "🏪 Vitrine de magasin"),
        (Sorte::Question, "🌳 Question au quartier"),
    ];
}

#[component]
fn ImprimerPoint(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let sorte = RwSignal::new(Sorte::Vente);
    let titre = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let prix = RwSignal::new(String::new());
    let options = RwSignal::new(String::new());
    let creer = move |_| {
        let s = sorte.get_untracked();
        let opts: Vec<String> = options
            .get_untracked()
            .split(',')
            .map(|o| o.trim().to_string())
            .filter(|o| !o.is_empty())
            .collect();
        let centimes = prix
            .get_untracked()
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .map(|f| (f * 100.0).round() as u32);
        let (ti, te) = (titre.get_untracked(), texte.get_untracked());
        let fait = etat.agir_et_propager(move |m| {
            let genre = match s {
                Sorte::Vente => GenrePoint::Annonce { prix_centimes: centimes, don: centimes.is_none(), pret: false },
                Sorte::Pret => GenrePoint::Annonce { prix_centimes: None, don: false, pret: true },
                Sorte::ChatPerdu => GenrePoint::Recherche { quoi: QuoiRecherche::Animal, perdu: true },
                Sorte::BoiteALivres => GenrePoint::Lieu { lieu: GenreLieu::BoiteALivres, ferme: false },
                Sorte::Vitrine => GenrePoint::Vitrine { horaires: None },
                Sorte::Question => GenrePoint::Question {
                    options: opts,
                    cloture: m.heure() + 7 * simulation::JOUR,
                },
            };
            let mut b = BrouillonPoint::nouveau(&ti, &te, genre);
            b.langue = Some(m.langue(personne));
            m.creer_point(personne, b)
        });
        if fait.is_some() {
            etat.informer(t("Point imprimé : ouvrez-le pour voir l'affiche."), false);
            titre.set(String::new());
            texte.set(String::new());
            prix.set(String::new());
            options.set(String::new());
        }
    };
    view! {
        <details class="imprimer-point">
            <summary>{t("🖨 Imprimer un point")}</summary>
            <div class="puces">
                {Sorte::TOUTES.into_iter().map(|(s, nom)| view! {
                    <button class:actif=move || sorte.get() == s on:click=move |_| sorte.set(s)>{t(nom)}</button>
                }).collect_view()}
            </div>
            <input type="text" maxlength=noyau::limites::POINT_TITRE_MAX_CARACTERES.to_string() placeholder=t("Titre")
                prop:value=move || titre.get() on:input=move |ev| titre.set(event_target_value(&ev)) />
            <textarea rows="3" maxlength=noyau::limites::POINT_TEXTE_MAX_CARACTERES.to_string() placeholder=t("Quelques mots (280 caractères au plus, ils tiennent dans le QR)")
                prop:value=move || texte.get() on:input=move |ev| texte.set(event_target_value(&ev))></textarea>
            {move || (sorte.get() == Sorte::Vente).then(|| view! {
                <input type="text" inputmode="decimal" placeholder=t("Prix en francs (vide = à donner)")
                    prop:value=move || prix.get() on:input=move |ev| prix.set(event_target_value(&ev)) />
            })}
            {move || (sorte.get() == Sorte::Question).then(|| view! {
                <input type="text" placeholder=t("Options, séparées par des virgules (2 à 5)")
                    prop:value=move || options.get() on:input=move |ev| options.set(event_target_value(&ev)) />
            })}
            <p class="note">{t("Annonces et objets perdus dès le palier Pousse ; vitrines et lieux dès Jeune tilleul ; questions dès Tilleul.")}</p>
            <button class="principal" on:click=creer>{t("Signer et imprimer")}</button>
        </details>
    }
}

/// An assembly with the rotating presence QR (points-tilo.md §10): the organiser's screen shows
/// a code that changes every 30 s; people in the room scan it and vote; the organiser types
/// the headcount and closes; the signed result lists every ballot.
#[component]
fn AssembleeSalle(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let question = RwSignal::new(String::new());
    let registre = RwSignal::new(true);
    let effectif = RwSignal::new(String::new());
    move || {
        etat.suivre();
        let vue = lire(|m| m.vue_assemblee());
        let Some(v) = vue else {
            return view! {
                <details class="assemblee">
                    <summary>{t("🗳️ Assemblée : QR de présence tournant")}</summary>
                    <p class="note">{t("Une voix par personne présente : l'écran de la salle affiche un code qui change toutes les 30 s ; une photo transférée arrive trop tard.")}</p>
                    <input type="text" maxlength="300" placeholder=t("Question posée à la salle")
                        prop:value=move || question.get()
                        on:input=move |ev| question.set(event_target_value(&ev)) />
                    <label><input type="checkbox" prop:checked=move || registre.get()
                        on:change=move |ev| registre.set(event_target_checked(&ev)) />
                        {t(" Registre des membres (mes contacts) : les autres sont comptés à part")}</label>
                    <button on:click=move |_| {
                        let q = question.get_untracked();
                        if q.trim().is_empty() {
                            return;
                        }
                        let options = vec![t("Oui").to_string(), t("Non").to_string(), t("Abstention").to_string()];
                        let r = registre.get_untracked();
                        etat.agir(move |m| m.ouvrir_assemblee(personne, &q, options, r));
                    }>{t("Ouvrir l'assemblée")}</button>
                </details>
            }
            .into_any();
        };
        let organisateur = v.organisateur == personne;
        let a_vote = v.votants.contains(&personne);
        let close = v.voix.is_some();
        let code = v.code.clone();
        view! {
            <div class="assemblee">
                <h4>{tf("Assemblée : {0}", &[&v.question])}</h4>
                <p class="note">{t("Bulletins signés et ouverts, comme à main levée : votre vote est visible de l'organisateur et de la salle.")}</p>
                {(!close).then(|| view! {
                    <div class="qr" inner_html=qr_svg(&code)></div>
                    <p class="note">{tf("Code de l'écran (change toutes les 30 s) · {0} bulletins", &[&v.bulletins.to_string()])}</p>
                })}
                {(!close && !a_vote).then(|| view! {
                    <div class="actions">
                        <small>{t("Dans la salle, je scanne l'écran et je vote :")}</small>
                        {v.options.iter().enumerate().map(|(i, o)| {
                            let o = o.clone();
                            view! { <button on:click=move |_| { etat.agir(move |m| m.voter_assemblee(personne, i as u8)); }>{o}</button> }
                        }).collect_view()}
                    </div>
                })}
                {(!close && organisateur).then(|| view! {
                    <div class="coller-code">
                        <input type="number" min="0" placeholder=t("Personnes comptées dans la salle")
                            prop:value=move || effectif.get()
                            on:input=move |ev| effectif.set(event_target_value(&ev)) />
                        <button on:click=move |_| {
                            let n = effectif.get_untracked().trim().parse::<u32>().ok();
                            etat.agir(move |m| m.cloturer_assemblee(n));
                        }>{t("Clore et signer le résultat")}</button>
                    </div>
                })}
                {v.voix.clone().map(|voix| view! {
                    <ul>{v.options.iter().zip(voix.iter()).map(|(o, n)| view! { <li>{format!("{o} : {n}")}</li> }).collect_view()}</ul>
                    {v.effectif.map(|e| view! { <p class="note">{tf("{0} bulletins, {1} personnes comptées", &[&v.bulletins.to_string(), &e.to_string()])}</p> })}
                    {v.exces.map(|e| view! { <p class="bandeau-prudence">{tf("{0} bulletin(s) de plus que de personnes comptées !", &[&e.to_string()])}</p> })}
                    {(v.avec_registre && v.hors_registre > 0).then(|| view! { <p class="note">{tf("{0} bulletin(s) hors registre, comptés à part.", &[&v.hors_registre.to_string()])}</p> })}
                })}
            </div>
        }
        .into_any()
    }
}
