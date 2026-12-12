//! All the limits in one place, to keep the network light and current.
//! A personal node (`nœud perso`) on a Raspberry Pi must be able to serve thousands of posts
//! without saturating a home connection.

/// Maximum length of a post, in Unicode characters.
pub const TEXTE_MAX_CARACTERES: usize = 500;

/// Maximum size of a received file before processing (protects memory).
pub const ENTREE_MAX_OCTETS: usize = 25 * 1024 * 1024;

/// Still image: longest side after resizing, in pixels.
pub const IMAGE_MAX_COTE: u32 = 1080;
/// Still image: maximum size after recompression (JPEG).
pub const IMAGE_MAX_OCTETS: usize = 150 * 1024;
/// Starting JPEG quality, then the floor before reducing the dimensions.
pub const IMAGE_QUALITE_DEPART: u8 = 80;
pub const IMAGE_QUALITE_MIN: u8 = 45;

/// Animated GIF: longest side, number of frames, duration and maximum size.
pub const GIF_MAX_COTE: u32 = 320;
pub const GIF_MAX_IMAGES: usize = 40;
pub const GIF_MAX_DUREE_MS: u32 = 6_000;
pub const GIF_MAX_OCTETS: usize = 500 * 1024;
/// Smallest side we accept reaching when shrinking a GIF that is too heavy.
pub const GIF_COTE_MIN: u32 = 160;

/// Lifetime of a post: beyond it, it disappears everywhere, unless it is in the showcase.
pub const DUREE_VIE_MS: u64 = 7 * 24 * 3600 * 1000;
/// Absolute maximum number of posts kept in the showcase (and in the shop behind it).
/// The actual room depends on the experience score: see `score::capacite_vitrine`.
pub const VITRINE_MAX: usize = 24;
/// Posts shown in the central street; the rest is in the "shop" (`boutique`), on the person's page.
pub const VITRINE_DEVANTURE: usize = 3;
/// Maximum length of a relay chain (successive relays by real people).
pub const RELAIS_MAX: usize = 3;
/// Temporary persistence offered to new members on a community relay.
pub const PERSISTANCE_DEPART_MS: u64 = 7 * 24 * 3600 * 1000;
/// Number of levels per group (1 = closest; 2 includes 1; 3 includes 2).
pub const NIVEAUX: u8 = 3;
/// Radii offered for "around me" (`à la ronde`), in kilometres.
pub const RAYONS_KM: [u16; 4] = [2, 5, 10, 20];

/// Title of a discussion or an article, in characters.
pub const TITRE_MAX_CARACTERES: usize = 120;
/// Body of an article, in characters.
pub const ARTICLE_MAX_CARACTERES: usize = 20_000;
/// Lifetime of an article (outside the showcase).
pub const DUREE_VIE_ARTICLE_MS: u64 = 30 * 24 * 3600 * 1000;
/// Replies one person may post in one discussion.
pub const REPONSES_PAR_DISCUSSION: usize = 10;
/// Votation: question length, number and length of the options, duration bounds.
pub const VOTATION_QUESTION_MAX_CARACTERES: usize = 300;
pub const VOTATION_OPTIONS_MAX: usize = 5;
pub const VOTATION_OPTION_MAX_CARACTERES: usize = 80;
pub const VOTATION_DUREE_MIN_MS: u64 = 24 * 3600 * 1000;
pub const VOTATION_DUREE_MAX_MS: u64 = 14 * 24 * 3600 * 1000;
/// Window over which the weekly quotas of advanced publications are counted.
pub const FENETRE_QUOTA_MS: u64 = 7 * 24 * 3600 * 1000;

/// What one sync response may carry, checked by the receiver (security brief P2): a
/// malicious contact cannot saturate a phone with an oversized answer.
pub const SYNCHRO_POSTS_MAX: usize = 200;
pub const SYNCHRO_MESSAGES_MAX: usize = 500;
pub const SYNCHRO_BULLETINS_MAX: usize = 2_000;
pub const SYNCHRO_RESULTATS_MAX: usize = 50;
pub const SYNCHRO_PARRAINAGES_MAX: usize = 64;
/// Entries of one manifest (posts listed for me, showcase included).
pub const MANIFESTE_ENTREES_MAX: usize = 2_000;
/// Decoding a picture: hard limits against decompression bombs.
pub const DECODAGE_COTE_MAX: u32 = 12_000;
pub const DECODAGE_MEMOIRE_MAX: u64 = 256 * 1024 * 1024;

/// Linked computer: longest link with full rights (it can publish and write in my name),
/// and with read-only rights (security brief P2).
pub const DUREE_LIAISON_COMPLET_MAX_MS: u64 = 7 * 24 * 3600 * 1000;
pub const DUREE_LIAISON_LECTURE_MAX_MS: u64 = 30 * 24 * 3600 * 1000;

