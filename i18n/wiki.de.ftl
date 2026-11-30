# Funkloch Wiki – deutsche Texte der Weboberfläche (Fluent-Format, https://projectfluent.org)
#
# Regeln für Texte: „Du“-Form, kurze Sätze, einfache Wörter (wie i18n/de.ftl).
# Neue Sprachen: Datei kopieren (z. B. wiki.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.

## Allgemein

wiki-name = Funkloch Wiki
wiki-page-title = { $title } – Funkloch Wiki
decimal-separator = ,
group-separator = .

size-bytes = { $value } Byte
size-kb = { $value } KB
size-mb = { $value } MB
size-gb = { $value } GB
size-tb = { $value } TB

## Kopfleiste

search-label = Titel suchen
search-placeholder = Titel suchen, z. B. Berlin
search-button = Suchen
search-suggestions = Vorschläge
nav-overview = Übersicht
nav-overview-hint = Zurück zur Übersicht

## Startseite

home-title = Deine Archive
home-intro = Wähle ein Archiv oder suche oben nach einem Titel. Alles kommt von diesem Gerät, auch ohne Internet.
home-empty = Es ist noch kein Inhalt geladen.
home-empty-hint = Installiere im Funkloch-Launcher unter „Katalog“ ein Inhaltspaket, zum Beispiel Wikipedia. Starte Funkloch Wiki danach neu.
book-open = Hauptseite
book-random = Zufallsartikel
book-articles = { $count } Artikel
book-date = Stand { $date }
book-license = Lizenz: { $license }
book-license-unknown = Lizenz: siehe Angaben im Archiv
book-attribution-wikimedia = Inhalte: { $project }-Autorinnen und -Autoren
book-source = Quelle: { $source }
book-failed-title = Nicht lesbar
book-failed = „{ $file }“: { $reason }

## Suche

search-title = Suche: „{ $query }“
search-count = { $count ->
        [0] Kein Titel beginnt mit „{ $query }“.
        [one] Ein Titel beginnt mit „{ $query }“.
       *[other] { $count } Titel beginnen mit „{ $query }“.
    }
search-count-many = Viele Titel beginnen mit „{ $query }“. Hier sind die ersten { $count }.
search-more = Gib mehr Buchstaben ein, dann wird die Liste kürzer.
search-hint = Gesucht wird in den Anfängen der Artikeltitel. Eine Suche im ganzen Text gibt es noch nicht.
search-empty-query = Gib oben einen Titel ein.
search-redirect = weiter zu „{ $target }“
search-redirect-short = → { $target }
random-none = In diesem Archiv wurde kein Artikel gefunden.

## Artikelansicht

viewer-frame-title = Artikel
viewer-license = { $attribution } · Lizenz: { $license }

## Fehlerseiten

not-found-title = Nicht gefunden
not-found-text = Diese Seite gibt es in diesem Archiv nicht.
bad-request-title = Ungültige Anfrage
bad-request-text = Diese Anfrage kann Funkloch Wiki nicht beantworten.
bad-host-title = Zugriff abgelehnt
bad-host-text = Funkloch Wiki antwortet nur unter der Adresse, die der Launcher geöffnet hat.
server-error-title = Fehler
server-error-text = Dieser Eintrag lässt sich nicht lesen. { $reason }
back-home = Zur Übersicht

## Fuß

footer-local = Funkloch Wiki { $version } · läuft auf diesem Gerät, ohne Internet

## Fehler beim Lesen eines Archivs

zim-error-io = Die Datei lässt sich nicht lesen.
zim-error-not-zim = Das ist keine ZIM-Datei.
zim-error-too-old = Dieses Archiv ist zu alt. Lade im Katalog eine neuere Version.
zim-error-corrupt = Die Datei ist beschädigt oder unvollständig. Lade sie im Katalog neu.
zim-error-not-found = Der Eintrag fehlt im Archiv.

## Sprachen (ISO 639-3, wie in den ZIM-Metadaten)

lang-deu = Deutsch
lang-eng = Englisch
lang-fra = Französisch
lang-spa = Spanisch
lang-ita = Italienisch
lang-nld = Niederländisch
lang-pol = Polnisch
lang-por = Portugiesisch
lang-rus = Russisch
lang-ukr = Ukrainisch
lang-bel = Belarussisch
lang-tur = Türkisch
lang-ara = Arabisch
lang-fas = Persisch
lang-dan = Dänisch
lang-swe = Schwedisch
lang-nor = Norwegisch
lang-fin = Finnisch
lang-ces = Tschechisch
lang-hun = Ungarisch
lang-ell = Griechisch
lang-ron = Rumänisch
lang-hrv = Kroatisch
lang-srp = Serbisch
lang-bul = Bulgarisch
lang-zho = Chinesisch
lang-jpn = Japanisch
lang-kor = Koreanisch
lang-vie = Vietnamesisch
lang-mul = mehrsprachig
