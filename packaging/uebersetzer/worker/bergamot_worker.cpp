// bergamot-worker – Hilfsprogramm für den Funkloch Übersetzer.
//
// Übersetzt offline mit Bergamot/Marian (mozilla/translations, inference/).
// Angelehnt an src/app/translator_cli.cpp aus mozilla/translations (MPL-2.0).
// Lizenz dieser Datei: MPL-2.0 (wie Bergamot), siehe packaging/uebersetzer/LIZENZEN.txt.
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Aufruf:
//   bergamot-worker --modelle <ordner> [--threads N] [--max-zeichen N] [--max-modelle N]
//
// Protokoll (UTF-8, eine JSON-Zeile je Anfrage auf stdin, eine Antwortzeile auf stdout):
//   {"id":1,"von":"de","nach":"en","text":"…","html":false}
//   → {"id":1,"text":"…"}  oder  {"id":1,"fehler":"…"}
// "id" darf Zahl, Zeichenkette oder null sein und wird unverändert zurückgegeben.
// Endet stdin (EOF), endet das Programm mit Rückgabewert 0.
//
// Modelle: <ordner>/<von>-<nach>/ mit genau einer Datei model.*.bin, einer lex.*.bin
// und entweder vocab.*.spm oder srcvocab.*.spm + trgvocab.*.spm (Dateinamen wie im
// Mozilla-Register). Gibt es kein direktes Paar, wird über Englisch übersetzt
// (<von>-en und en-<nach>).
//
// Kein Netzwerk: Das Programm öffnet nur die Modelldateien und stdin/stdout/stderr.

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <future>
#include <list>
#include <map>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

#include "common/logging.h"
#include "translator/byte_array_util.h"
#include "translator/parser.h"
#include "translator/response.h"
#include "translator/response_options.h"
#include "translator/service.h"

#ifndef BERGAMOT_QUELL_COMMIT
#define BERGAMOT_QUELL_COMMIT "unbekannt"
#endif

namespace fs = std::filesystem;
// Einzeln statt "using namespace": sonst ist "Logger" (marian:: und
// marian::bergamot::) in Marians Makros mehrdeutig (MSVC-Fehler C2872).
using marian::bergamot::AsyncService;
using marian::bergamot::getMemoryBundleFromConfig;
using marian::bergamot::MemoryBundle;
using marian::bergamot::parseOptionsFromString;
using marian::bergamot::Response;
using marian::bergamot::ResponseOptions;
using marian::bergamot::TranslationModel;
using marian::bergamot::validateBinaryModel;

namespace {

const char *const VERSION = "0.1.0";

// ---------------------------------------------------------------------------
// Kleiner JSON-Leser für genau ein flaches Objekt je Zeile. Verschachtelte
// Werte werden geprüft und übersprungen; Zeichenketten werden nach UTF-8
// dekodiert (inklusive \uXXXX mit Ersatzpaaren).

struct Wert {
  enum Art { NICHTS, TEXT, ZAHL, WAHR, FALSCH, ANDERES } art = NICHTS;
  std::string text;  // dekodierte Zeichenkette bzw. Zahl im Original
};

class JsonLeser {
 public:
  explicit JsonLeser(const std::string &s) : s_(s) {}

  // Liest das Objekt; wirft std::runtime_error bei ungültigem JSON.
  std::map<std::string, Wert> objekt() {
    std::map<std::string, Wert> felder;
    leer();
    erwarte('{');
    leer();
    if (guck() == '}') {
      ++p_;
    } else {
      for (;;) {
        leer();
        if (guck() != '"') fehler("Schlüssel erwartet");
        std::string schluessel = zeichenkette();
        leer();
        erwarte(':');
        leer();
        felder[schluessel] = wert(0);
        leer();
        char c = naechstes();
        if (c == ',') continue;
        if (c == '}') break;
        fehler("',' oder '}' erwartet");
      }
    }
    leer();
    if (p_ != s_.size()) fehler("Daten nach dem Objekt");
    return felder;
  }

