//! Tabs added in 0.4: central street (showcases), direct messages, network
//! (map and links), topic explorer.

use super::*;
use noyau::limites::VITRINE_DEVANTURE;
use simulation::{VueNoeud, VueReseau};
use crate::i18n::{pluriel, t, tf};

// --- Central street and a person's page ---

#[component]
pub fn Rue(personne: usize, page: RwSignal<Option<usize>>) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let edition: RwSignal<Option<(String, String)>> = RwSignal::new(None);
    let signalement: RwSignal<Option<String>> = RwSignal::new(None);
    view! {
        <div class="rue">
            {move || {
                etat.suivre();
                let maintenant = lire(|m| m.heure());
                if let Some(cible) = page.get() {
                    let p = lire(|m| m.profil_de(personne, cible));
                    let titre_vitrine = tf("Vitrine et boutique ({0})", &[&p.vitrine.len()]);
                    let titre_actuels = tf("Posts actuels ({0})", &[&p.actuels.len()]);
                    return view! {
                        <button class="retour discret" on:click=move |_| page.set(None)>{t("← La rue")}</button>
                        <div class="page-tete" style=format!("--auteur:{}", couleur(cible))>
                            <span class="avatar" style=format!("background:{}", couleur(cible))>{p.nom.chars().next().unwrap_or('?').to_string()}</span>
                            <div>
                                <strong>{p.nom.clone()}</strong>
                                <small>{format!("{} · {}", p.ville, p.confiance)}</small>
                            </div>
                        </div>
                        <h3>{titre_vitrine}</h3>
                        {p.vitrine.is_empty().then(|| view! { <p class="note">{t("Rien en vitrine pour l'instant.")}</p> })}
                        {p.vitrine.into_iter().map(|v| carte(personne, v, maintenant, edition, signalement)).collect_view()}
                        <h3>{titre_actuels}</h3>
                        {p.actuels.is_empty().then(|| view! { <p class="note">{t("Aucun post visible pour vous en ce moment (ils expirent après 7 jours).")}</p> })}
                        {p.actuels.into_iter().map(|v| carte(personne, v, maintenant, edition, signalement)).collect_view()}
                    }
                    .into_any();
                }
                let vitrines = lire(|m| m.rue_centrale(personne));
                if vitrines.is_empty() {
                    return view! {
                        <div class="vide">
                            <strong>{t("La rue est encore vide")}</strong>
                            <p>{t("Ici s'alignent les vitrines de vos contacts et des voisins du quartier : ce qu'ils gardent en avant, sans date d'expiration.")}</p>
                        </div>
                    }
                    .into_any();
                }
                view! {
                    <picture>
                        <source srcset="rue-soir.svg" media="(prefers-color-scheme: dark)"/>
                        <img class="bandeau-rue" src="rue-jour.svg" alt=""/>
                    </picture>
                    <p class="note">{t("Les vitrines de vos contacts et, si vous suivez « Autour de moi », des voisins. Touchez un nom pour entrer.")}</p>
                    {vitrines
                        .into_iter()
                        .map(|v| {
                            let cible = v.personne;
                            let total = v.posts.len();
                            let teinte = cible.map(couleur).unwrap_or("#777");
                            view! {
                                <div class="vitrine" style=format!("--auteur:{teinte}")>
                                    <button class="vitrine-nom" on:click=move |_| page.set(cible)>
                                        <span class="point"></span>
                                        <strong>{v.nom.clone()}</strong>
                                        <small>{format!("{} · {}", v.ville, if v.contact { t("contact") } else { t("voisin·e") })}</small>
                                    </button>
                                    <div class="devanture">
                                        {v.posts
                                            .iter()
                                            .take(VITRINE_DEVANTURE)
                                            .map(|p| {
                                                let image = p.media.as_ref().and_then(|m| {
                                                    let cle = p.id_origine.clone();
                                                    medias::url(&cle, m.est_gif, || lire(|monde| monde.media(personne, &cle)))
                                                });
                                                view! {
                                                    <div class="article">
                                                        {image.map(|src| view! { <img src=src alt="" loading="lazy" /> })}
                                                        <p>{p.texte.clone()}</p>
                                                    </div>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                    {(total > VITRINE_DEVANTURE).then(|| view! {
                                        <button class="discret" on:click=move |_| page.set(cible)>{tf("Entrer dans la boutique ({0})", &[&total])}</button>
                                    })}
                                </div>
                            }
                        })
                        .collect_view()}
                }
                .into_any()
            }}
            {move || page.get().is_none().then(|| view! { <crate::points::PointsRue personne=personne /> })}
        </div>
    }
}

// --- Direct messages ---

#[component]
pub fn Messages(personne: usize, discussion: RwSignal<Option<usize>>) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let brouillon = RwSignal::new(String::new());
    view! {
        <div class="messages">
            {move || {
                etat.suivre();
                let maintenant = lire(|m| m.heure());
                if let Some(avec) = discussion.get() {
                    let (nom, fil) = lire(|m| (m.personnes[avec].nom.clone(), m.conversation(personne, avec)));
                    let envoyer = move || {
                        let texte = brouillon.get_untracked();
                        if texte.trim().is_empty() {
                            return;
                        }
                        if etat.agir(move |m| m.envoyer_message(personne, avec, &texte)).is_some() {
                            brouillon.set(String::new());
                            etat.agir(move |m| {
                                m.marquer_lu(personne, avec);
                                Ok(())
                            });
                        }
                    };
                    return view! {
                        <div class="fil-discussion">
                            <div class="discussion-tete">
                                <button class="retour discret" on:click=move |_| discussion.set(None)>"←"</button>
                                <span class="point" style=format!("background:{}", couleur(avec))></span>
                                <strong>{nom}</strong>
                            </div>
                            <p class="note">{t("De votre appareil au sien, sans serveur ni relais. Il le récupère à sa prochaine synchronisation.")}</p>
                            <ol class="bulles">
                                {fil
                                    .into_iter()
                                    .map(|msg| {
                                        let statut = if !msg.de_moi {
                                            String::new()
                                        } else if msg.recu {
                                            format!(" · {}", t("✓ reçu"))
                                        } else {
                                            format!(" · {}", t("en attente"))
                                        };
                                        view! {
                                            <li class:moi=msg.de_moi>
                                                <p>{msg.texte}</p>
                                                <small>{format!("{}{statut}", il_y_a(maintenant, msg.heure))}</small>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ol>
                            <form class="ligne" on:submit=move |ev| {
                                ev.prevent_default();
                                envoyer();
                            }>
                                <input
                                    type="text"
                                    maxlength="1000"
                                    placeholder=t("Votre message")
                                    aria-label=t("Votre message")
                                    prop:value=move || brouillon.get()
                                    on:input=move |ev| brouillon.set(event_target_value(&ev))
                                />
                                <button type="submit" class="principal">{t("Envoyer")}</button>
                            </form>
                        </div>
                    }
                    .into_any();
                }
                let conversations = lire(|m| m.conversations(personne));
                if conversations.is_empty() {
                    return view! {
                        <div class="vide">
                            <strong>{t("Pas encore de contacts")}</strong>
                            <p>{t("On n'écrit qu'à ses contacts : rencontrez quelqu'un d'abord.")}</p>
                        </div>
                    }
                    .into_any();
                }
                view! {
                    <ul class="conversations">
                        {conversations
                            .into_iter()
                            .map(|c| {
                                let cible = c.personne;
                                let apercu = match &c.dernier {
                                    Some(dernier) if c.dernier_de_moi => tf("Vous : {0}", &[dernier]),
                                    Some(dernier) => dernier.clone(),
                                    None => t("Écrire un message…").to_string(),
                                };
                                let quand = c.heure.map(|h| il_y_a(maintenant, h)).unwrap_or_default();
                                view! {
                                    <li>
                                        <button
                                            class="conversation"
                                            class:non-lu={c.non_lus > 0}
                                            disabled=cible.is_none()
                                            on:click=move |_| {
                                                if let Some(a) = cible {
                                                    discussion.set(Some(a));
                                                    etat.agir(move |m| {
                                                        m.marquer_lu(personne, a);
                                                        Ok(())
                                                    });
                                                }
                                            }
                                        >
                                            <span class="point" style=format!("background:{}", cible.map(couleur).unwrap_or("#888"))></span>
                                            <span class="conv-texte">
                                                <strong>{c.nom.clone()}</strong>
                                                <small>{apercu}</small>
                                            </span>
                                            <span class="conv-quand">
                                                <small>{quand}</small>
                                                {(c.non_lus > 0).then(|| view! { <b class="alerte">{c.non_lus}</b> })}
                                            </span>
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any()
            }}
        </div>
    }
}

// --- Network: map and links ---

#[derive(Clone, Copy, PartialEq)]
enum VueCarte {
    Carte,
    Liens,
}

/// Simple projection of the region (Morges–Vevey–Yverdon) onto 280 × 240.
fn projeter(lat: f64, lon: f64) -> (f64, f64) {
    let x = (lon - 6.44) / 0.46 * 280.0;
    let y = (46.83 - lat) / 0.40 * 240.0;
    (x, y)
}

/// Pixels per kilometre at this scale.
const PX_PAR_KM: f64 = 240.0 / (0.40 * 111.0);

fn rive() -> String {
    let points = [
        (46.497, 6.44),
        (46.503, 6.50),
        (46.508, 6.56),
        (46.505, 6.63),
        (46.500, 6.67),
        (46.485, 6.74),
        (46.468, 6.81),
        (46.455, 6.86),
        (46.44, 6.90),
    ];
    let mut d = String::new();
    for (i, (lat, lon)) in points.iter().enumerate() {
        let (x, y) = projeter(*lat, *lon);
        d.push_str(&format!("{}{x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }));
    }
    d.push_str("L 280 240 L 0 240 Z");
    d
}

fn teinte_noeud(n: &VueNoeud) -> &'static str {
    n.personne.map(couleur).unwrap_or("#8a8a7a")
}

fn carte_reseau(r: &VueReseau, famille: bool) -> impl IntoView {
    let liens = r
        .liens
        .iter()
        .filter(|(_, _, parrainage, _)| !parrainage && !famille)
        .filter_map(|(a, b, _, en_vrai)| {
            let (pa, pb) = (r.noeuds[*a].approx?, r.noeuds[*b].approx?);
            let ((x1, y1), (x2, y2)) = (projeter(pa.0, pa.1), projeter(pb.0, pb.1));
            Some(view! {
                <line class="lien-carte" class:en-ligne=!*en_vrai x1=format!("{x1:.1}") y1=format!("{y1:.1}") x2=format!("{x2:.1}") y2=format!("{y2:.1}") />
            })
        })
        .collect_view();
    let zones = r
        .noeuds
        .iter()
        .filter(|n| n.approx.is_some() && !(famille && n.exacte.is_none()))
        .map(|n| {
            let (lat, lon) = n.approx.unwrap_or_default();
            let (x, y) = projeter(lat, lon);
            let teinte = teinte_noeud(n);
            let nom = prenom_de(&n.nom);
            let exacte = n.exacte.map(|(la, lo)| {
                let (ex, ey) = projeter(la, lo);
                view! {
                    <g class="epingle">
                        <circle cx=format!("{ex:.1}") cy=format!("{ey:.1}") r="4.5" fill=teinte />
                        <circle cx=format!("{ex:.1}") cy=format!("{ey:.1}") r="1.6" class="coeur" />
                    </g>
                }
            });
            view! {
                <g class="zone-perso" class:moi=n.moi>
                    {(!famille).then(|| view! {
                        <circle class="halo" cx=format!("{x:.1}") cy=format!("{y:.1}") r=format!("{:.1}", 2.5 * PX_PAR_KM) style=format!("--t:{teinte}") />
                        <circle cx=format!("{x:.1}") cy=format!("{y:.1}") r="3" fill=teinte />
                    })}
                    {exacte}
                    <text x=format!("{x:.1}") y=format!("{:.1}", y - 2.5 * PX_PAR_KM - 3.0) text-anchor="middle">{if n.moi { t("Vous").to_string() } else { nom }}</text>
                </g>
            }
        })
        .collect_view();
    view! {
        <svg class="mini-carte" viewBox="0 0 280 240" role="img" aria-label=t("Carte de mon réseau")>
            <path class="lac" d=rive() />
            <text x="200" y="228" class="nom-lac">"Léman"</text>
            {liens}
            {zones}
        </svg>
    }
}

fn graphe(r: &VueReseau) -> impl IntoView {
    let (cx, cy) = (140.0f64, 125.0f64);
    let contacts: Vec<usize> = (0..r.noeuds.len()).filter(|&i| r.noeuds[i].contact).collect();
    let autres: Vec<usize> = (0..r.noeuds.len())
        .filter(|&i| !r.noeuds[i].contact && !r.noeuds[i].moi)
        .collect();
    let mut pos = vec![(cx, cy); r.noeuds.len()];
    for (k, &i) in contacts.iter().enumerate() {
        let a = k as f64 / contacts.len().max(1) as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        pos[i] = (cx + 72.0 * a.cos(), cy + 72.0 * a.sin());
    }
    for (k, &i) in autres.iter().enumerate() {
        let a = (k as f64 + 0.5) / autres.len().max(1) as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        pos[i] = (cx + 112.0 * a.cos(), cy + 108.0 * a.sin());
    }
    let liens = r
        .liens
        .iter()
        .map(|(a, b, parrainage, en_vrai)| {
            let ((x1, y1), (x2, y2)) = (pos[*a], pos[*b]);
            view! {
                <line
                    class="arete"
                    class:parrainage=*parrainage
                    class:en-ligne=!*en_vrai
                    x1=format!("{x1:.1}")
                    y1=format!("{y1:.1}")
                    x2=format!("{x2:.1}")
                    y2=format!("{y2:.1}")
                    marker-end=if *parrainage { "url(#fleche)" } else { "" }
                />
            }
        })
        .collect_view();
    let noeuds = r
        .noeuds
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let (x, y) = pos[i];
            let groupe = n.groupe.map(|g| format!("{} {}", t(g.nom()), n.niveau)).unwrap_or_default();
            view! {
                <g class="sommet" class:lointain=!n.contact && !n.moi>
                    <circle cx=format!("{x:.1}") cy=format!("{y:.1}") r=if n.moi { "13" } else { "10" } fill=teinte_noeud(n) />
                    <text x=format!("{x:.1}") y=format!("{:.1}", y + 4.0) text-anchor="middle" class="initiale">{n.nom.chars().next().unwrap_or('?').to_string()}</text>
                    <text x=format!("{x:.1}") y=format!("{:.1}", y + 22.0) text-anchor="middle">{if n.moi { t("Vous").to_string() } else { prenom_de(&n.nom) }}</text>
                    {(!groupe.is_empty()).then(|| view! { <text x=format!("{x:.1}") y=format!("{:.1}", y + 31.0) text-anchor="middle" class="petit">{groupe}</text> })}
                </g>
            }
        })
        .collect_view();
    view! {
        <svg class="mini-carte graphe" viewBox="0 0 280 255" role="img" aria-label=t("Graphe de mes liens et des parrainages")>
            <defs>
                <marker id="fleche" viewBox="0 0 10 10" refX="17" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                    <path d="M 0 0 L 10 5 L 0 10 z" class="pointe" />
                </marker>
            </defs>
            {liens}
            {noeuds}
        </svg>
    }
}

#[component]
pub fn Reseau(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let vue = RwSignal::new(VueCarte::Carte);
    let famille = RwSignal::new(false);
    view! {
        <div class="reseau">
            <div class="puces">
                <button class:actif=move || vue.get() == VueCarte::Carte && !famille.get() on:click=move |_| { vue.set(VueCarte::Carte); famille.set(false); }>{t("Carte")}</button>
                <button class:actif=move || vue.get() == VueCarte::Liens on:click=move |_| { vue.set(VueCarte::Liens); famille.set(false); }>{t("Liens")}</button>
                <button class:actif=move || famille.get() on:click=move |_| { vue.set(VueCarte::Carte); famille.set(true); }>{t("Famille")}</button>
            </div>
            {move || {
                etat.suivre();
                let (r, partage) = lire(|m| (m.reseau(personne), m.partage_position(personne)));
                let nb_exactes = r.noeuds.iter().filter(|n| !n.moi && n.exacte.is_some()).count();
                let corps = match vue.get() {
                    VueCarte::Carte => carte_reseau(&r, famille.get()).into_any(),
                    VueCarte::Liens => graphe(&r).into_any(),
                };
                let legende = match (vue.get(), famille.get()) {
                    (VueCarte::Liens, _) => t("Traits : vos contacts (pointillés : connus en ligne). Flèches dorées : qui s'est porté garant de qui. En gris, des gens que vous ne connaissez que comme parrains.").to_string(),
                    (_, false) => t("Chacun apparaît par sa zone d'environ 5 km, jamais plus précis. Une épingle signale une position exacte partagée par la famille.").to_string(),
                    (_, true) => tf(
                        "Positions exactes que votre famille vous partage : {0}. Personne d'autre ne les voit, et elles disparaissent dès qu'on coupe le partage.",
                        &[&nb_exactes],
                    ),
                };
                view! {
                    {corps}
                    <p class="note">{legende}</p>
                    <label class="reglage">
                        <span>{t("Partager ma position exacte avec")}</span>
                        <select
                            prop:value=partage.map(|n| n.to_string()).unwrap_or_default()
                            on:change=move |ev| {
                                let n: Option<u8> = event_target_value(&ev).parse().ok();
                                etat.agir_et_propager(move |m| m.partager_position(personne, n));
                            }
                        >
                            <option value="">{t("personne")}</option>
                            <option value="1">{t("Famille, niveau 1")}</option>
                            <option value="2">{t("Famille, jusqu'au 2")}</option>
                            <option value="3">{t("Toute la famille")}</option>
                        </select>
                    </label>
                }
            }}
        </div>
    }
}

// --- Topic explorer ---

#[component]
pub fn Explorer(personne: usize) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let apercu: RwSignal<Option<String>> = RwSignal::new(None);
    view! {
        <div class="explorer">
            {move || {
                etat.suivre();
                let (sujets, quartier) = lire(|m| (m.explorer(personne), m.quartier(personne)));
                view! {
                    <div class="quartier">
                        <div>
                            <strong>{t("📍 Autour de moi")}</strong>
                            <small>{t("Les posts « à la ronde » de voisins, même inconnus, s'ils sont parrainés par quelqu'un.")}</small>
                        </div>
                        <select
                            aria-label=t("Rayon du quartier")
                            prop:value=quartier.map(|r| r.to_string()).unwrap_or_default()
                            on:change=move |ev| {
                                let r: Option<u16> = event_target_value(&ev).parse().ok();
                                etat.agir_et_propager(move |m| m.suivre_quartier(personne, r));
                            }
                        >
                            <option value="">{t("Non")}</option>
                            {RAYONS_KM.iter().map(|r| view! { <option value=r.to_string()>{format!("{r} km")}</option> }).collect_view()}
                        </select>
                    </div>
                    <h3>{t("Sujets du moment")}</h3>
                    <p class="note">{t("Classés par activité du jour, sans algorithme personnalisé. Regarder ne garde rien ; suivre fait arriver les posts dans votre fil.")}</p>
                    {sujets.is_empty().then(|| view! { <p class="note">{t("Personne ne publie sur un sujet public pour l'instant.")}</p> })}
                    <ul class="sujets-liste">
                        {sujets
                            .into_iter()
                            .map(|s| {
                                let (s1, s2, s3) = (s.sujet.clone(), s.sujet.clone(), s.sujet.clone());
                                let ouvert = apercu.get().as_deref() == Some(s.sujet.as_str());
                                let suivi = s.suivi;
                                let detail = format!(
                                    "{} · {}{}",
                                    pluriel(s.auteurs, "{0} personne", "{0} personnes"),
                                    pluriel(s.posts, "{0} post", "{0} posts"),
                                    if s.recents > 0 { format!(" · {}", tf("{0} aujourd'hui", &[&s.recents])) } else { String::new() }
                                );
                                view! {
                                    <li class:ouvert=ouvert>
                                        <div class="sujet-ligne">
                                            <div>
                                                <strong>{format!("#{}", s.sujet)}</strong>
                                                <small>{detail}</small>
                                            </div>
                                            <button class="discret" on:click=move |_| apercu.set(if ouvert { None } else { Some(s1.clone()) })>
                                                {if ouvert { t("Fermer") } else { t("Regarder") }}
                                            </button>
                                            <button class:principal=!suivi on:click=move |_| {
                                                let s = s2.clone();
                                                etat.agir_et_propager(move |m| m.suivre(personne, &s, !suivi));
                                            }>{if suivi { t("Suivi ✓") } else { t("Suivre") }}</button>
                                        </div>
                                        {ouvert.then(|| {
                                            let liste = lire(|m| m.apercu_sujet(personne, &s3));
                                            view! {
                                                <ul class="apercu-sujet">
                                                    {liste.into_iter().map(|a| {
                                                        let parrains: Vec<String> = a.parrains.iter().map(|n| prenom_de(n)).collect();
                                                        view! {
                                                            <li>
                                                                <p>{a.texte}</p>
                                                                <small>{format!("{} · {}{}", a.auteur, a.ville, if a.contact { format!(" · {}", t("contact")) } else { format!(" · {}", tf("parrainé·e par {0}", &[&parrains.join(", ")])) })}</small>
                                                            </li>
                                                        }
                                                    }).collect_view()}
                                                </ul>
                                            }
                                        })}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
            }}
        </div>
    }
}
