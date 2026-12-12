//! Shared translations: languages, score tiers, publication kinds, votations.
//! Order of the translations: it, de, gsw, en, es. See `super` for the conventions.

use super::Entree;

pub const TEXTES: &[Entree] = &[
    ("Langue de l'interface", ["Lingua dell'interfaccia", "Sprache der Oberfläche", "Sprooch vo de Oberflächi", "Interface language", "Idioma de la interfaz"]),
    ("Langues du fil", ["Lingue del flusso", "Sprachen im Feed", "Sprooche im Feed", "Feed languages", "Idiomas del muro"]),
    ("Toutes les langues", ["Tutte le lingue", "Alle Sprachen", "Alli Sprooche", "All languages", "Todos los idiomas"]),
    ("Langue de la publication", ["Lingua della pubblicazione", "Sprache des Beitrags", "Sprooch vom Biitrag", "Language of the post", "Idioma de la publicación"]),
    // Score tiers
    ("En sursis", ["In prova", "Auf Bewährung", "Uf Bewährig", "On probation", "En periodo de prueba"]),
    ("Pousse", ["Germoglio", "Spross", "Schössling", "Sprout", "Brote"]),
    ("Jeune tilleul", ["Giovane tiglio", "Junge Linde", "Jungi Linde", "Young linden", "Tilo joven"]),
    ("Tilleul", ["Tiglio", "Linde", "Linde", "Linden", "Tilo"]),
    ("Grand tilleul", ["Grande tiglio", "Grosse Linde", "Grossi Linde", "Great linden", "Gran tilo"]),
    // Publication kinds
    ("Type de publication", ["Tipo di pubblicazione", "Art des Beitrags", "Art vom Biitrag", "Kind of publication", "Tipo de publicación"]),
    ("Post", ["Post", "Beitrag", "Biitrag", "Post", "Publicación"]),
    ("Discussion", ["Discussione", "Diskussion", "Diskussion", "Discussion", "Debate"]),
    ("Article", ["Articolo", "Artikel", "Artikel", "Article", "Artículo"]),
    ("Votation", ["Votazione", "Abstimmung", "Abstimmig", "Votation", "Votación"]),
    ("Réponse dans une discussion", ["Risposta in una discussione", "Antwort in einer Diskussion", "Antwort inere Diskussion", "Reply in a discussion", "Respuesta en un debate"]),
    ("Titre", ["Titolo", "Titel", "Titel", "Title", "Título"]),
    ("Lancez la discussion : votre question ou votre idée.", ["Avvia la discussione: la tua domanda o la tua idea.", "Starten Sie die Diskussion: Ihre Frage oder Idee.", "Fang d Diskussion aa: dini Frog oder dini Idee.", "Start the discussion: your question or your idea.", "Abre el debate: tu pregunta o tu idea."]),
    ("Votre article…", ["Il tuo articolo…", "Ihr Artikel…", "Din Artikel…", "Your article…", "Tu artículo…"]),
    ("Votre question au groupe choisi", ["La tua domanda al gruppo scelto", "Ihre Frage an die gewählte Gruppe", "Dini Frog a di uusgwählt Gruppe", "Your question to the chosen group", "Tu pregunta al grupo elegido"]),
    ("Réponse possible {0}", ["Risposta possibile {0}", "Antwortmöglichkeit {0}", "Mögligi Antwort {0}", "Option {0}", "Opción {0}"]),
    ("Durée", ["Durata", "Dauer", "Duur", "Duration", "Duración"]),
    ("{0} jour", ["{0} giorno", "{0} Tag", "{0} Tag", "{0} day", "{0} día"]),
    ("{0} jours", ["{0} giorni", "{0} Tage", "{0} Täg", "{0} days", "{0} días"]),
    ("Ouvrir la discussion", ["Apri la discussione", "Diskussion eröffnen", "Diskussion uftue", "Open the discussion", "Abrir el debate"]),
    ("Publier l'article", ["Pubblica l'articolo", "Artikel veröffentlichen", "Artikel veröffentliche", "Publish the article", "Publicar el artículo"]),
    ("Lancer la votation", ["Avvia la votazione", "Abstimmung starten", "Abstimmig starte", "Start the votation", "Lanzar la votación"]),
    ("Publié : {0}.", ["Pubblicato: {0}.", "Veröffentlicht: {0}.", "Veröffentlicht: {0}.", "Published: {0}.", "Publicado: {0}."]),
    ("Débloqué au palier « {0} » : encore {1} points. On peut plus quand on fait bien.", [
        "Si sblocca al livello «{0}»: mancano {1} punti. Chi agisce bene può fare di più.",
        "Ab der Stufe «{0}» freigeschaltet: noch {1} Punkte. Wer es gut macht, darf mehr.",
        "Ab de Stuefe «{0}» freigschaltet: no {1} Pünkt. Wer s guet macht, darf meh.",
        "Unlocked at the “{0}” tier: {1} points to go. You can do more when you do well.",
        "Se desbloquea en el nivel «{0}»: faltan {1} puntos. Quien lo hace bien puede hacer más.",
    ]),
    ("Quota atteint : {0} par semaine à votre palier.", ["Quota raggiunta: {0} a settimana al tuo livello.", "Kontingent erreicht: {0} pro Woche auf Ihrer Stufe.", "Kontingent erreicht: {0} pro Wuche uf dinere Stuefe.", "Quota reached: {0} a week at your tier.", "Cupo alcanzado: {0} por semana en tu nivel."]),
    ("Encore {0} sur {1} cette semaine. À utiliser avec réflexion.", ["Ancora {0} su {1} questa settimana. Da usare con giudizio.", "Noch {0} von {1} diese Woche. Mit Bedacht nutzen.", "No {0} vo {1} die Wuche. Mit Bedacht bruuche.", "{0} of {1} left this week. Use them thoughtfully.", "Quedan {0} de {1} esta semana. Úsalos con cabeza."]),
    // Discussions and articles
    ("{0} réponse", ["{0} risposta", "{0} Antwort", "{0} Antwort", "{0} reply", "{0} respuesta"]),
    ("{0} réponses", ["{0} risposte", "{0} Antworten", "{0} Antworte", "{0} replies", "{0} respuestas"]),
    ("Vous", ["Tu", "Sie", "Du", "You", "Tú"]),
    ("Votre réponse…", ["La tua risposta…", "Ihre Antwort…", "Dini Antwort…", "Your reply…", "Tu respuesta…"]),
    ("Répondre", ["Rispondi", "Antworten", "Antworte", "Reply", "Responder"]),
    ("Lire la suite", ["Continua a leggere", "Weiterlesen", "Wiiterläse", "Read more", "Seguir leyendo"]),
    ("Réduire", ["Riduci", "Einklappen", "Zueklappe", "Show less", "Mostrar menos"]),
    // Votations
    ("{0} votant", ["{0} votante", "{0} Stimme", "{0} Stimm", "{0} voter", "{0} votante"]),
    ("{0} votants", ["{0} votanti", "{0} Stimmen", "{0} Stimme", "{0} voters", "{0} votantes"]),
    ("Votation close · {0}", ["Votazione chiusa · {0}", "Abstimmung beendet · {0}", "Abstimmig fertig · {0}", "Votation closed · {0}", "Votación cerrada · {0}"]),
    ("Ouverte jusqu'au {0} · {1}", ["Aperta fino al {0} · {1}", "Offen bis {0} · {1}", "Offe bis {0} · {1}", "Open until {0} · {1}", "Abierta hasta el {0} · {1}"]),
    ("Votre bulletin manque dans le résultat signé par l'auteur : il n'a pas été compté.", [
        "La tua scheda manca nel risultato firmato dall'autore: non è stata contata.",
        "Ihr Stimmzettel fehlt im signierten Ergebnis der Autorin oder des Autors: Er wurde nicht gezählt.",
        "Din Stimmzettel fählt im signierte Resultat vom Autor: Er isch nöd zellt worde.",
        "Your ballot is missing from the author's signed result: it was not counted.",
        "Tu papeleta falta en el resultado firmado por el autor: no se ha contado.",
    ]),
    ("Les résultats s'affichent à la clôture : chacun vote sans suivre la foule.", [
        "I risultati appaiono alla chiusura: ognuno vota senza seguire la folla.",
        "Die Ergebnisse erscheinen beim Abschluss: Alle stimmen ab, ohne der Masse zu folgen.",
        "D Resultat chömed erscht am Schluss: Jedi und jede stimmt ab, ohni em Huufe nochezlaufe.",
        "Results appear when it closes: everyone votes without following the crowd.",
        "Los resultados aparecen al cierre: cada cual vota sin seguir a la multitud.",
    ]),
];
