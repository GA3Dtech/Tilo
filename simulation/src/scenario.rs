//! The guided tour: twenty-odd steps showing each idea of the concept in action.
//! Used by the web demo and by the tests (the same scenario, verified on every build).

use noyau::{Audience, BrouillonPoint, Choix, Erreur, GenrePoint, Groupe, IssueSignalement, Motif, MotifRetrait, QuoiRecherche, Resultat};

use crate::qui::*;
use crate::{Monde, HEURE, JOUR, MINUTE};

/// Secret phrase of Emma's backup in the tour.
pub const PHRASE_EMMA: &str = "tilleul en fleur";

pub struct Etape {
    pub titre: &'static str,
    pub texte: &'static str,
    pub bouton: &'static str,
    pub action: fn(&mut Monde) -> Resultat<()>,
}

fn post(m: &Monde, personne: usize, debut: &str) -> Resultat<String> {
    m.post_qui_commence(personne, debut)
        .ok_or_else(|| Erreur::Refus(format!("post « {debut}… » introuvable : recommencez la visite")))
}

/// Lets the sealed mail reach the jurors of the post starting with `debut`, has `votes` of them
/// choose `choix`, then waits for the decision (published after a random delay of at most
/// 12 hours) to travel back.
fn jury(m: &mut Monde, debut: &str, choix: Choix, votes: usize) -> Resultat<()> {
    for _ in 0..4 {
        m.avancer(10 * MINUTE);
    }
    let jures = m.jures_convoques(debut);
    if jures.len() < votes {
        return Err(Erreur::Refus("jury introuvable : recommencez la visite".into()));
    }
    for (p, id) in jures.into_iter().take(votes) {
        m.juger(p, &id, choix.clone())?;
    }
    for _ in 0..4 {
        m.avancer(10 * MINUTE);
    }
    m.avancer(12 * HEURE);
    for _ in 0..3 {
        m.avancer(10 * MINUTE);
    }
    Ok(())
}

