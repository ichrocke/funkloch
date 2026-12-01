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

search-label = Im Wiki suchen
search-placeholder = Suchen
search-button = Suchen
search-suggestions = Vorschläge
nav-overview = Übersicht
nav-overview-hint = Zurück zur Übersicht

## Startseite

home-title = Deine Archive
home-intro = Wähle ein Archiv oder suche oben nach einem Begriff. Alles kommt von diesem Gerät, auch ohne Internet.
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
book-fulltext = Suche im ganzen Text
book-fulltext-broken = Suchindex nicht lesbar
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
search-hint = Gesucht wird in den Anfängen der Artikeltitel. Für die Suche im ganzen Text fehlt diesem Archiv der Suchindex.
search-hint-titles-only = Gesucht wird in den Anfängen der Artikeltitel.
search-hint-not-built-in = Gesucht wird in den Anfängen der Artikeltitel. Die Suche im ganzen Text ist in dieser Ausgabe von Funkloch Wiki nicht enthalten.
search-hint-index-broken = Gesucht wird in den Anfängen der Artikeltitel. Der Suchindex des Archivs lässt sich nicht lesen. Lade das Archiv im Katalog neu.
search-hint-fulltext = Groß- und Kleinschreibung ist egal. Gefunden werden auch andere Formen eines Wortes, zum Beispiel „Haus“ und „Häuser“.
search-section-titles = Artikel mit diesem Titel
search-all-titles = Alle Titel, die so beginnen
search-section-text = Im Text gefunden
search-text-count = Etwa { $count } Artikel passen.
search-text-none = Kein Artikel enthält „{ $query }“.
search-text-partial = Kein Artikel enthält alle Wörter. Hier sind Artikel mit einigen davon.
search-text-failed = In einem Archiv ging die Suche im Text schief. Treffer daraus fehlen.
search-previous = Vorige Treffer
search-next = Weitere Treffer
search-pages = Seiten
search-empty-query = Gib oben einen Titel ein.
search-redirect = weiter zu „{ $target }“
search-redirect-short = → { $target }
random-none = In diesem Archiv wurde kein Artikel gefunden.

## Artikelansicht

viewer-frame-title = Artikel
viewer-license = { $attribution } · Lizenz: { $license }
viewer-style-original = Original-Darstellung
viewer-style-original-title = Artikel so zeigen, wie das Archiv ihn liefert (ohne Funkloch-Farben und -Schriften)
viewer-style-adapted = Funkloch-Darstellung
viewer-style-adapted-title = Artikel wieder in Funkloch-Farben und -Schriften zeigen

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
footer-license = Lizenz: GPL

## Lizenzseite

license-title = Lizenz
license-lead = Funkloch Wiki ist freie Software unter der GNU General Public License, Version 3 oder neuer (GPL-3.0-or-later).
license-why = Warum GPL? Für die Suche im ganzen Text liest Funkloch Wiki den Suchindex der Kiwix-Archive. Den kann nur die Bibliothek Xapian lesen (hier Version { $xapian }), und Xapian steht unter der GPL. Ein Programm mit Xapian darf deshalb nur unter der GPL weitergegeben werden.
license-own-code = Der eigene Quellcode von Funkloch Wiki steht zusätzlich unter MIT oder Apache-2.0. Der Launcher und die anderen Funkloch-Module enthalten kein Xapian und bleiben unter MIT oder Apache-2.0.
license-source = Den vollständigen Quellcode gibt es kostenlos unter github.com/ichrocke/funkloch (Funkloch Wiki { $version }, Stand { $commit }), die Quellen von Xapian liegen dort in crates/funkloch-xapian/vendor. Die Datei QUELLCODE.txt neben dem Programm nennt dasselbe.
license-others = Die Lizenztexte aller eingebauten Bibliotheken stehen in THIRD-PARTY-LICENSES.txt neben dem Programm. Die Inhalte der Archive haben eigene Lizenzen (siehe Übersicht).
license-gpl-text = Text der GPL lesen
license-fonts = Schriften: Barlow, Barlow Condensed (© The Barlow Project Authors) und JetBrains Mono (© The JetBrains Mono Project Authors), beide unter der SIL Open Font License 1.1. Lizenztexte:
license-lead-no-xapian = Diese Ausgabe von Funkloch Wiki enthält Xapian nicht (keine Suche im ganzen Text) und steht unter MIT oder Apache-2.0.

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