 private:
  [[noreturn]] void fehler(const char *was) { throw std::runtime_error(std::string("ungültiges JSON: ") + was); }
  char guck() const { return p_ < s_.size() ? s_[p_] : '\0'; }
  char naechstes() {
    if (p_ >= s_.size()) fehler("unerwartetes Ende");
    return s_[p_++];
  }
  void erwarte(char c) {
    if (naechstes() != c) fehler("unerwartetes Zeichen");
  }
  void leer() {
    while (p_ < s_.size() && (s_[p_] == ' ' || s_[p_] == '\t' || s_[p_] == '\r' || s_[p_] == '\n')) ++p_;
  }
  void wort(const char *w) {
    for (const char *c = w; *c; ++c) erwarte(*c);
  }

  Wert wert(int tiefe) {
    if (tiefe > 32) fehler("zu tief verschachtelt");
    Wert w;
    char c = guck();
    if (c == '"') {
      w.art = Wert::TEXT;
      w.text = zeichenkette();
    } else if (c == 't') {
      wort("true");
      w.art = Wert::WAHR;
    } else if (c == 'f') {
      wort("false");
      w.art = Wert::FALSCH;
    } else if (c == 'n') {
      wort("null");
      w.art = Wert::NICHTS;
    } else if (c == '-' || (c >= '0' && c <= '9')) {
      w.art = Wert::ZAHL;
      w.text = zahl();
    } else if (c == '{' || c == '[') {
      char zu = c == '{' ? '}' : ']';
      ++p_;
      leer();
      w.art = Wert::ANDERES;
      if (guck() == zu) {
        ++p_;
        return w;
      }
      for (;;) {
        leer();
        if (c == '{') {
          if (guck() != '"') fehler("Schlüssel erwartet");
          zeichenkette();
          leer();
          erwarte(':');
          leer();
        }
        wert(tiefe + 1);
        leer();
        char n = naechstes();
        if (n == ',') continue;
        if (n == zu) break;
        fehler("Trennzeichen erwartet");
      }
    } else {
      fehler("Wert erwartet");
    }
    return w;
  }

  std::string zahl() {
    size_t start = p_;
    if (guck() == '-') ++p_;
    if (guck() == '0') {
      ++p_;
    } else if (guck() >= '1' && guck() <= '9') {
      while (guck() >= '0' && guck() <= '9') ++p_;
    } else {
      fehler("Zahl erwartet");
    }
    if (guck() == '.') {
      ++p_;
      if (!(guck() >= '0' && guck() <= '9')) fehler("Zahl erwartet");
      while (guck() >= '0' && guck() <= '9') ++p_;
    }
    if (guck() == 'e' || guck() == 'E') {
      ++p_;
      if (guck() == '+' || guck() == '-') ++p_;
      if (!(guck() >= '0' && guck() <= '9')) fehler("Zahl erwartet");
      while (guck() >= '0' && guck() <= '9') ++p_;
    }
    return s_.substr(start, p_ - start);
  }

  unsigned hex4() {
    unsigned v = 0;
    for (int i = 0; i < 4; ++i) {
      char c = naechstes();
      v <<= 4;
      if (c >= '0' && c <= '9') v |= unsigned(c - '0');
      else if (c >= 'a' && c <= 'f') v |= unsigned(c - 'a' + 10);
      else if (c >= 'A' && c <= 'F') v |= unsigned(c - 'A' + 10);
      else fehler("ungültige \\u-Folge");
    }
    return v;
  }

  static void utf8(std::string &out, unsigned cp) {
    if (cp < 0x80) {
      out += char(cp);
    } else if (cp < 0x800) {
      out += char(0xC0 | (cp >> 6));
      out += char(0x80 | (cp & 0x3F));
    } else if (cp < 0x10000) {
      out += char(0xE0 | (cp >> 12));
      out += char(0x80 | ((cp >> 6) & 0x3F));
      out += char(0x80 | (cp & 0x3F));
    } else {
      out += char(0xF0 | (cp >> 18));
      out += char(0x80 | ((cp >> 12) & 0x3F));
      out += char(0x80 | ((cp >> 6) & 0x3F));
      out += char(0x80 | (cp & 0x3F));
    }
  }