pub const ETAPES: &[Etape] = &[
    Etape {
        titre: "Des rencontres, et plusieurs parrains",
        texte: "Alice, Bob et Emma se croisent au marché de Lausanne. L'un montre son QR code, l'autre le scanne, les deux écrans affichent \
                les mêmes 4 chiffres : ils confirment, et la rencontre est signée par les deux. Alice se porte garante de Bob et d'Emma, \
                Bob d'Alice, et Emma aussi de Bob : Bob a deux parrains, visibles par tous ceux qui le rencontreront.",
        bouton: "Faire se rencontrer Alice, Bob et Emma",
        action: |m| {
            m.rencontrer(ALICE, BOB)?;
            m.rencontrer(ALICE, EMMA)?;
            m.rencontrer(EMMA, BOB)?;
            m.parrainer(ALICE, BOB)?;
            m.parrainer(ALICE, EMMA)?;
            m.parrainer(BOB, ALICE)?;
            m.parrainer(EMMA, BOB)
        },
    },
    Etape {
        titre: "Ranger ses contacts par groupes",
        texte: "Alice ajoute son frère Hugo (Famille, niveau 1), Farid, un collègue (Pro, niveau 2), Gaëlle (Pro, niveau 3) et David \
                (Connaissances). Puis elle publie pour « Famille 1 », sans autoriser le relais : seul Hugo reçoit le message, et il reste en famille.",
        bouton: "Alice range ses contacts et écrit à sa famille",
        action: |m| {
            for p in [HUGO, FARID, GAELLE, DAVID] {
                m.rencontrer(ALICE, p)?;
            }
            for p in [HUGO, FARID, GAELLE] {
                m.parrainer(ALICE, p)?;
            }
            m.classer(ALICE, HUGO, Some(Groupe::Famille), 1)?;
            m.classer(ALICE, FARID, Some(Groupe::Pro), 2)?;
            m.classer(ALICE, GAELLE, Some(Groupe::Pro), 3)?;
            m.classer(ALICE, BOB, Some(Groupe::Voisins), 1)?;
            m.classer(ALICE, EMMA, Some(Groupe::Voisins), 2)?;
            m.publier(ALICE, "Repas de famille dimanche chez maman, tu viens ?", None, false, Audience::cercle(Groupe::Famille, 1))?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Les proches font l'algorithme",
        texte: "Alice écrit à ses voisins les plus proches (Voisins 1, donc Bob seulement), mais cette fois elle autorise le relais. \
                Bob trouve l'appel utile et le relaie : Emma le voit grâce à lui. Pas d'algorithme : ce sont les proches qui décident de ce qui circule.",
        bouton: "Alice écrit à Bob, qui relaie",
        action: |m| {
            m.publier(
                ALICE,
                "Mon fils cherche une place d'apprentissage de menuisier, vous connaissez quelqu'un ?",
                None,
                true,
                Audience::cercle(Groupe::Voisins, 1),
            )?;
            m.avancer(10 * MINUTE);
            let id = post(m, BOB, "Mon fils cherche")?;
            m.relayer(BOB, &id, "Si vous connaissez un atelier, dites-le à Alice")?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "À la ronde, en kilomètres",
        texte: "Alice vend son vélo et choisit « 5 km à la ronde ». Bob et Emma, tout près, le reçoivent. David à Renens (6 km), Farid à Morges, \
                Gaëlle à Vevey et Hugo à Yverdon ne le voient pas. Le post part aussi dans « Autour de moi », comme un hashtag du quartier. Puis son téléphone se met en veille : son nœud perso sert l'annonce à sa place.",
        bouton: "Alice publie à 5 km, puis son téléphone dort",
        action: |m| {
            m.regler_en_ligne(TEL_ALICE, true);
            m.publier(ALICE, "Je vends mon vélo de ville, 80 francs. #vélo", None, true, Audience::rayon(5))?;
            m.avancer(MINUTE);
            m.regler_en_ligne(TEL_ALICE, false);
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Une photo, mais légère",
        texte: "Bob partage une photo de 2400 × 1600 pixels, fabriquée à l'instant dans votre navigateur. Le vrai code de l'appli la \
                redimensionne et la recompresse avant l'envoi, et supprime la position GPS cachée dans le fichier.",
        bouton: "Bob publie une photo",
        action: |m| {
            let (poids, media) = match m.photo_exemple.clone() {
                Some((p, media)) => (Some(p), Some(media)),
                None => (None, None),
            };
            m.publier_media(BOB, "Le lac ce soir, depuis le quai. #lac", media, poids, true, Audience::tous())?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Le relais d'un voisin reste local",
        texte: "Bob rencontre Carole, nouvelle à Lausanne, et Farid. Il relaie l'annonce du vélo : Carole (3 km d'Alice) la reçoit, « connue via Bob ». \
                Farid, à Morges, ne la reçoit pas : un post « à la ronde » ne quitte pas son rayon, même relayé.",
        bouton: "Bob rencontre Carole et Farid, puis relaie",
        action: |m| {
            m.rencontrer(BOB, CAROLE)?;
            m.rencontrer(BOB, FARID)?;
            m.parrainer(BOB, CAROLE)?;
            let id = post(m, BOB, "Je vends mon vélo")?;
            m.relayer(BOB, &id, "Alice vend son vélo, il est super")?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Autour de moi",
        texte: "Emma, à Pully, a perdu son chat et publie « 5 km à la ronde ». Carole ne connaît pas encore Emma, mais elle suit « Autour de moi » : \
                l'annonce lui arrive, marquée « voisine · via Autour de moi · parrainée par Alice ». Dans son fil, le filtre 📍 garde ce qui se passe dans le coin.",
        bouton: "Carole suit le quartier, Emma publie",
        action: |m| {
            m.suivre_quartier(CAROLE, Some(5))?;
            m.publier(EMMA, "Perdu un chat roux vers Chailly, il s'appelle Moka. #chat", None, true, Audience::rayon(5))?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Modifier, suspendre",
        texte: "Alice baisse son prix : la nouvelle version remplace l'ancienne partout, y compris chez Carole, via le relais de Bob. \
                Puis elle suspend le message à sa famille : il disparaît du téléphone de Hugo. Elle pourra le réactiver.",
        bouton: "Alice modifie et suspend",
        action: |m| {
            m.regler_en_ligne(TEL_ALICE, true);
            let velo = post(m, ALICE, "Je vends mon vélo")?;
            m.modifier(ALICE, &velo, "Je vends mon vélo de ville, 60 francs (prix baissé). #vélo")?;
            let famille = post(m, ALICE, "Repas de famille")?;
            m.suspendre(ALICE, &famille, true)?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Restreindre, vraiment",
        texte: "Alice invite tous ses contacts à courir samedi. David le reçoit, puis devient pesant : Alice le restreint. \
                Ce que David avait déjà reçu d'elle disparaît de son téléphone, et pour lui, Alice a juste l'air inactive.",
        bouton: "Alice publie, puis restreint David",
        action: |m| {
            m.publier(ALICE, "Qui vient courir au bord du lac samedi matin ? #course", None, true, Audience::tous())?;
            m.avancer(10 * MINUTE);
            m.restreindre(ALICE, DAVID, true)?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Tout mettre en pause d'un geste",
        texte: "Gaëlle, à Vevey, annonce son atelier. Puis elle veut souffler quelques jours : un seul interrupteur met son profil en pause. \
                Ses posts et son profil disparaissent chez tous ses contacts, et reviendront quand elle le décidera.",
        bouton: "Gaëlle publie, puis met son profil en pause",
        action: |m| {
            m.publier(GAELLE, "Atelier céramique ouvert samedi à Vevey, venez essayer ! #céramique", None, true, Audience::tous())?;
            m.avancer(10 * MINUTE);
            m.mettre_en_pause(GAELLE, true)?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Les sujets : s'ouvrir, volontairement",
        texte: "Hugo, à Yverdon, cherche des gens pour coder : il publie aussi sur le sujet #rust. Farid suit #rust : il reçoit le post sans connaître Hugo, \
                avec la mention « via #rust · parrainé·e par Alice ». Farid propose de faire connaissance, Hugo accepte : ils sont « connus en ligne ».",
        bouton: "Hugo publie sur #rust, Farid le suit",
        action: |m| {
            m.publier(HUGO, "Qui veut coder ensemble à distance ? Petit projet open source en #rust.", None, true, Audience::sujets(&["rust"]))?;
            m.suivre(FARID, "rust", true)?;
            m.avancer(10 * MINUTE);
            m.proposer_contact(FARID, HUGO)?;
            m.repondre_proposition(HUGO, FARID, true)?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Explorer les sujets",
        texte: "Emma et Carole publient sur #potager. Dans l'onglet Explorer, Farid voit les sujets du moment, avec le nombre de personnes qui en parlent. \
                Il jette un œil à #potager sans rien garder, puis décide de le suivre. Rien n'arrive tant qu'on ne l'a pas choisi.",
        bouton: "#potager s'anime, Farid le suit",
        action: |m| {
            m.publier(EMMA, "Échange de plants de tomates samedi au jardin communautaire. #potager", None, true, Audience::sujets(&["potager"]))?;
            m.publier(CAROLE, "Qui aurait des graines de basilic à échanger ? #potager", None, true, Audience::sujets(&["potager"]))?;
            m.avancer(MINUTE);
            m.suivre(FARID, "potager", true)?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Les messages directs",
        texte: "Bob écrit à Alice pour le vélo. Le message attend sur le téléphone de Bob, et Alice le récupère directement à la synchronisation suivante : \
                il ne passe par aucun serveur ni relais. Elle répond. Onglet Messages, dans le téléphone de Bob ou d'Alice.",
        bouton: "Bob écrit à Alice, elle répond",
        action: |m| {
            m.envoyer_message(BOB, ALICE, "Ton vélo est encore dispo ? Ma sœur est intéressée.")?;
            m.avancer(MINUTE);
            m.envoyer_message(ALICE, BOB, "Oui ! Elle peut passer l'essayer samedi matin.")?;
            m.avancer(MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Mon réseau, et la famille sur la carte",
        texte: "Onglet Réseau : chacun voit ses contacts sur une carte, à 5 km près, et qui s'est porté garant de qui. Alice et Hugo choisissent \
                de partager leur position exacte avec leur famille proche (niveau 1), et seulement elle. Ils pourront l'arrêter d'un geste.",
        bouton: "Alice et Hugo partagent leur position",
        action: |m| {
            m.classer(HUGO, ALICE, Some(Groupe::Famille), 1)?;
            m.partager_position(ALICE, Some(1))?;
            m.partager_position(HUGO, Some(1))?;
            m.avancer(MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Signaler, et un jury tiré au sort tranche",
        texte: "David rencontre Emma et Bob, puis publie un message qui vise tout un groupe. Emma le signale : le post disparaît pour elle seule, \
                personne d'autre n'est censuré sur un simple signalement. Trois personnes tirées au sort à deux rencontres de David, sans lien \
                avec lui ni avec Emma, reçoivent le dossier par courrier scellé, sans savoir qui a signalé. Elles demandent une modification : \
                la décision circule, vérifiable par tous, et David perd 10 points. Il reformule, et le post revient.",
        bouton: "Emma signale, le jury tranche",
        action: |m| {
            m.rencontrer(DAVID, EMMA)?;
            m.rencontrer(DAVID, BOB)?;
            m.publier(DAVID, "Les jeunes de la gare sont tous des vandales.", None, true, Audience::tous())?;
            m.avancer(10 * MINUTE);
            let id = post(m, EMMA, "Les jeunes de la gare")?;
            m.signaler(EMMA, &id, Motif::Haine, "Généralise sur tout un groupe")?;
            let proposition = "Décris ce qui s'est passé, sans viser tout le monde".to_string();
            jury(m, "Les jeunes de la gare", Choix::Modifier(proposition), 2)?;
            let id = post(m, DAVID, "Les jeunes de la gare")?;
            m.modifier(DAVID, &id, "Des tags sur l'abribus de la gare hier soir. Quelqu'un a vu quelque chose ?")?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Un post déjà jugé n'est pas rejugé",
        texte: "Carole rencontre David et Emma et râle contre les trottinettes. David la signale ; un jury tiré au sort autour de Carole juge \
                le post acceptable. Bob le signale à son tour : pas de nouveau procès, le post disparaît seulement pour lui. Un signalement ne peut pas faire taire quelqu'un.",
        bouton: "David, puis Bob, signalent",
        action: |m| {
            m.regler_en_ligne(crate::Monde::telephone_de(CAROLE), true);
            m.rencontrer(CAROLE, DAVID)?;
            m.rencontrer(CAROLE, EMMA)?;
            m.publier(CAROLE, "Les trottinettes garées en travers du trottoir, ça suffit !", None, true, Audience::tous())?;
            m.avancer(10 * MINUTE);
            let id = post(m, DAVID, "Les trottinettes")?;
            m.signaler(DAVID, &id, Motif::Harcelement, "Agressif")?;
            jury(m, "Les trottinettes", Choix::Maintenir, 2)?;
            let id = post(m, BOB, "Les trottinettes")?;
            m.signaler(BOB, &id, Motif::Harcelement, "Toujours agressif").and_then(|issue| match issue {
                IssueSignalement::DejaJuge(_) | IssueSignalement::DejaEnCours => Ok(()),
                _ => Err(Erreur::Refus("le post aurait dû être déjà jugé".into())),
            })?;
            m.avancer(10 * MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "La rue centrale, et le temps fait le ménage",
        texte: "Alice garde son annonce de vélo en vitrine, Emma ses confitures, et Gaëlle réactive son profil. Huit jours passent : tous les autres posts expirent, \
                partout. Les vitrines restent, réunies dans l'onglet Rue : touchez un nom pour voir sa vitrine et ses posts actuels. Plus le score d'expérience \
                est haut, plus on peut garder de posts dans sa vitrine.",
        bouton: "Avancer de huit jours",
        action: |m| {
            m.regler_en_ligne(TEL_ALICE, true);
            let id = post(m, ALICE, "Je vends mon vélo")?;
            if !m.fil(ALICE, None).iter().any(|v| v.id == id && v.en_vitrine) {
                m.basculer_vitrine(ALICE, &id)?;
            }
            m.publier(EMMA, "Confitures maison, abricots du Valais, 6 francs le pot. #confiture", None, true, Audience::rayon(5))?;
            let id = post(m, EMMA, "Confitures maison")?;
            m.basculer_vitrine(EMMA, &id)?;
            m.mettre_en_pause(GAELLE, false)?;
            m.avancer(MINUTE);
            m.avancer(8 * JOUR);
            Ok(())
        },
    },
    Etape {
        titre: "Sauvegarder, au cas où",
        texte: "Emma sauvegarde ses données sur une clé USB, chiffrées par une phrase secrète : son identité, ses contacts, sa vitrine, ses messages. \
                Le lendemain, elle perd son téléphone. Sur le nouveau, la sauvegarde remet tout en place, et ses proches la reconnaissent : même clé. \
                Chacun est responsable de sa sauvegarde.",
        bouton: "Emma sauvegarde, perd son téléphone, restaure",
        action: |m| {
            m.sauvegarder(EMMA, PHRASE_EMMA)?;
            m.avancer(JOUR);
            m.restaurer(EMMA, PHRASE_EMMA)?;
            m.avancer(MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "L'appli sur l'ordinateur",
        texte: "Alice préfère écrire sur son ordinateur. La page affiche un code (en QR code) ; son téléphone le scanne, et les deux montrent les mêmes \
                six chiffres. L'ordinateur est lié : chaque action y devient un ordre signé, que le téléphone vérifie et exécute. Les données restent \
                sur le téléphone ; fermer l'onglet n'y laisse rien. Voyez la fenêtre « Sur l'ordinateur », sous les téléphones.",
        bouton: "Alice lie l'ordinateur et publie depuis là",
        action: |m| {
            m.regler_en_ligne(TEL_ALICE, true);
            m.lier_ordinateur(ALICE, noyau::Droits::Complet)?;
            m.piloter(noyau::Commande::Publier {
                texte: "Écrit tranquillement depuis mon ordinateur : quelqu'un a une remorque de vélo à prêter ce week-end ?".into(),
                fichier: None,
                relayable: true,
                audience: Audience::rayon(5),
            })?;
            let bob = m.compte(BOB).cle();
            m.piloter(noyau::Commande::EnvoyerMessage { a: bob, texte: "Merci pour samedi, le vélo a trouvé preneuse !".into() })?;
            m.avancer(MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Des points Tilo dans la rue",
        texte: "Carole colle un autocollant sur la poussette qu'elle vend : un point Tilo, signé, sans aucune adresse. Gaëlle, qui ne la connaît pas, \
                le scanne dans la rue : la carte du signataire passe avant tout (nom, trois mots, qui s'en porte garant, compte récent ou non). \
                Elle suit le point. Emma affiche « Chat perdu » sur la fontaine, Hugo le scanne. Carole vend la poussette : le point s'éteint chez Gaëlle. \
                Voyez les étals et la fontaine dans l'onglet Rue.",
        bouton: "Carole et Emma impriment des points",
        action: |m| {
            m.regler_en_ligne(crate::Monde::telephone_de(CAROLE), true);
            let poussette = m.creer_point(
                CAROLE,
                BrouillonPoint::nouveau(
                    "Poussette à vendre, 60 francs",
                    "Pliable, très bon état. À voir devant chez moi le soir.",
                    GenrePoint::Annonce { prix_centimes: Some(6_000), don: false, pret: false },
                ),
            )?;
            m.scanner_point_de(GAELLE, CAROLE, &poussette)?;
            m.suivre_point(GAELLE, &poussette, true)?;
            let chat = m.creer_point(
                EMMA,
                BrouillonPoint::nouveau(
                    "Chat perdu : Filou",
                    "Tigré, collier rouge, très peureux. Vu près de la fontaine.",
                    GenrePoint::Recherche { quoi: QuoiRecherche::Animal, perdu: true },
                ),
            )?;
            m.scanner_point_de(HUGO, EMMA, &chat)?;
            m.suivre_point(HUGO, &chat, true)?;
            m.avancer(MINUTE);
            m.retirer_point(CAROLE, &poussette, MotifRetrait::Vendu)?;
            m.avancer(MINUTE);
            Ok(())
        },
    },
    Etape {
        titre: "Partir, vraiment",
        texte: "Bob quitte le réseau. Il débranche : ses appareils s'éteignent et ses posts deviennent illisibles chez les autres, relais compris. \
                Dans la vraie appli, chaque post est chiffré avec une clé que seul l'auteur détient. Sans elle, il ne reste rien.",
        bouton: "Bob débranche son compte",
        action: |m| m.debrancher(BOB),
    },
];
