//! The "On the computer" window: the app mirrored in a browser, linked to a
//! phone. All data comes from the phone through signed commands
//! (`noyau::pilotage`): nothing is read directly from the simulation.

use super::*;
use crate::i18n::{t, tf};
use noyau::pilotage::{ContactPilote, ConversationPilote, PostPilote, VitrinePilote};
use noyau::{CleAuteur, Commande, Droits, ReponsePilote};
use simulation::ORDINATEUR;

/// Sends a command to the linked phone; `Err` carries the reason for a refusal.
fn piloter(commande: Commande) -> Result<ReponsePilote, String> {
    MONDE
        .with(|m| m.borrow_mut().piloter(commande))
        .map_err(|e| premiere_majuscule(e.to_string().trim_start_matches("opération refusée : ")))
}

/// A fake QR code drawn from the pairing code (deterministic pattern).
fn motif_qr(code: &str) -> impl IntoView {
    let h = blake3_like(code);
    let n = 21usize;
    let mut cases = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let coin = |cx: usize, cy: usize| x >= cx && x < cx + 7 && y >= cy && y < cy + 7;
            let dans_coin = coin(0, 0) || coin(n - 7, 0) || coin(0, n - 7);
            let plein = if dans_coin {
                let (lx, ly) = (x % (n - 7), y % (n - 7));
                let (lx, ly) = (
                    if x >= n - 7 { x - (n - 7) } else { lx },
                    if y >= n - 7 { y - (n - 7) } else { ly },
                );
                lx == 0 || ly == 0 || lx == 6 || ly == 6 || (2..=4).contains(&lx) && (2..=4).contains(&ly)
            } else {
                let i = y * n + x;
                (h[i % h.len()] >> (i % 8)) & 1 == 1
            };
            if plein {
                cases.push(view! { <rect x=x.to_string() y=y.to_string() width="1" height="1" /> });
            }
        }
    }
    view! {
        <svg class="qr" viewBox="-2 -2 25 25" role="img" aria-label=t("Code de liaison à scanner avec le téléphone")>
            <rect x="-2" y="-2" width="25" height="25" class="qr-fond" />
            {cases}
        </svg>
    }
}

fn blake3_like(texte: &str) -> Vec<u8> {
    // Simple deterministic mixing: appearance only, no security here.
    let mut etat: u64 = 0xcbf2_9ce4_8422_2325;
    (0..64)
        .map(|i| {
            for b in texte.bytes().skip(i % 7) {
                etat ^= b as u64;
                etat = etat.wrapping_mul(0x0100_0000_01b3);
            }
            (etat >> 24) as u8
        })
        .collect()
}