  std::string zeichenkette() {
    erwarte('"');
    std::string out;
    for (;;) {
      char c = naechstes();
      if (c == '"') break;
      if (static_cast<unsigned char>(c) < 0x20) fehler("Steuerzeichen in Zeichenkette");
      if (c != '\\') {
        out += c;
        continue;
      }
      char e = naechstes();
      switch (e) {
        case '"': out += '"'; break;
        case '\\': out += '\\'; break;
        case '/': out += '/'; break;
        case 'b': out += '\b'; break;
        case 'f': out += '\f'; break;
        case 'n': out += '\n'; break;
        case 'r': out += '\r'; break;
        case 't': out += '\t'; break;
        case 'u': {
          unsigned cp = hex4();
          if (cp >= 0xD800 && cp <= 0xDBFF) {
            if (naechstes() != '\\' || naechstes() != 'u') fehler("Ersatzpaar unvollständig");
            unsigned lo = hex4();
            if (lo < 0xDC00 || lo > 0xDFFF) fehler("Ersatzpaar ungültig");
            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
          } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
            fehler("Ersatzpaar ungültig");
          }
          utf8(out, cp);
          break;
        }
        default: fehler("ungültige Escape-Folge");
      }
    }
    return out;
  }

  const std::string &s_;
  size_t p_ = 0;
};

// Prüft UTF-8 und zählt Codepunkte; std::nullopt bei ungültigem UTF-8.
std::optional<size_t> utf8Zeichen(const std::string &s) {
  size_t n = 0;
  for (size_t i = 0; i < s.size();) {
    unsigned char c = static_cast<unsigned char>(s[i]);
    size_t len;
    unsigned cp;
    if (c < 0x80) { len = 1; cp = c; }
    else if ((c & 0xE0) == 0xC0) { len = 2; cp = c & 0x1F; }
    else if ((c & 0xF0) == 0xE0) { len = 3; cp = c & 0x0F; }
    else if ((c & 0xF8) == 0xF0) { len = 4; cp = c & 0x07; }
    else return std::nullopt;
    if (i + len > s.size()) return std::nullopt;
    for (size_t k = 1; k < len; ++k) {
      unsigned char f = static_cast<unsigned char>(s[i + k]);
      if ((f & 0xC0) != 0x80) return std::nullopt;
      cp = (cp << 6) | (f & 0x3F);
    }
    // Überlange Kodierungen, Ersatzzeichen-Bereich und > U+10FFFF ablehnen
    if ((len == 2 && cp < 0x80) || (len == 3 && cp < 0x800) || (len == 4 && cp < 0x10000) || cp > 0x10FFFF ||
        (cp >= 0xD800 && cp <= 0xDFFF))
      return std::nullopt;
    i += len;
    ++n;
  }
  return n;
}

std::string jsonText(const std::string &s) {
  std::string out = "\"";
  for (char ch : s) {
    unsigned char c = static_cast<unsigned char>(ch);
    switch (c) {
      case '"': out += "\\\""; break;
      case '\\': out += "\\\\"; break;
      case '\n': out += "\\n"; break;
      case '\r': out += "\\r"; break;
      case '\t': out += "\\t"; break;
      default:
        if (c < 0x20) {
          char buf[8];
          std::snprintf(buf, sizeof buf, "\\u%04x", c);
          out += buf;
        } else {
          out += ch;
        }
    }
  }
  return out + "\"";
}

void antworte(const std::string &id, const char *feld, const std::string &inhalt) {
  std::string zeile = "{\"id\":" + id + ",\"" + feld + "\":" + jsonText(inhalt) + "}\n";
  std::fwrite(zeile.data(), 1, zeile.size(), stdout);
  std::fflush(stdout);
}

// Liest eine Zeile (ohne \n und abschließendes \r). Rückgabe false bei EOF ohne Daten.
// Ist die Zeile länger als maxBytes, wird der Rest verworfen und zuLang gesetzt.
bool leseZeile(std::string &zeile, size_t maxBytes, bool &zuLang) {
  zeile.clear();
  zuLang = false;
  int c;
  bool etwas = false;
  while ((c = std::getc(stdin)) != EOF) {
    etwas = true;
    if (c == '\n') break;
    if (zeile.size() < maxBytes) zeile += static_cast<char>(c);
    else zuLang = true;
  }
  if (!etwas) return false;
  if (!zeile.empty() && zeile.back() == '\r') zeile.pop_back();
  return true;
}

bool sprachcodeOk(const std::string &s) {
  // z. B. de, en, zh-Hans, sr-Latn – keine Pfadzeichen
  if (s.size() < 2 || s.size() > 12) return false;
  for (char c : s)
    if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '-')) return false;
  return s.front() != '-' && s.back() != '-';
}