/// Private hashtags on a contact (Pro and Acquaintances only): how many, how long.
pub const ETIQUETTES_PAR_CONTACT_MAX: usize = 10;
pub const ETIQUETTE_MAX_CARACTERES: usize = 30;
/// "Recent contacts": added during this window.
pub const CONTACTS_RECENTS_MS: u64 = 30 * 24 * 3600 * 1000;

/// Sharing my exact position with family expires after this and must be confirmed again
/// (security brief P1-6: against coercive control, a share is never forgotten "on").
pub const PARTAGE_POSITION_DUREE_MS: u64 = 30 * 24 * 3600 * 1000;

/// Sponsorships that earn points, per period and per direction (given / received).
/// Further sponsorships stay valid and visible but earn nothing (security brief P0-2).
pub const PARRAINAGES_COMPTES_PAR_PERIODE: usize = 3;
/// Period over which counted sponsorships are capped.
pub const PERIODE_PARRAINAGE_MS: u64 = 30 * 24 * 3600 * 1000;

/// Proof of meeting (security brief P0-4): a personal meeting QR code (`rdv1`) is valid this
/// long, then blanked; groups need a little time.
pub const INVITATION_EPHEMERE_MS: u64 = 10 * 60 * 1000;
/// One meeting QR code may complete with this many different people, each once
/// (a table at an association meeting).
pub const RENCONTRES_PAR_INVITATION: usize = 10;
/// Largest gap accepted between the meeting time signed by the scanner and the clock of the
/// person who showed the code.
pub const ECART_HORLOGE_RENCONTRE_MS: u64 = 10 * 60 * 1000;
/// Longest validity of an online invitation (`inv2`, creates an online contact only).
pub const INVITATION_DURABLE_MAX_MS: u64 = 30 * 24 * 3600 * 1000;
/// Meetings carried by one sync response (those between the author and the requester).
pub const SYNCHRO_RENCONTRES_MAX: usize = 8;
/// Longest name accepted in an invitation, in characters.
pub const NOM_MAX_CARACTERES: usize = 80;
/// Meeting handshakes a device accepts per minute over the network (they come from strangers).
pub const RENCONTRES_RESEAU_PAR_MINUTE: usize = 30;

// --- Tilo points (docs/design/points-tilo.md) ---

/// Display name of a point's author, title and inline text, in characters. The text must fit
/// in a printed QR code, so it is much shorter than a post.
pub const POINT_NOM_MAX_CARACTERES: usize = 60;
pub const POINT_TITRE_MAX_CARACTERES: usize = 80;
pub const POINT_TEXTE_MAX_CARACTERES: usize = 280;
/// Opening hours of a shop window, in characters.
pub const POINT_HORAIRES_MAX_CARACTERES: usize = 80;
/// Mailbox hints (community relays) listed in a point.
pub const POINT_BOITES_MAX: usize = 2;
/// Length of a mailbox hint, a mirror URL or a domain.
pub const POINT_ADRESSE_MAX_CARACTERES: usize = 120;
/// Sponsorships of the author carried with a point (so a scanner may know a sponsor).
pub const POINT_PARRAINAGES_MAX: usize = 2;
/// Options of a place question.
pub const POINT_OPTIONS_MIN: usize = 2;

/// Lifetimes per kind of point. A renewal is a new revision that pushes the expiry further;
/// the whole life since the first revision is bounded by `duree × (1 + renewals)`.
pub const DUREE_VIE_ANNONCE_MS: u64 = 7 * 24 * 3600 * 1000;
pub const ANNONCE_RENOUVELLEMENTS: u64 = 2;
pub const DUREE_VIE_RECHERCHE_MS: u64 = 14 * 24 * 3600 * 1000;
pub const RECHERCHE_RENOUVELLEMENTS: u64 = 1;
/// Shop windows and places live up to a year, re-signed by an active author.
pub const DUREE_VIE_LIEU_MS: u64 = 365 * 24 * 3600 * 1000;
pub const LIEU_RENOUVELLEMENTS: u64 = 10;
/// An event (fete, concert) lives at most this long.
pub const DUREE_VIE_EVENEMENT_MS: u64 = 30 * 24 * 3600 * 1000;
/// A place question's result is kept this long after closing.
pub const QUESTION_RESULTAT_GARDE_MS: u64 = 30 * 24 * 3600 * 1000;

/// What a printed QR may hold, in characters of the `pt1.…` code.
pub const QR_AUTOCOLLANT_MAX: usize = 450;
pub const QR_A6_MAX: usize = 800;
pub const QR_AFFICHE_MAX: usize = 1_200;
pub const QR_ECRAN_MAX: usize = 800;
/// Hard limit when decoding a scanned point (decompression bomb guard).
pub const POINT_DECODE_MAX_OCTETS: usize = 8 * 1024;

