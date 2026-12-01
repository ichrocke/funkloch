// Schmale C-Schnittstelle zu Xapian für Funkloch Wiki (nur Lesen, plus ein
// Hilfsaufruf für Tests, der einen kleinen Index schreibt).
//
// Regeln:
// - Keine C++-Ausnahme verlässt diese Datei: jeder Aufruf fängt alles und
//   meldet Fehler als Text (char*, mit fx_free freigeben).
// - Rückgaben als Puffer mit Längenangaben (siehe fx_search), damit die
//   Rust-Seite nichts über C++-Typen wissen muss.
//
// Lizenz: wie Xapian GPL-2.0-or-later (siehe crates/funkloch-xapian/Cargo.toml).

#include <xapian.h>

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <new>
#include <string>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#else
#include <unistd.h>
#endif

namespace {

char* dup_string(const std::string& s) {
    char* p = static_cast<char*>(std::malloc(s.size() + 1));
    if (p) {
        std::memcpy(p, s.data(), s.size());
        p[s.size()] = '\0';
    }
    return p;
}

void set_err(char** err, const std::string& msg) {
    if (err) *err = dup_string(msg);
}

// Führt f aus und wandelt jede Ausnahme in einen Fehlertext um.
template <typename F>
bool guarded(char** err, F f) {
    try {
        f();
        return true;
    } catch (const Xapian::Error& e) {
        set_err(err, e.get_description());
    } catch (const std::bad_alloc&) {
        set_err(err, "out of memory");
    } catch (const std::exception& e) {
        set_err(err, e.what());
    } catch (...) {
        set_err(err, "unknown C++ exception");
    }
    return false;
}

void put_u32(std::string& out, std::uint32_t v) {
    for (int i = 0; i < 4; ++i) out.push_back(char((v >> (8 * i)) & 0xFF));
}

void put_u64(std::string& out, std::uint64_t v) {
    for (int i = 0; i < 8; ++i) out.push_back(char((v >> (8 * i)) & 0xFF));
}

void put_str(std::string& out, const std::string& s) {
    put_u32(out, std::uint32_t(s.size()));
    out += s;
}

void put_f64(std::string& out, double d) {
    std::uint64_t bits;
    static_assert(sizeof bits == sizeof d, "double ist 64 Bit");
    std::memcpy(&bits, &d, sizeof bits);
    put_u64(out, bits);
}

// Zerlegt Text so, wie libzim beim Indexieren (TermGenerator mit
// FLAG_CJK_NGRAM, Stemming STEM_ALL, Stoppwörter aus den Metadaten). Ergebnis: die Begriffe, wie sie im
// Index stehen.
std::vector<std::string> query_terms(const std::string& text, const Xapian::Stem* stem,
                                     const Xapian::Stopper* stopper) {
    Xapian::TermGenerator tg;
    tg.set_flags(Xapian::TermGenerator::FLAG_CJK_NGRAM);
    if (stopper) {
        // Stoppwörter stehen nicht im Index (libzim: STOP_ALL) → weglassen.
        tg.set_stopper(stopper);
        tg.set_stopper_strategy(Xapian::TermGenerator::STOP_ALL);
    }
    if (stem) {
        tg.set_stemmer(*stem);
        tg.set_stemming_strategy(Xapian::TermGenerator::STEM_ALL);
    }
    Xapian::Document doc;
    tg.set_document(doc);
    tg.index_text_without_positions(text);
    std::vector<std::string> terms;
    for (Xapian::TermIterator t = doc.termlist_begin(); t != doc.termlist_end(); ++t) {
        terms.push_back(*t);
    }
    return terms;
}

}  // namespace

struct fx_db {
    Xapian::Database db;
    Xapian::Stem stem;
    bool has_stem = false;
    Xapian::SimpleStopper stopper;
    bool has_stopper = false;
};