// ---------------------------------------------------------------------------
// Modelle

struct ModellDateien {
  fs::path modell, shortlist;
  std::vector<fs::path> vokabulare;  // Quelle, Ziel
};

// Sucht die Dateien in <ordner>/<von>-<nach>; std::nullopt wenn der Ordner fehlt,
// std::runtime_error wenn er unvollständig/mehrdeutig ist.
std::optional<ModellDateien> findeModell(const fs::path &basis, const std::string &paar) {
  fs::path ordner = basis / paar;
  std::error_code ec;
  if (!fs::is_directory(ordner, ec)) return std::nullopt;
  std::vector<fs::path> modelle, lex, vocab, srcvocab, trgvocab;
  for (const auto &eintrag : fs::directory_iterator(ordner, ec)) {
    if (!eintrag.is_regular_file(ec)) continue;
    std::string name = eintrag.path().filename().string();
    auto endet = [&](const char *e) {
      size_t n = std::strlen(e);
      return name.size() >= n && name.compare(name.size() - n, n, e) == 0;
    };
    auto beginnt = [&](const char *a) { return name.rfind(a, 0) == 0; };
    if (beginnt("model.") && endet(".bin")) modelle.push_back(eintrag.path());
    else if (beginnt("lex.") && endet(".bin")) lex.push_back(eintrag.path());
    else if (beginnt("vocab.") && endet(".spm")) vocab.push_back(eintrag.path());
    else if (beginnt("srcvocab.") && endet(".spm")) srcvocab.push_back(eintrag.path());
    else if (beginnt("trgvocab.") && endet(".spm")) trgvocab.push_back(eintrag.path());
  }
  if (ec) throw std::runtime_error("Modellordner nicht lesbar: " + paar);
  if (modelle.size() != 1) throw std::runtime_error("Modell " + paar + ": genau eine Datei model.*.bin erwartet");
  if (lex.size() != 1) throw std::runtime_error("Modell " + paar + ": genau eine Datei lex.*.bin erwartet");
  ModellDateien d;
  d.modell = modelle[0];
  d.shortlist = lex[0];
  if (vocab.size() == 1 && srcvocab.empty() && trgvocab.empty()) {
    d.vokabulare = {vocab[0], vocab[0]};
  } else if (vocab.empty() && srcvocab.size() == 1 && trgvocab.size() == 1) {
    d.vokabulare = {srcvocab[0], trgvocab[0]};
  } else {
    throw std::runtime_error("Modell " + paar + ": Vokabular fehlt oder ist mehrdeutig");
  }
  return d;
}

// YAML-Zeichenkette in einfachen Anführungszeichen (Windows-Pfade mit \ bleiben heil).
std::string yamlPfad(const fs::path &p) {
  std::string s = fs::absolute(p).u8string();
  std::string out = "'";
  for (char c : s) {
    if (c == '\'') out += "''";
    else out += c;
  }
  return out + "'";
}

// Einstellungen wie in Firefox (wasm/tests/engine/translations-engine.worker.mjs).
std::string modellKonfiguration(const ModellDateien &d) {
  std::string y;
  y += "models:\n  - " + yamlPfad(d.modell) + "\n";
  y += "vocabs:\n  - " + yamlPfad(d.vokabulare[0]) + "\n  - " + yamlPfad(d.vokabulare[1]) + "\n";
  y += "shortlist:\n  - " + yamlPfad(d.shortlist) + "\n  - false\n";
  y +=
      "beam-size: 1\n"
      "normalize: 1.0\n"
      "word-penalty: 0\n"
      "max-length-break: 128\n"
      "mini-batch-words: 1024\n"
      "workspace: 128\n"
      "max-length-factor: 2.0\n"
      "skip-cost: true\n"
      "quiet: true\n"
      "quiet-translation: true\n"
      "gemm-precision: int8shiftAlphaAll\n"
      "alignment: soft\n";
  // Kein "check-bytearray": Die Shortlist-Prüfsumme nutzt std::hash und stimmt
  // unter MSVC nie (dort anderes std::hash). Größe/Kopf der Shortlist prüft
  // Marian immer, die Modelldatei prüfen wir selbst (validateBinaryModel).
  return y;
}