/// What is currently being typed: kept outside the views, which are recreated on every tick.
#[derive(Clone, Copy)]
struct Saisie {
    texte: RwSignal<String>,
    groupe: RwSignal<String>,
    niveau: RwSignal<u8>,
    rayon: RwSignal<u16>,
    relayable: RwSignal<bool>,
    message: RwSignal<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Vue {
    Fil,
    Rue,
    Contacts,
}

#[component]
pub fn Ordinateur() -> impl IntoView {
    let etat = expect_context::<Etat>();
    let vue = RwSignal::new(Vue::Fil);
    let discussion: RwSignal<Option<CleAuteur>> = RwSignal::new(None);
    let lie = Memo::new(move |_| {
        etat.suivre();
        lire(|m| m.ordinateur_lie_a())
    });
    view! {
        <section class="ordinateur" id="ordinateur" aria-label=t("L'appli sur l'ordinateur")>
            <div class="ordi-intro">
                <h2>{t("Sur l'ordinateur")}</h2>
                <p>
                    {t("La même appli, dédoublée dans le navigateur, en Rust compilé en WebAssembly. L'ordinateur n'a qu'une clé de session : chaque action devient un ordre signé que le téléphone vérifie et exécute. Les données restent sur le téléphone, qui doit être en ligne.")}
                </p>
            </div>
            <div class="fenetre">
                <div class="fenetre-barre">
                    <span class="feux"><i></i><i></i><i></i></span>
                    <span class="adresse">"tilo.ch/web"</span>
                    {move || {
                        etat.suivre();
                        let allume = lire(|m| m.appareils[ORDINATEUR].en_ligne);
                        view! {
                            <button class="discret" on:click=move |_| { etat.agir(|m| { m.basculer_en_ligne(ORDINATEUR); Ok(()) }); }>
                                {if allume { t("Couper le wifi") } else { t("Rallumer le wifi") }}
                            </button>
                        }
                    }}
                </div>
                {move || match lie.get() {
                    None => view! { <Liaison /> }.into_any(),
                    Some(p) => view! { <Bureau personne=p vue=vue discussion=discussion /> }.into_any(),
                }}
            </div>
        </section>
    }
}

#[component]
fn Liaison() -> impl IntoView {
    let etat = expect_context::<Etat>();
    let (code, empreinte) = lire(|m| m.code_ordinateur());
    view! {
        <div class="liaison">
            {motif_qr(&code)}
            <div class="liaison-texte">
                <h3>{t("Utiliser Tilo sur cet ordinateur")}</h3>
                <ol>
                    <li>{t("Sur votre téléphone : Profil › Ordinateurs liés › Scanner.")}</li>
                    <li>{t("Vérifiez que le téléphone affiche les mêmes chiffres : ")} <strong class="empreinte">{empreinte}</strong></li>
                    <li>{t("Choisissez l'accès : complet, ou lecture seule (un ordinateur partagé, par exemple).")}</li>
                </ol>
                <p class="note">{t("Pour la démo, scannez directement avec l'un des téléphones :")}</p>
                <div class="rencontres">
                    {(0..NOMBRE)
                        .map(|p| {
                            let prenom = lire(|m| m.personnes[p].prenom.clone());
                            view! {
                                <button style=format!("--perso:{}", couleur(p)) on:click=move |_| { etat.agir(move |m| m.lier_ordinateur(p, Droits::Complet)); }>
                                    {prenom}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
        </div>
    }
}

#[component]
fn Bureau(personne: usize, vue: RwSignal<Vue>, discussion: RwSignal<Option<CleAuteur>>) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let saisie = Saisie {
        texte: RwSignal::new(String::new()),
        groupe: RwSignal::new(String::new()),
        niveau: RwSignal::new(1),
        rayon: RwSignal::new(0),
        relayable: RwSignal::new(true),
        message: RwSignal::new(String::new()),
    };
    view! {
        {move || {
            etat.suivre();
            let reponse = piloter(Commande::Etat);
            let ReponsePilote::Etat(e) = (match reponse {
                Ok(r) => r,
                Err(raison) => {
                    return view! {
                        <div class="ordi-injoignable">
                            <strong>{t("Téléphone injoignable")}</strong>
                            <p>{raison}</p>
                            <p class="note">{t("L'ordinateur ne garde rien : sans le téléphone, il n'a rien à montrer.")}</p>
                            <button class="discret" on:click=move |_| { etat.agir(|m| { m.fermer_onglet(); Ok(()) }); }>{t("Fermer l'onglet")}</button>
                        </div>
                    }
                    .into_any();
                }
            }) else {
                return ().into_any();
            };
            let lecture = e.droits == Droits::Lecture;
            let pause = e.en_pause;
            let parrains: Vec<String> = e.parrains.iter().map(|n| prenom_de(n)).collect();
            view! {
                <div class="bureau" style=format!("--perso:{}", couleur(personne))>
                    <aside class="bureau-gauche">
                        <div class="bureau-moi">
                            <span class="avatar">{e.nom.chars().next().unwrap_or('?').to_string()}</span>
                            <div>
                                <strong>{e.nom.clone()}</strong>
                                <small>{if parrains.is_empty() { t("pas encore parrainé·e").to_string() } else { tf("parrainé·e par {0}", &[&parrains.join(", ")]) }}</small>
                            </div>
                        </div>
                        <p class="lien-etat">
                            {tf("Lié au téléphone · {0}", &[&if lecture { t("lecture seule") } else { t("accès complet") }])}
                        </p>
                        <nav class="bureau-nav">
                            <button class:actif=move || vue.get() == Vue::Fil on:click=move |_| vue.set(Vue::Fil)>{t("☰ Fil")}</button>
                            <button class:actif=move || vue.get() == Vue::Rue on:click=move |_| vue.set(Vue::Rue)>{t("⌂ Rue centrale")}</button>
                            <button class:actif=move || vue.get() == Vue::Contacts on:click=move |_| vue.set(Vue::Contacts)>{t("☺ Contacts")}</button>
                        </nav>
                        <p class="score-mini">{tf("{0} points · {1}", &[&e.points, &e.palier])}</p>
                        {(!lecture).then(|| view! {
                            <label class="interrupteur">
                                <input type="checkbox" prop:checked=!pause on:change=move |_| { agir_pilote(etat, Commande::Pause(!pause)); } />
                                <span>{if pause { t("Profil en pause") } else { t("Profil actif") }}</span>
                            </label>
                        })}
                        <button class="discret" on:click=move |_| { etat.agir(|m| { m.fermer_onglet(); Ok(()) }); }>{t("Fermer l'onglet")}</button>
                    </aside>
                    <main class="bureau-centre">
                        {match vue.get() {
                            Vue::Fil => view! { <FilBureau lecture=lecture saisie=saisie /> }.into_any(),
                            Vue::Rue => view! { <RueBureau /> }.into_any(),
                            Vue::Contacts => view! { <ContactsBureau lecture=lecture discussion=discussion /> }.into_any(),
                        }}
                    </main>
                    <aside class="bureau-droite">
                        <MessagesBureau lecture=lecture discussion=discussion saisie=saisie />
                    </aside>
                </div>
            }
            .into_any()
        }}
    }
}

/// A command that changes something: executed, then the network advances by one minute.
fn agir_pilote(etat: Etat, commande: Commande) -> bool {
    etat.agir_et_propager(move |m| m.piloter(commande).map(|_| ()))
        .is_some()
}

#[component]
fn FilBureau(lecture: bool, saisie: Saisie) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let Saisie {
        texte,
        groupe,
        niveau,
        rayon,
        relayable,
        ..
    } = saisie;
    let publier = move || {
        let g = groupe_depuis(&groupe.get_untracked());
        let r = rayon.get_untracked();
        let audience = Audience {
            cercles: g
                .map(|g| {
                    vec![Cercle {
                        groupe: g,
                        niveau: niveau.get_untracked(),
                    }]
                })
                .unwrap_or_default(),
            rayon_km: (r > 0).then_some(r),
            sujets: vec![],
            points: vec![],
        };
        let commande = Commande::Publier {
            texte: texte.get_untracked(),
            fichier: None,
            relayable: relayable.get_untracked(),
            audience,
        };
        if agir_pilote(etat, commande) {
            texte.set(String::new());
            etat.informer(t("Publié depuis l'ordinateur, signé par le téléphone."), false);
        }
    };
    let posts = match piloter(Commande::Fil { limite: 40 }) {
        Ok(ReponsePilote::Posts(p)) => p,
        _ => vec![],
    };
    let maintenant = lire(|m| m.heure());
    view! {
        {(!lecture).then(|| view! {
            <div class="composer">
                <textarea
                    rows="3"
                    maxlength="500"
                    placeholder=t("Écrire depuis l'ordinateur… (le téléphone signera)")
                    prop:value=move || texte.get()
                    on:input=move |ev| texte.set(event_target_value(&ev))
                ></textarea>
                <div class="composer-options">
                    <select aria-label=t("Groupe") prop:value=move || groupe.get() on:change=move |ev| groupe.set(event_target_value(&ev))>
                        <option value="">{t("Tous mes contacts")}</option>
                        {Groupe::TOUS.iter().map(|g| view! { <option value=g.nom()>{t(g.nom())}</option> }).collect_view()}
                    </select>
                    <select aria-label=t("Niveau") prop:value=move || niveau.get().to_string() on:change=move |ev| niveau.set(event_target_value(&ev).parse().unwrap_or(1))>
                        <option value="1">{t("niveau 1")}</option>
                        <option value="2">{t("jusqu'au 2")}</option>
                        <option value="3">{t("jusqu'au 3")}</option>
                    </select>
                    <select aria-label=t("À la ronde") prop:value=move || rayon.get().to_string() on:change=move |ev| rayon.set(event_target_value(&ev).parse().unwrap_or(0))>
                        <option value="0">{t("sans rayon")}</option>
                        {RAYONS_KM.iter().map(|r| view! { <option value=r.to_string()>{tf("{0} km à la ronde", &[r])}</option> }).collect_view()}
                    </select>
                    <label class="case"><input type="checkbox" prop:checked=move || relayable.get() on:change=move |ev| relayable.set(event_target_checked(&ev)) />{t("relayable")}</label>
                    <button class="principal" disabled=move || texte.with(|t| t.trim().is_empty()) on:click=move |_| publier()>{t("Publier")}</button>
                </div>
            </div>
        })}
        {posts.is_empty().then(|| view! { <p class="note">{t("Rien dans le fil pour l'instant.")}</p> })}
        <div class="bureau-posts">
            {posts.into_iter().map(|p| carte_bureau(p, maintenant, lecture)).collect_view()}
        </div>
    }
}

fn carte_bureau(p: PostPilote, maintenant: u64, lecture: bool) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let image = p.media.as_ref().map(medias::url_directe);
    let chaine = (!p.chaine.is_empty()).then(|| {
        tf(
            "↻ Relayé par {0}",
            &[&p.chaine.iter().map(|n| prenom_de(n)).collect::<Vec<_>>().join(" → ")],
        )
    });
    let (i1, i2, i3, i4) = (p.id.clone(), p.id.clone(), p.id.clone(), p.id.clone());
    let original_a_moi = p.de_moi && p.chaine.is_empty();
    let suspendu = p.suspendu;
    view! {
        <article class="carte-bureau" class:retenu=p.suspendu || p.en_moderation>
            {chaine.map(|c| view! { <p class="chaine">{c}</p> })}
            <header>
                <strong>{if original_a_moi { t("Vous").to_string() } else { p.auteur.clone() }}</strong>
                <small>{il_y_a(maintenant, p.horodatage)}</small>
            </header>
            <p class="confiance">{if original_a_moi { tf("Pour : {0}", &[&p.audience]) } else { p.confiance.clone() }}</p>
            <p class="texte">{p.texte.clone()}</p>
            {image.map(|src| view! { <img src=src alt="" loading="lazy" /> })}
            <div class="badges">
                {p.en_vitrine.then(|| view! { <span class="badge vitrine">{t("★ En vitrine")}</span> })}
                {p.modifie.then(|| view! { <span class="badge">{t("Modifié")}</span> })}
                {(!p.relayable).then(|| view! { <span class="badge cadenas">{t("🔒 Non relayable")}</span> })}
                {p.suspendu.then(|| view! { <span class="badge">{t("Suspendu")}</span> })}
            </div>
            {(!lecture).then(|| view! {
                <div class="actions">
                    {p.peut_relayer.then(|| view! {
                        <button on:click=move |_| { agir_pilote(etat, Commande::Relayer { id: i1.clone(), commentaire: String::new() }); }>{t("↻ Relayer")}</button>
                    })}
                    {original_a_moi.then(|| view! {
                        <button on:click=move |_| { agir_pilote(etat, Commande::BasculerVitrine { id: i2.clone() }); }>{if p.en_vitrine { t("Sortir de la vitrine") } else { t("★ Vitrine") }}</button>
                        <button on:click=move |_| { agir_pilote(etat, Commande::Suspendre { id: i3.clone(), oui: !suspendu }); }>{if suspendu { t("Réactiver") } else { t("Suspendre") }}</button>
                        <button class="discret" on:click=move |_| { agir_pilote(etat, Commande::Supprimer { id: i4.clone() }); }>{t("Supprimer")}</button>
                    })}
                </div>
            })}
        </article>
    }
}

#[component]
fn RueBureau() -> impl IntoView {
    let rue: Vec<VitrinePilote> = match piloter(Commande::RueCentrale) {
        Ok(ReponsePilote::Rue(r)) => r,
        _ => vec![],
    };
    view! {
        {rue.is_empty().then(|| view! { <p class="note">{t("La rue est encore vide : aucune vitrine chez vos contacts ou voisins.")}</p> })}
        <div class="rue-bureau">
            {rue
                .into_iter()
                .map(|v| view! {
                    <section class="vitrine-bureau">
                        <h4>{v.nom.clone()} <small>{if v.contact { t(" · contact") } else { t(" · voisin·e") }}</small></h4>
                        {v.posts
                            .into_iter()
                            .map(|p| {
                                let image = p.media.as_ref().map(medias::url_directe);
                                view! {
                                    <div class="article">
                                        {image.map(|src| view! { <img src=src alt="" loading="lazy" /> })}
                                        <p>{p.texte}</p>
                                    </div>
                                }
                            })
                            .collect_view()}
                    </section>
                })
                .collect_view()}
        </div>
    }
}

#[component]
fn ContactsBureau(lecture: bool, discussion: RwSignal<Option<CleAuteur>>) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let contacts: Vec<ContactPilote> = match piloter(Commande::Contacts) {
        Ok(ReponsePilote::Contacts(c)) => c,
        _ => vec![],
    };
    view! {
        <table class="contacts-bureau">
            <thead>
                <tr><th>{t("Nom")}</th><th>{t("Parrains")}</th><th>{t("Groupe")}</th><th>{t("Niveau")}</th><th></th></tr>
            </thead>
            <tbody>
                {contacts
                    .into_iter()
                    .map(|c| {
                        let (cle, groupe, niveau) = (c.cle, c.groupe, c.niveau);
                        view! {
                            <tr>
                                <td><strong>{c.nom.clone()}</strong>{(!c.en_vrai).then(|| view! { <small>{t(" · en ligne")}</small> })}{c.en_pause.then(|| view! { <small>{t(" · en pause")}</small> })}</td>
                                <td><small>{c.parrains.iter().map(|n| prenom_de(n)).collect::<Vec<_>>().join(", ")}</small></td>
                                <td>
                                    <select
                                        disabled=lecture
                                        prop:value=groupe.map(|g| g.nom()).unwrap_or("").to_string()
                                        on:change=move |ev| {
                                            let g = groupe_depuis(&event_target_value(&ev));
                                            agir_pilote(etat, Commande::Classer { cle, groupe: g, niveau });
                                        }
                                    >
                                        <option value="">{t("Sans groupe")}</option>
                                        {Groupe::TOUS.iter().map(|g| view! { <option value=g.nom()>{t(g.nom())}</option> }).collect_view()}
                                    </select>
                                </td>
                                <td>
                                    <select
                                        disabled=lecture
                                        prop:value=niveau.to_string()
                                        on:change=move |ev| {
                                            let n: u8 = event_target_value(&ev).parse().unwrap_or(3);
                                            agir_pilote(etat, Commande::Classer { cle, groupe, niveau: n });
                                        }
                                    >
                                        <option value="1">"1"</option>
                                        <option value="2">"2"</option>
                                        <option value="3">"3"</option>
                                    </select>
                                </td>
                                <td><button class="discret" on:click=move |_| discussion.set(Some(cle))>{t("Écrire")}</button></td>
                            </tr>
                        }
                    })
                    .collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn MessagesBureau(lecture: bool, discussion: RwSignal<Option<CleAuteur>>, saisie: Saisie) -> impl IntoView {
    let etat = expect_context::<Etat>();
    let brouillon = saisie.message;
    let conversations: Vec<ConversationPilote> = match piloter(Commande::Conversations) {
        Ok(ReponsePilote::Conversations(c)) => c,
        _ => vec![],
    };
    let maintenant = lire(|m| m.heure());
    let ouverte = discussion.get_untracked();
    let fil = ouverte.map(|avec| match piloter(Commande::Conversation { avec }) {
        Ok(ReponsePilote::Messages(m)) => m,
        _ => vec![],
    });
    let nom_ouvert = ouverte.and_then(|c| conversations.iter().find(|x| x.cle == c).map(|x| x.nom.clone()));
    view! {
        <h3>{t("Messages")}</h3>
        <ul class="conversations">
            {conversations
                .iter()
                .map(|c| {
                    let cle = c.cle;
                    let apercu = match &c.dernier {
                        Some(t) if c.dernier_de_moi => tf("Vous : {0}", &[t]),
                        Some(t) => t.clone(),
                        None => "—".into(),
                    };
                    view! {
                        <li>
                            <button class="conversation" class:non-lu={c.non_lus > 0} class:ouverte={ouverte == Some(cle)} on:click=move |_| { discussion.set(Some(cle)); etat.rafraichir(); }>
                                <span class="conv-texte">
                                    <strong>{c.nom.clone()}</strong>
                                    <small>{apercu}</small>
                                </span>
                                {(c.non_lus > 0).then(|| view! { <b class="alerte">{c.non_lus}</b> })}
                            </button>
                        </li>
                    }
                })
                .collect_view()}
        </ul>
        {fil.map(|messages| {
            let avec = ouverte.expect("ouverte");
            view! {
                <div class="fil-discussion">
                    <p class="discussion-tete"><strong>{nom_ouvert.unwrap_or_default()}</strong></p>
                    <ol class="bulles">
                        {messages.into_iter().map(|m| view! {
                            <li class:moi=m.de_moi><p>{m.texte}</p><small>{il_y_a(maintenant, m.horodatage)}</small></li>
                        }).collect_view()}
                    </ol>
                    {(!lecture).then(|| view! {
                        <form class="ligne" on:submit=move |ev| {
                            ev.prevent_default();
                            let texte = brouillon.get_untracked();
                            if !texte.trim().is_empty() && agir_pilote(etat, Commande::EnvoyerMessage { a: avec, texte }) {
                                brouillon.set(String::new());
                            }
                        }>
                            <input type="text" placeholder=t("Votre message") aria-label=t("Votre message") prop:value=move || brouillon.get() on:input=move |ev| brouillon.set(event_target_value(&ev)) />
                            <button type="submit" class="principal">{t("Envoyer")}</button>
                        </form>
                    })}
                </div>
            }
        })}
    }
}