extern "C" {

void fx_free(char* p) { std::free(p); }

// Öffnet eine Xapian-Datenbank (Glass, eine einzelne Datei), die ab `offset`
// in der Datei liegt (z. B. in einem ZIM-Archiv). Die Datei wird in jedem Fall
// übernommen und beim Schließen bzw. bei einem Fehler geschlossen.
// Unix: `handle` ist ein Dateideskriptor. Windows: ein HANDLE.
fx_db* fx_open(std::int64_t handle, std::uint64_t offset, char** err) {
#ifdef _WIN32
    int fd = _open_osfhandle(static_cast<intptr_t>(handle), _O_RDONLY);
    if (fd < 0) {
        CloseHandle(reinterpret_cast<HANDLE>(static_cast<intptr_t>(handle)));
        set_err(err, "_open_osfhandle failed");
        return nullptr;
    }
    if (_lseeki64(fd, static_cast<__int64>(offset), SEEK_SET) < 0) {
        _close(fd);
        set_err(err, "seek failed");
        return nullptr;
    }
#else
    int fd = static_cast<int>(handle);
    if (fd < 0) {
        set_err(err, "invalid file descriptor");
        return nullptr;
    }
    if (lseek(fd, static_cast<off_t>(offset), SEEK_SET) < 0) {
        close(fd);
        set_err(err, "seek failed");
        return nullptr;
    }
#endif
    fx_db* out = nullptr;
    bool fd_taken = false;
    guarded(err, [&] {
        fx_db* db = new fx_db();
        try {
            fd_taken = true;  // Ab hier gehört fd Xapian (auch bei Fehlern).
            db->db = Xapian::Database(fd);
            // Einmal lesen, damit kaputte Indizes gleich beim Öffnen auffallen.
            (void)db->db.get_doccount();
            (void)db->db.get_metadata("language");
            // Stoppwörter wie bei libzim: eine Zeile je Wort.
            std::string words = db->db.get_metadata("stopwords");
            std::string::size_type at = 0;
            while (at < words.size()) {
                std::string::size_type end = words.find('\n', at);
                if (end == std::string::npos) end = words.size();
                std::string w = words.substr(at, end - at);
                if (!w.empty() && w.back() == '\r') w.pop_back();
                if (!w.empty()) {
                    db->stopper.add(w);
                    db->has_stopper = true;
                }
                at = end + 1;
            }
        } catch (...) {
            delete db;
            throw;
        }
        out = db;
    });
    if (!out && !fd_taken) {
#ifdef _WIN32
        _close(fd);
#else
        close(fd);
#endif
    }
    return out;
}

void fx_close(fx_db* db) {
    char* ignored = nullptr;
    guarded(&ignored, [&] { delete db; });
    fx_free(ignored);
}

// Metadatum des Index (leer, wenn nicht vorhanden). NULL bei Fehler.
char* fx_metadata(fx_db* db, const char* key, char** err) {
    char* out = nullptr;
    guarded(err, [&] { out = dup_string(db->db.get_metadata(key)); });
    return out;
}

// Anzahl der Dokumente; -1 bei Fehler.
std::int64_t fx_doccount(fx_db* db, char** err) {
    std::int64_t n = -1;
    guarded(err, [&] { n = std::int64_t(db->db.get_doccount()); });
    return n;
}

// Stemmer setzen (Sprachcode wie "de" oder Name wie "german"; leer = keiner).
// 1 = gesetzt, 0 = Sprache unbekannt (dann ohne Stemming), -1 = Fehler.
int fx_set_stemmer(fx_db* db, const char* language, char** err) {
    int result = -1;
    guarded(err, [&] {
        db->has_stem = false;
        result = 0;
        if (language && *language) {
            try {
                db->stem = Xapian::Stem(language);
                db->has_stem = true;
                result = 1;
            } catch (const Xapian::InvalidArgumentError&) {
                db->stem = Xapian::Stem();
            }
        }
    });
    return result;
}

// Sucht. `text` ist schon klein geschrieben und ohne Akzente (wie beim
// Indexieren durch libzim). Alle Wörter müssen vorkommen; gibt es so keinen
// Treffer und mehr als ein Wort, wird mit „irgendeines“ gesucht (Bit 0 in
// den Flags der Antwort).
//
// Antwort (*out, *out_len; mit fx_free freigeben), alles little endian:
//   u32 flags, u64 geschätzte Trefferzahl,
//   u32 Anzahl Begriffe, je Begriff: u32 Länge + Bytes,
//   u32 Anzahl Treffer, je Treffer: u32 Länge + Dokumentdaten (Pfad),
//                                   f64 Gewicht, u32 Prozent.
// Rückgabe 0 = gut, -1 = Fehler (*err).
int fx_search(fx_db* db, const char* text, std::uint32_t first, std::uint32_t max,
              double time_limit, char** out, std::size_t* out_len, char** err) {
    std::string buf;
    bool ok = guarded(err, [&] {
        std::vector<std::string> terms =
            query_terms(text ? text : "", db->has_stem ? &db->stem : nullptr,
                        db->has_stopper ? &db->stopper : nullptr);
        std::uint32_t flags = 0;
        Xapian::MSet mset;
        if (!terms.empty()) {
            Xapian::Enquire enquire(db->db);
            if (time_limit > 0) enquire.set_time_limit(time_limit);
            enquire.set_query(Xapian::Query(Xapian::Query::OP_AND, terms.begin(), terms.end()));
            mset = enquire.get_mset(first, max, first + max + 1);
            if (terms.size() > 1 && mset.get_matches_lower_bound() == 0) {
                // Kein Dokument enthält alle Wörter: möglichst viele.
                flags |= 1;
                enquire.set_query(
                    Xapian::Query(Xapian::Query::OP_OR, terms.begin(), terms.end()));
                mset = enquire.get_mset(first, max, first + max + 1);
            }
        }
        put_u32(buf, flags);
        put_u64(buf, terms.empty() ? 0 : std::uint64_t(mset.get_matches_estimated()));
        put_u32(buf, std::uint32_t(terms.size()));
        for (const std::string& t : terms) put_str(buf, t);
        put_u32(buf, terms.empty() ? 0 : std::uint32_t(mset.size()));
        if (!terms.empty()) {
            for (Xapian::MSetIterator m = mset.begin(); m != mset.end(); ++m) {
                put_str(buf, m.get_document().get_data());
                put_f64(buf, m.get_weight());
                put_u32(buf, std::uint32_t(m.get_percent()));
            }
        }
    });
    if (!ok) return -1;
    *out = static_cast<char*>(std::malloc(buf.size() ? buf.size() : 1));
    if (!*out) {
        set_err(err, "out of memory");
        return -1;
    }
    std::memcpy(*out, buf.data(), buf.size());
    *out_len = buf.size();
    return 0;
}

// Nur für Tests: schreibt einen Volltextindex wie libzim (Glass, eine Datei)
// nach `out_file`. `work_dir` ist ein leerer Arbeitsordner, `language` landet
// in den Metadaten (libzim: ISO 639-3, z. B. "deu"), `stemmer` ist die
// Stemmer-Sprache (z. B. "de", leer = keiner). Je Dokument:
// data[i] (Pfad mit Namensraum, z. B. "C/Berlin"), title[i], text[i]
// (klein geschrieben, ohne Akzente). 0 = gut, -1 = Fehler.
int fx_build_test_index(const char* work_dir, const char* out_file, const char* language,
                        const char* stemmer, const char* const* data, const char* const* title,
                        const char* const* text, std::size_t n, char** err) {
    bool ok = guarded(err, [&] {
        Xapian::WritableDatabase wdb(work_dir, Xapian::DB_CREATE_OR_OVERWRITE |
                                                   Xapian::DB_BACKEND_GLASS);
        Xapian::TermGenerator tg;
        tg.set_flags(Xapian::TermGenerator::FLAG_CJK_NGRAM);
        if (stemmer && *stemmer) {
            tg.set_stemmer(Xapian::Stem(stemmer));
            tg.set_stemming_strategy(Xapian::TermGenerator::STEM_ALL);
        }
        for (std::size_t i = 0; i < n; ++i) {
            Xapian::Document doc;
            doc.set_data(data[i]);
            doc.add_value(0, title[i]);
            tg.set_document(doc);
            tg.index_text_without_positions(text[i]);
            wdb.add_document(doc);
        }
        wdb.set_metadata("valuesmap", "title:0;wordcount:1;geo.position:2");
        wdb.set_metadata("kind", "fulltext");
        wdb.set_metadata("data", "fullPath");
        wdb.set_metadata("language", language ? language : "");
        wdb.commit();
        wdb.compact(out_file, Xapian::DBCOMPACT_SINGLE_FILE);
        wdb.close();
    });
    return ok ? 0 : -1;
}

}  // extern "C"
