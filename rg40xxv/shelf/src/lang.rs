//! Languages for the shelf: the menus, notes, titles and messages are written in English in the code
//! and translated at the moment they are drawn, from the table below (French, Dutch, German and
//! Spanish). A string without an entry stays in English. MENU → Language switches; the choice is a
//! setting the backend keeps.

use std::sync::atomic::{AtomicU8, Ordering};

pub static LANG: AtomicU8 = AtomicU8::new(0);
pub const CODES: [&str; 5] = ["en", "fr", "nl", "de", "es"];
pub const NAMES: [&str; 5] = ["English", "Français", "Nederlands", "Deutsch", "Español"];

pub fn set(code: Option<&str>) { LANG.store(CODES.iter().position(|c| Some(*c) == code).unwrap_or(0) as u8, Ordering::Relaxed); }
pub fn code() -> &'static str { CODES[LANG.load(Ordering::Relaxed) as usize] }
pub fn name() -> &'static str { NAMES[LANG.load(Ordering::Relaxed) as usize] }

/// The text in the current language (the English one when there is no translation).
pub fn tr(s: &str) -> std::borrow::Cow<'_, str> {
    let l = LANG.load(Ordering::Relaxed) as usize;
    if l == 0 || s.is_empty() { return std::borrow::Cow::Borrowed(s); }
    // upper-case titles are looked up without their case
    let lower = s.chars().any(|c| c.is_lowercase());
    for (en, tr) in TABLE {
        if *en == s { return std::borrow::Cow::Borrowed(tr[l - 1]); }
        if !lower && en.to_uppercase() == s { return std::borrow::Cow::Owned(tr[l - 1].to_uppercase()); }
    }
    std::borrow::Cow::Borrowed(s)
}