/// Lost / found points per rolling week (any tier from Sprout).
pub const RECHERCHES_SEMAINE: usize = 1;
/// Shop window updates (posts in its channel) per day, checked by receivers too.
pub const VITRINE_POSTS_JOUR: usize = 3;
/// Broadcast radius of anything published in a point's channel; a point is local by design.
pub const POINT_RAYON_MAX_KM: u16 = 5;
/// "Tonight's unsold goods" alerts: radius.
pub const ALERTE_RAYON_MAX_KM: u16 = 2;
/// Points of one kind a receiver accepts from one author per rolling week, whatever the tier
/// they claim (receiver-side guard until scores are verifiable, P0-5).
pub const POINTS_RECUS_SEMAINE_MAX: usize = 12;
/// Live points a receiver keeps from one author.
pub const POINTS_RECUS_ACTIFS_MAX: usize = 30;
/// Verified institutions: points per rolling week and live at once.
pub const INSTITUTION_POINTS_SEMAINE: usize = 10;
pub const INSTITUTION_POINTS_ACTIFS_MAX: usize = 30;
/// A domain verification (`.well-known/tilo.json`) is trusted this long, then re-checked.
pub const INSTITUTION_VERIFICATION_MS: u64 = 30 * 24 * 3600 * 1000;
/// Size of a `tilo.json` file accepted for parsing.
pub const INSTITUTION_JSON_MAX_OCTETS: usize = 64 * 1024;
/// A signer key seen for less than this gets the "new account" banner.
pub const COMPTE_RECENT_MS: u64 = 30 * 24 * 3600 * 1000;

// --- Replies to points, sealed envelopes, passage contacts (points-tilo.md §3.3, §7) ---

/// A reply to a point or a passage message, in characters: text only, no media.
pub const PASSAGE_MESSAGE_MAX_CARACTERES: usize = 500;
/// Messages per rolling week with one passage contact, each way (the receiver drops more).
pub const PASSAGE_MESSAGES_SEMAINE: usize = 10;
/// A passage contact is erased after this, unless the two people meet (signed `Rencontre`).
pub const PASSAGE_DUREE_MS: u64 = 30 * 24 * 3600 * 1000;
/// Passage contacts one device keeps at once (new strangers beyond are refused).
pub const PASSAGES_MAX: usize = 100;
/// "I saw it" reports a lost/found point's author accepts per day, all scanners together.
pub const VUS_PAR_JOUR_MAX: usize = 30;
/// A sealed envelope travels at most this long (carriers and mailboxes drop it after).
pub const ENVELOPPE_DUREE_MS: u64 = 7 * 24 * 3600 * 1000;
/// Size of a sealed envelope's ciphertext.
pub const ENVELOPPE_MAX_OCTETS: usize = 2_048;
/// Proof of work a community mailbox requires (leading zero bits of a blake3 hash): about a
/// second on a phone, so freshly generated keys cannot flood a mailbox.
pub const ENVELOPPE_TRAVAIL_BITS: u32 = 18;
/// My own envelopes waiting for a carrier (outbox).
pub const ENVELOPPES_SORTANTES_MAX: usize = 50;
/// Envelopes one sync request may deposit, and one sync response may hand over.
pub const SYNCHRO_ENVELOPPES_MAX: usize = 50;
/// Envelopes a phone carries for its contacts at once, and per depositor.
pub const ENVELOPPES_PORTEES_MAX: usize = 200;
pub const ENVELOPPES_PAR_DEPOSANT: usize = 20;
/// Fingerprints of envelopes already opened, kept to drop copies arriving by another path.
pub const ENVELOPPES_VUES_MAX: usize = 1_000;

// --- Community mailbox (`noeud` in relay mode, points-tilo.md §7) ---