class Modelle {
 public:
  Modelle(fs::path basis, size_t replikate, size_t maxGeladen)
      : basis_(std::move(basis)), replikate_(replikate), maxGeladen_(std::max<size_t>(1, maxGeladen)) {}

  // nullptr, wenn das Paar nicht installiert ist; wirft bei kaputten Dateien.
  std::shared_ptr<TranslationModel> hole(const std::string &paar) {
    auto it = geladen_.find(paar);
    if (it != geladen_.end()) {
      reihenfolge_.remove(paar);
      reihenfolge_.push_front(paar);
      return it->second;
    }
    auto dateien = findeModell(basis_, paar);
    if (!dateien) return nullptr;
    auto optionen = parseOptionsFromString(modellKonfiguration(*dateien), /*validate=*/false);
    // Dateien im Hauptthread lesen und prüfen (Marian-Fehler werden hier zu Ausnahmen).
    MemoryBundle speicher = getMemoryBundleFromConfig(optionen);
    // Abgeschnittene/kaputte Modelldatei hier erkennen: Marian selbst prüft erst im
    // Rechenthread und reißt dort das ganze Programm mit.
    for (const auto &m : speicher.models)
      if (m.size() == 0 || !validateBinaryModel(m, m.size()))
        throw std::runtime_error("Modell " + paar + ": Modelldatei unvollständig oder kaputt");
    auto modell = std::make_shared<TranslationModel>(optionen, std::move(speicher), replikate_);
    while (geladen_.size() >= maxGeladen_ && !reihenfolge_.empty()) {
      geladen_.erase(reihenfolge_.back());
      reihenfolge_.pop_back();
    }
    geladen_[paar] = modell;
    reihenfolge_.push_front(paar);
    return modell;
  }

 private:
  fs::path basis_;
  size_t replikate_;
  size_t maxGeladen_;
  std::map<std::string, std::shared_ptr<TranslationModel>> geladen_;
  std::list<std::string> reihenfolge_;  // vorne = zuletzt benutzt
};

[[noreturn]] void nutzung(const char *fehler) {
  if (fehler) std::fprintf(stderr, "bergamot-worker: %s\n", fehler);
  std::fprintf(stderr,
               "Aufruf: bergamot-worker --modelle <ordner> [--threads N] [--max-zeichen N] [--max-modelle N]\n"
               "        bergamot-worker --version\n");
  std::exit(2);
}

size_t zahlArgument(const char *name, const char *wert, size_t min, size_t max) {
  char *ende = nullptr;
  unsigned long long v = std::strtoull(wert, &ende, 10);
  if (!ende || *ende != '\0' || v < min || v > max) {
    std::string m = std::string("ungültiger Wert für ") + name;
    nutzung(m.c_str());
  }
  return static_cast<size_t>(v);
}

}  // namespace