// English, then French, Dutch, German, Spanish
static TABLE: &[(&str, [&str; 4])] = &[
    // the main menu
    ("Menu", ["Menu", "Menu", "Menü", "Menú"]),
    ("Search", ["Rechercher", "Zoeken", "Suchen", "Buscar"]),
    ("find a game by name", ["trouver un jeu par son nom", "een spel op naam zoeken", "ein Spiel nach Namen finden", "buscar un juego por nombre"]),
    ("Look for new games", ["Chercher de nouveaux jeux", "Nieuwe spellen zoeken", "Neue Spiele suchen", "Buscar juegos nuevos"]),
    ("Sort", ["Tri", "Sorteren", "Sortierung", "Orden"]),
    ("A to Z", ["De A à Z", "A tot Z", "A bis Z", "De la A a la Z"]),
    ("Recently played", ["Joués récemment", "Onlangs gespeeld", "Zuletzt gespielt", "Jugados recientemente"]),
    ("Most played", ["Les plus joués", "Meest gespeeld", "Am meisten gespielt", "Más jugados"]),
    ("By console", ["Par console", "Per console", "Nach Konsole", "Por consola"]),
    ("Sound", ["Son", "Geluid", "Ton", "Sonido"]),
    ("ON", ["OUI", "AAN", "AN", "SÍ"]),
    ("OFF", ["NON", "UIT", "AUS", "NO"]),
    ("Room", ["Pièce", "Kamer", "Raum", "Sala"]),
    ("Wi-Fi", ["Wi-Fi", "Wifi", "WLAN", "Wi-Fi"]),
    ("networks", ["réseaux", "netwerken", "Netzwerke", "redes"]),
    ("Shelf", ["Étagère", "Plank", "Regal", "Estante"]),
    ("Brightness", ["Luminosité", "Helderheid", "Helligkeit", "Brillo"]),
    ("Stick light", ["Lumière du stick", "Sticklicht", "Stick-Licht", "Luz del stick"]),
    ("colour, effect", ["couleur, effet", "kleur, effect", "Farbe, Effekt", "color, efecto"]),
    ("Sleep", ["Veille", "Slaapstand", "Ruhezustand", "Suspender"]),
    ("power button wakes", ["le bouton marche réveille", "aan-uitknop wekt", "Power-Taste weckt", "el botón de encendido despierta"]),
    ("System update", ["Mise à jour du système", "Systeemupdate", "Systemupdate", "Actualización del sistema"]),
    ("from a card", ["depuis une carte", "vanaf een kaart", "von einer Karte", "desde una tarjeta"]),
    ("set up", ["à configurer", "instellen", "einrichten", "configurar"]),
    ("connected", ["connecté", "verbonden", "verbunden", "conectado"]),
    ("Get ports", ["Obtenir des ports", "Ports ophalen", "Ports holen", "Obtener ports"]),
    ("PortMaster catalogue", ["catalogue PortMaster", "PortMaster-catalogus", "PortMaster-Katalog", "catálogo PortMaster"]),
    ("Join a game nearby", ["Rejoindre une partie à proximité", "Deelnemen aan een spel dichtbij", "Spiel in der Nähe beitreten", "Unirse a una partida cercana"]),
    ("online play", ["jeu en ligne", "online spelen", "Online-Spiel", "juego en línea"]),
    ("log in", ["se connecter", "inloggen", "anmelden", "iniciar sesión"]),
    ("Bluetooth", ["Bluetooth", "Bluetooth", "Bluetooth", "Bluetooth"]),
    ("controllers, audio", ["manettes, audio", "controllers, audio", "Controller, Audio", "mandos, audio"]),
    ("Copy games over Wi-Fi", ["Copier des jeux par Wi-Fi", "Spellen kopiëren via wifi", "Spiele über WLAN kopieren", "Copiar juegos por Wi-Fi"]),
    ("from any browser", ["depuis un navigateur", "vanuit elke browser", "aus jedem Browser", "desde cualquier navegador"]),
    ("Media", ["Médias", "Media", "Medien", "Multimedia"]),
    ("music, videos, pictures, books", ["musique, vidéos, photos, livres", "muziek, video's, foto's, boeken", "Musik, Videos, Bilder, Bücher", "música, vídeos, fotos, libros"]),
    ("Files", ["Fichiers", "Bestanden", "Dateien", "Archivos"]),
    ("browse the cards", ["parcourir les cartes", "de kaarten doorbladeren", "die Karten durchsuchen", "explorar las tarjetas"]),
    ("Sync saves", ["Synchroniser les sauvegardes", "Saves synchroniseren", "Spielstände synchronisieren", "Sincronizar partidas"]),
    ("with the PC or another console", ["avec le PC ou une autre console", "met de pc of een andere console", "mit dem PC oder einer anderen Konsole", "con el PC u otra consola"]),
    ("Stats & achievements", ["Stats et succès", "Statistieken en prestaties", "Statistiken und Erfolge", "Estadísticas y logros"]),
    ("Language", ["Langue", "Taal", "Sprache", "Idioma"]),
    ("Restart console", ["Redémarrer la console", "Console herstarten", "Konsole neu starten", "Reiniciar la consola"]),
    ("Turn off console", ["Éteindre la console", "Console uitschakelen", "Konsole ausschalten", "Apagar la consola"]),
    ("Restart?", ["Redémarrer ?", "Herstarten?", "Neu starten?", "¿Reiniciar?"]),
    ("Restart the console?", ["Redémarrer la console ?", "De console herstarten?", "Die Konsole neu starten?", "¿Reiniciar la consola?"]),
    ("Turn off?", ["Éteindre ?", "Uitschakelen?", "Ausschalten?", "¿Apagar?"]),
    ("Turn the console off? Wait for the light to stop blinking before unplugging it.", ["Éteindre la console ? Attendez que la lumière cesse de clignoter avant de la débrancher.", "De console uitschakelen? Wacht tot het lampje stopt met knipperen voor je de stekker eruit trekt.", "Die Konsole ausschalten? Warten Sie, bis das Licht nicht mehr blinkt, bevor Sie sie trennen.", "¿Apagar la consola? Espera a que la luz deje de parpadear antes de desconectarla."]),
    // the cartridge menu
    ("Play", ["Jouer", "Spelen", "Spielen", "Jugar"]),
    ("Continue", ["Continuer", "Doorgaan", "Weiter", "Continuar"]),
    ("Start over", ["Recommencer", "Opnieuw beginnen", "Von vorn", "Empezar de nuevo"]),
    ("from the title", ["depuis le titre", "vanaf het titelscherm", "vom Titel", "desde el título"]),
    ("Play online", ["Jouer en ligne", "Online spelen", "Online spielen", "Jugar en línea"]),
    ("host, friends join nearby", ["héberger, les amis rejoignent à proximité", "host, vrienden doen dichtbij mee", "hosten, Freunde treten in der Nähe bei", "anfitrión, los amigos se unen cerca"]),
    ("Host a link cable", ["Héberger un câble link", "Een linkkabel hosten", "Ein Link-Kabel hosten", "Alojar un cable link"]),
    ("trade, battle, 2 players", ["échanger, combattre, 2 joueurs", "ruilen, vechten, 2 spelers", "tauschen, kämpfen, 2 Spieler", "intercambiar, combatir, 2 jugadores"]),
    ("Join a link cable…", ["Rejoindre un câble link…", "Een linkkabel joinen…", "Link-Kabel beitreten…", "Unirse a un cable link…"]),
    ("with this game", ["avec ce jeu", "met dit spel", "mit diesem Spiel", "con este juego"]),
    ("Cheats", ["Codes", "Cheats", "Cheats", "Trucos"]),
    ("codes", ["codes", "codes", "Codes", "códigos"]),
    ("Add to favourites", ["Ajouter aux favoris", "Aan favorieten toevoegen", "Zu Favoriten hinzufügen", "Añadir a favoritos"]),
    ("Remove from favourites", ["Retirer des favoris", "Uit favorieten verwijderen", "Aus Favoriten entfernen", "Quitar de favoritos"]),
    ("Favourites", ["Favoris", "Favorieten", "Favoriten", "Favoritos"]),
    ("Manual", ["Manuel", "Handleiding", "Anleitung", "Manual"]),
    ("read it here", ["à lire ici", "hier lezen", "hier lesen", "léelo aquí"]),
    ("Screenshots", ["Captures d'écran", "Schermafbeeldingen", "Bildschirmfotos", "Capturas"]),
    ("Remove from shelf", ["Retirer de l'étagère", "Van de plank halen", "Vom Regal nehmen", "Quitar del estante"]),
    ("Remove cartridge?", ["Retirer la cartouche ?", "Cartridge verwijderen?", "Modul entfernen?", "¿Quitar el cartucho?"]),
    ("Next page", ["Page suivante", "Volgende pagina", "Nächste Seite", "Página siguiente"]),
    ("Previous page", ["Page précédente", "Vorige pagina", "Vorherige Seite", "Página anterior"]),
    ("Close", ["Fermer", "Sluiten", "Schließen", "Cerrar"]),
    ("Back", ["Retour", "Terug", "Zurück", "Atrás"]),
    ("Next", ["Suivant", "Volgende", "Weiter", "Siguiente"]),
    ("Previous", ["Précédent", "Vorige", "Zurück", "Anterior"]),
    ("Cancel", ["Annuler", "Annuleren", "Abbrechen", "Cancelar"]),
    ("Yes", ["Oui", "Ja", "Ja", "Sí"]),
    ("No", ["Non", "Nee", "Nein", "No"]),
    ("Open", ["Ouvrir", "Openen", "Öffnen", "Abrir"]),
    ("Delete", ["Supprimer", "Verwijderen", "Löschen", "Eliminar"]),
    ("Delete?", ["Supprimer ?", "Verwijderen?", "Löschen?", "¿Eliminar?"]),
    ("Move to…", ["Déplacer vers…", "Verplaatsen naar…", "Verschieben nach…", "Mover a…"]),
    ("Move to", ["Déplacer vers", "Verplaatsen naar", "Verschieben nach", "Mover a"]),
    ("a folder of this card", ["un dossier de cette carte", "een map op deze kaart", "einen Ordner dieser Karte", "una carpeta de esta tarjeta"]),
    ("New folder…", ["Nouveau dossier…", "Nieuwe map…", "Neuer Ordner…", "Nueva carpeta…"]),
    ("New folder", ["Nouveau dossier", "Nieuwe map", "Neuer Ordner", "Nueva carpeta"]),
    ("folder", ["dossier", "map", "Ordner", "carpeta"]),
    ("up", ["remonter", "omhoog", "nach oben", "subir"]),
    ("Done", ["Fait", "Klaar", "Fertig", "Hecho"]),
    // media
    ("Music", ["Musique", "Muziek", "Musik", "Música"]),
    ("Videos", ["Vidéos", "Video's", "Videos", "Vídeos"]),
    ("Pictures", ["Photos", "Foto's", "Bilder", "Fotos"]),
    ("Books", ["Livres", "Boeken", "Bücher", "Libros"]),
    // the consoles row, the shelf
    ("System apps", ["Applications", "Systeemapps", "System-Apps", "Apps del sistema"]),
    ("System", ["Système", "Systeem", "System", "Sistema"]),
    ("All games", ["Tous les jeux", "Alle spellen", "Alle Spiele", "Todos los juegos"]),
    ("games", ["jeux", "spellen", "Spiele", "juegos"]),
    ("Game", ["Jeu", "Spel", "Spiel", "Juego"]),
    ("Search cleared", ["Recherche effacée", "Zoekopdracht gewist", "Suche gelöscht", "Búsqueda borrada"]),
    ("Added to the favourites", ["Ajouté aux favoris", "Toegevoegd aan favorieten", "Zu den Favoriten hinzugefügt", "Añadido a favoritos"]),
    ("Taken out of the favourites", ["Retiré des favoris", "Uit favorieten gehaald", "Aus den Favoriten entfernt", "Quitado de favoritos"]),
    ("Search games (empty clears)", ["Rechercher des jeux (vide pour effacer)", "Spellen zoeken (leeg wist)", "Spiele suchen (leer löscht)", "Buscar juegos (vacío borra)"]),
    // Wi-Fi and the rest
    ("Search again", ["Chercher à nouveau", "Opnieuw zoeken", "Erneut suchen", "Buscar de nuevo"]),
    ("saved", ["enregistré", "opgeslagen", "gespeichert", "guardado"]),
    ("open", ["ouvert", "open", "offen", "abierta"]),
    ("Not connected. Pick your network:", ["Non connecté. Choisissez votre réseau :", "Niet verbonden. Kies je netwerk:", "Nicht verbunden. Wählen Sie Ihr Netzwerk:", "Sin conexión. Elige tu red:"]),
    ("No networks found nearby.", ["Aucun réseau trouvé à proximité.", "Geen netwerken in de buurt gevonden.", "Keine Netzwerke in der Nähe gefunden.", "No se encontraron redes cercanas."]),
    ("Password for", ["Mot de passe pour", "Wachtwoord voor", "Passwort für", "Contraseña de"]),
    ("Opening", ["Ouverture", "Openen", "Öffnen", "Abriendo"]),
    ("Starting", ["Démarrage", "Starten", "Starten", "Iniciando"]),
    ("Moving", ["Déplacement", "Verplaatsen", "Verschieben", "Moviendo"]),
    ("Deleting", ["Suppression", "Verwijderen", "Löschen", "Eliminando"]),
    ("Looking on the cards", ["Recherche sur les cartes", "Zoeken op de kaarten", "Suche auf den Karten", "Buscando en las tarjetas"]),
    ("Opening the manual", ["Ouverture du manuel", "Handleiding openen", "Anleitung öffnen", "Abriendo el manual"]),
    ("never", ["jamais", "nooit", "nie", "nunca"]),
    ("just now", ["à l'instant", "zojuist", "gerade eben", "ahora mismo"]),
    ("never launched", ["jamais lancé", "nooit gestart", "nie gestartet", "nunca iniciado"]),
    ("launched once", ["lancé une fois", "één keer gestart", "einmal gestartet", "iniciado una vez"]),
    ("Dark wood", ["Bois sombre", "Donker hout", "Dunkles Holz", "Madera oscura"]),
    ("Light oak", ["Chêne clair", "Licht eiken", "Helle Eiche", "Roble claro"]),
    ("Brushed metal", ["Métal brossé", "Geborsteld metaal", "Gebürstetes Metall", "Metal cepillado"]),
    ("Black", ["Noir", "Zwart", "Schwarz", "Negro"]),
    ("Holiday red", ["Rouge de fête", "Feestelijk rood", "Festtagsrot", "Rojo festivo"]),
    ("Neon", ["Néon", "Neon", "Neon", "Neón"]),
    ("Bedroom", ["Chambre", "Slaapkamer", "Schlafzimmer", "Dormitorio"]),
    ("Arcade", ["Arcade", "Arcade", "Arcade", "Arcade"]),
    ("Night", ["Nuit", "Nacht", "Nacht", "Noche"]),
    ("Browse covers…", ["Parcourir les jaquettes…", "Covers bekijken…", "Cover durchsuchen…", "Explorar carátulas…"]),
    ("Browse backgrounds…", ["Parcourir les fonds…", "Achtergronden bekijken…", "Hintergründe durchsuchen…", "Explorar fondos…"]),
    ("Use as the background", ["Utiliser comme fond", "Als achtergrond gebruiken", "Als Hintergrund verwenden", "Usar como fondo"]),
    ("Covers", ["Jaquettes", "Covers", "Cover", "Carátulas"]),
    ("Backgrounds", ["Fonds", "Achtergronden", "Hintergründe", "Fondos"]),
    ("Cover set", ["Jaquette changée", "Cover ingesteld", "Cover gesetzt", "Carátula cambiada"]),
    ("Background set", ["Fond changé", "Achtergrond ingesteld", "Hintergrund gesetzt", "Fondo cambiado"]),
    ("Asking SteamGridDB", ["Demande à SteamGridDB", "SteamGridDB vragen", "SteamGridDB wird gefragt", "Consultando SteamGridDB"]),
    ("Setting the background", ["Changement du fond", "Achtergrond instellen", "Hintergrund wird gesetzt", "Cambiando el fondo"]),
    ("SteamGridDB has nothing here. Try renaming the game.", ["SteamGridDB n'a rien ici. Essayez de renommer le jeu.", "SteamGridDB heeft hier niets. Probeer het spel te hernoemen.", "SteamGridDB hat hier nichts. Versuche, das Spiel umzubenennen.", "SteamGridDB no tiene nada aquí. Prueba a renombrar el juego."]),
    ("Download all art", ["Télécharger toutes les images", "Alle afbeeldingen downloaden", "Alle Bilder herunterladen", "Descargar todas las imágenes"]),
    ("complete", ["complet", "compleet", "vollständig", "completo"]),
    ("songs", ["morceaux", "nummers", "Titel", "canciones"]),
    ("Nothing playing", ["Rien en lecture", "Niets speelt", "Nichts läuft", "Nada sonando"]),
    ("No song matches.", ["Aucun morceau ne correspond.", "Geen nummer gevonden.", "Kein Titel passt.", "Ninguna canción coincide."]),
    ("A play · < > seek · L1 R1 track · X folder · Y search · B back", ["A lecture · < > avancer · L1 R1 piste · X dossier · Y chercher · B retour", "A spelen · < > spoelen · L1 R1 nummer · X map · Y zoeken · B terug", "A Wiedergabe · < > spulen · L1 R1 Titel · X Ordner · Y suchen · B zurück", "A reproducir · < > avanzar · L1 R1 pista · X carpeta · Y buscar · B volver"]),
    ("NOW PLAYING", ["EN LECTURE", "NU SPEELT", "LÄUFT GERADE", "SONANDO"]),
    ("Pause", ["Pause", "Pauze", "Pause", "Pausa"]),
    ("Resume", ["Reprendre", "Hervatten", "Weiter", "Reanudar"]),
    ("Open the player", ["Ouvrir le lecteur", "Speler openen", "Player öffnen", "Abrir el reproductor"]),
    ("the songs, the record", ["les morceaux, le disque", "de nummers, de plaat", "die Titel, die Platte", "las canciones, el disco"]),
    ("Stop the music", ["Arrêter la musique", "Muziek stoppen", "Musik stoppen", "Parar la música"]),
];