/// Points one mailbox serves at once, and per author.
pub const BOITE_POINTS_MAX: usize = 5_000;
pub const BOITE_POINTS_PAR_AUTEUR: usize = 30;
/// Envelopes a mailbox keeps per point, and in all.
pub const BOITE_ENVELOPPES_PAR_POINT: usize = 100;
pub const BOITE_ENVELOPPES_MAX: usize = 20_000;
/// Envelopes handed over in one collection.
pub const BOITE_RELEVE_MAX: usize = 200;
/// Validity of a collection proof (replay guard).
pub const BOITE_PREUVE_VALIDITE_MS: u64 = 5 * 60 * 1000;
/// Verifiable score (security brief P0-5): evidence bundle (`Attestations`) an author hands to
/// their contacts. Meetings kept: the oldest and the most recent.
pub const ATTESTATIONS_RENCONTRES_MAX: usize = 64;
pub const ATTESTATIONS_RENCONTRES_ANCIENNES: usize = 16;
/// Sponsorships received carried in a bundle (each with its meeting).
pub const ATTESTATIONS_PARRAINAGES_MAX: usize = 32;
/// Serialized size of one bundle.
pub const ATTESTATIONS_MAX_OCTETS: usize = 24 * 1024;
/// Bundles of other people carried by one sync response (relayed roots, 2-hop requests).
pub const SYNCHRO_ATTESTATIONS_TIERS_MAX: usize = 20;
/// Bundles one request may ask for (`Demande.attestations_de`, graph at 2 hops).
pub const ATTESTATIONS_DEMANDEES_MAX: usize = 16;
/// A held bundle of a non-contact is asked again after this.
pub const ATTESTATIONS_RAFRAICHIR_MS: u64 = 7 * 24 * 3600 * 1000;
/// Jury decisions carried by one sync response, and how old they may be.
pub const SYNCHRO_DECISIONS_MAX: usize = 32;
pub const DECISION_DUREE_MS: u64 = 90 * 24 * 3600 * 1000;
/// Window of the observed activity ("R saw a fresh post from X that day").
pub const ACTIVITE_FENETRE_MS: u64 = 90 * 24 * 3600 * 1000;
/// A received post counts as "fresh" when signed less than this before reception.
pub const ACTIVITE_FRAICHEUR_MS: u64 = 24 * 3600 * 1000;
/// An advanced publication signed further in the future than this is refused.
pub const AVANCE_FUTUR_MAX_MS: u64 = 10 * 60 * 1000;
/// Post ids a requester tells the author it refused for tier reasons (feedback).
pub const SYNCHRO_REFUS_MAX: usize = 64;
/// A post refused for tier reasons is not asked again for this long.
pub const REFUS_RETENTION_MS: u64 = 24 * 3600 * 1000;

/// Random jury (security brief P1-1): size, majority, alternates and widening.
pub const JURY_TAILLE: usize = 5;
pub const JURY_TAILLE_REDUITE: usize = 3;
pub const JURY_SUPPLEANTS: usize = 4;
/// Keys ranked below the cut-off that the clerk may set aside without naming them (conflict
/// with the reporter, probation, unreachable).
pub const JURY_ECARTES_MAX: u8 = 4;
/// Time a juror has to answer, then the next alternate is called.
pub const DELAI_JURE_MS: u64 = 72 * 3600 * 1000;
/// A case without a majority after this is closed "not judged".
pub const DELAI_DOSSIER_MS: u64 = 7 * 24 * 3600 * 1000;
/// The clerk publishes a decision after a random delay up to this (hides the reporter).
pub const DELAI_PUBLICATION_DECISION_MAX_MS: u64 = 12 * 3600 * 1000;
/// Free text of a report or of a requested edit, in characters.
pub const SIGNALEMENT_PRECISION_MAX: usize = 200;
/// Reports from one reporter a juror's device accepts per week (anti-spam).
pub const SIGNALEMENTS_PAR_SEMAINE: usize = 5;
/// Open cases a juror's device accepts at once.
pub const DOSSIERS_OUVERTS_PAR_JURE: usize = 3;
/// Sealed mail: envelopes forwarded per contact per day, per sync response, lifetime, route.
pub const COURRIER_PAR_CONTACT_JOUR: usize = 8;
pub const SYNCHRO_COURRIER_MAX: usize = 16;
/// Bytes of mail per sync response (an envelope may carry a post with its picture).
pub const SYNCHRO_COURRIER_MAX_OCTETS: usize = 512 * 1024;
pub const COURRIER_DUREE_MS: u64 = 7 * 24 * 3600 * 1000;
pub const ROUTE_MAX: usize = 6;

// --- Assembly sessions and the rotating presence QR (points-tilo.md §10) ---

/// Length of an assembly session.
pub const SEANCE_DUREE_MIN_MS: u64 = 10 * 60 * 1000;
pub const SEANCE_DUREE_MAX_MS: u64 = 12 * 3600 * 1000;
/// Rotation step of the presence code, and its bounds, in seconds.
pub const SEANCE_PAS_S: u16 = 30;
pub const SEANCE_PAS_MIN_S: u16 = 10;
pub const SEANCE_PAS_MAX_S: u16 = 120;
/// A ballot is accepted until the end of its token's window plus this (clock drift, walking
/// to the screen): a forwarded photo must be used within about 90 s.
pub const SEANCE_TOLERANCE_MS: u64 = 60 * 1000;
/// Ballots one session accepts.
pub const SEANCE_BULLETINS_MAX: usize = 5_000;