int main(int argc, char *argv[]) {
#ifdef _WIN32
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
#endif
  fs::path modellOrdner;
  size_t threads = 1, maxZeichen = 5000, maxModelle = 4;
  for (int i = 1; i < argc; ++i) {
    std::string a = argv[i];
    auto naechstes = [&]() -> const char * {
      if (i + 1 >= argc) nutzung(("Wert fehlt für " + a).c_str());
      return argv[++i];
    };
    if (a == "--modelle") modellOrdner = fs::u8path(naechstes());
    else if (a == "--threads") threads = zahlArgument("--threads", naechstes(), 1, 64);
    else if (a == "--max-zeichen") maxZeichen = zahlArgument("--max-zeichen", naechstes(), 1, 1000000);
    else if (a == "--max-modelle") maxModelle = zahlArgument("--max-modelle", naechstes(), 1, 64);
    else if (a == "--version") {
      std::printf("bergamot-worker %s (mozilla/translations %s)\n", VERSION, BERGAMOT_QUELL_COMMIT);
      return 0;
    } else if (a == "--help" || a == "-h") nutzung(nullptr);
    else nutzung(("unbekanntes Argument " + a).c_str());
  }
  if (modellOrdner.empty()) nutzung("--modelle fehlt");
  std::error_code ec;
  if (!fs::is_directory(modellOrdner, ec)) nutzung("Modellordner gibt es nicht");

  // Marian bricht bei Fehlern sonst mit std::abort() ab; so werden daraus
  // Ausnahmen – aber nur im Hauptthread fangbar (siehe docs/uebersetzer.md).
  marian::setThrowExceptionOnAbort(true);

  AsyncService::Config dienstKonfig;
  dienstKonfig.numWorkers = threads;
  dienstKonfig.cacheSize = 0;
  dienstKonfig.logger.level = "off";
  AsyncService dienst(dienstKonfig);
  Modelle modelle(modellOrdner, threads, maxModelle);

  // JSON-Escapes können ein Zeichen auf 12 Bytes aufblähen (\uXXXX\uXXXX).
  const size_t maxBytes = maxZeichen * 12 + 4096;
  std::string zeile;
  bool zuLang = false;
  while (leseZeile(zeile, maxBytes, zuLang)) {
    std::string id = "null";
    if (zuLang) {
      antworte(id, "fehler", "Anfrage zu lang");
      continue;
    }
    if (zeile.find_first_not_of(" \t") == std::string::npos) continue;  // Leerzeile: keine Antwort
    try {
      auto felder = JsonLeser(zeile).objekt();
      auto feld = [&](const char *n) -> const Wert * {
        auto it = felder.find(n);
        return it == felder.end() ? nullptr : &it->second;
      };
      if (const Wert *w = feld("id")) {
        if (w->art == Wert::TEXT) id = jsonText(w->text);
        else if (w->art == Wert::ZAHL) id = w->text;
        else if (w->art != Wert::NICHTS) throw std::runtime_error("\"id\" muss Zahl oder Text sein");
      }
      const Wert *von = feld("von"), *nach = feld("nach"), *text = feld("text"), *html = feld("html");
      if (!von || von->art != Wert::TEXT || !sprachcodeOk(von->text))
        throw std::runtime_error("\"von\" fehlt oder ist ungültig");
      if (!nach || nach->art != Wert::TEXT || !sprachcodeOk(nach->text))
        throw std::runtime_error("\"nach\" fehlt oder ist ungültig");
      if (!text || text->art != Wert::TEXT) throw std::runtime_error("\"text\" fehlt");
      if (html && html->art != Wert::WAHR && html->art != Wert::FALSCH && html->art != Wert::NICHTS)
        throw std::runtime_error("\"html\" muss true oder false sein");
      auto zeichen = utf8Zeichen(text->text);
      if (!zeichen) throw std::runtime_error("Text ist kein gültiges UTF-8");
      if (*zeichen > maxZeichen)
        throw std::runtime_error("Text zu lang (" + std::to_string(*zeichen) + " Zeichen, höchstens " +
                                 std::to_string(maxZeichen) + ")");
      if (text->text.find('\0') != std::string::npos) throw std::runtime_error("Text enthält Nullzeichen");

      if (von->text == nach->text || text->text.find_first_not_of(" \t\r\n") == std::string::npos) {
        antworte(id, "text", text->text);
        continue;
      }

      ResponseOptions optionen;
      optionen.HTML = html && html->art == Wert::WAHR;
      std::promise<Response> versprechen;
      auto zukunft = versprechen.get_future();
      auto rueckruf = [&versprechen](Response &&r) { versprechen.set_value(std::move(r)); };
      std::string eingabe = text->text;

      std::shared_ptr<TranslationModel> direkt = modelle.hole(von->text + "-" + nach->text);
      if (direkt) {
        dienst.translate(direkt, std::move(eingabe), rueckruf, optionen);
      } else if (von->text != "en" && nach->text != "en") {
        auto erstes = modelle.hole(von->text + "-en");
        if (!erstes) throw std::runtime_error("Modell fehlt: " + von->text + "-en");
        auto zweites = modelle.hole("en-" + nach->text);
        if (!zweites) throw std::runtime_error("Modell fehlt: en-" + nach->text);
        dienst.pivot(erstes, zweites, std::move(eingabe), rueckruf, optionen);
      } else {
        throw std::runtime_error("Modell fehlt: " + von->text + "-" + nach->text);
      }
      Response antwort = zukunft.get();
      antworte(id, "text", antwort.target.text);
    } catch (const std::exception &e) {
      antworte(id, "fehler", e.what());
    }
  }
  return 0;
}
