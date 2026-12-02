// Funkloch Sprache – Oberfläche (ohne Bibliotheken, strenge CSP).
// Diktieren: Mikrofon nur im sicheren Kontext (am Rechner selbst); sonst
// Datei/Aufnahme-App. Der Browser wandelt Audio selbst in 16-kHz-WAV
// (decodeAudioData + OfflineAudioContext, beides ohne sicheren Kontext);
// gelingt das nicht, geht die Datei unverändert an den Server.
// Vorlesen: Text in Stücke (Sätze, höchstens ~400 Zeichen), jedes Stück als WAV
// holen und nacheinander abspielen (das nächste wird schon geholt).
"use strict";
(() => {
  const T = JSON.parse(document.getElementById("texte").textContent);
  const F = T._faehigkeiten;
  const KOPF = { "X-Funkloch-Sprache": "1" };
  const $ = (id) => document.getElementById(id);
  const t = (k, args) => {
    let s = T[k] || k;
    for (const [a, v] of Object.entries(args || {})) s = s.split("{$" + a + "}").join(String(v));
    return s;
  };
  const zahl = (x, n) => x.toLocaleString(document.documentElement.lang || "de", { minimumFractionDigits: n, maximumFractionDigits: n });
  if (T._debug) {
    const m = location.search.match(/schema=(hell|dunkel)/);
    if (m) document.documentElement.dataset.schema = m[1];
  }

  // ---------------------------------------------------------------- Meldungen
  const zustandEl = $("zustand");
  function zustand(text, warn, detail) {
    zustandEl.textContent = "";
    if (!text) { zustandEl.hidden = true; return; }
    const p = document.createElement("p");
    p.textContent = text;
    zustandEl.appendChild(p);
    if (detail) {
      const d = document.createElement("details");
      const s = document.createElement("summary");
      s.textContent = t("fehler-details");
      const pre = document.createElement("pre");
      pre.textContent = detail;
      d.append(s, pre);
      zustandEl.appendChild(d);
    }
    zustandEl.classList.toggle("warnung", !!warn);
    zustandEl.hidden = false;
  }
  async function fehlerAus(r) {
    try {
      const j = await r.json();
      return { text: j.fehler || t("fehler-anfrage"), detail: j.detail || "" };
    } catch (_) {
      return { text: t("fehler-netz"), detail: "HTTP " + r.status };
    }
  }
  const unbrauchbar = (F.unbrauchbar || []).map((u) => u.datei + ": " + u.grund).join("\n");
  if (unbrauchbar) zustand(t("sp-unbrauchbar"), true, unbrauchbar);

  // ---------------------------------------------------------------- Diktieren
  const SE = F.spracheingabe;
  const sttStatus = $("stt-status");
  const sttText = $("stt-text");
  let beschaeftigt = false;
  let aufnahme = null;
  if (!SE.bereit) {
    $("stt-leer-text").textContent = SE.programm ? t("sp-stt-leer") : t("sp-stt-programm-fehlt");
    $("stt-leer").hidden = false;
  } else {
    $("stt-arbeit").hidden = false;
    const sprache = $("stt-sprache");
    sprache.add(new Option(t("sp-automatisch"), "auto"));
    for (const s of SE.sprachen) sprache.add(new Option(s.name, s.code));
    sprache.value = SE.sprachen.some((s) => s.code === document.documentElement.lang) ? document.documentElement.lang : "auto";
    const modell = $("stt-modell");
    const std = SE.standard ? t("sp-stufe-" + SE.standard) : "";
    modell.add(new Option(t("sp-modell-auto", { stufe: std }), "auto"));
    const stufen = new Set();
    for (const m of SE.modelle) {
      if (stufen.has(m.stufe)) continue;
      stufen.add(m.stufe);
      const o = new Option(t("sp-stufe-" + m.stufe) + " – " + m.mb + " MB", m.stufe);
      o.disabled = !m.erlaubt;
      if (!m.erlaubt) o.textContent += " (" + t("sp-nur-am-rechner") + ")";
      modell.add(o);
    }
    if (modell.options.length <= 2) modell.closest("label").hidden = true;
  }

  const MAX_BYTES = SE.max_mb * 1024 * 1024;
  const mikro = window.isSecureContext && navigator.mediaDevices && navigator.mediaDevices.getUserMedia && window.MediaRecorder;
  if (SE.bereit) {
    if (mikro) $("aufnehmen").hidden = false;
    else $("mikro-hinweis").hidden = false;
    if (!mikro) $("datei-text").textContent = t("sp-datei-aufnahme");
  }

  function sttSperren(an) {
    beschaeftigt = an;
    $("datei").disabled = an;
    $("datei-knopf").classList.toggle("aus", an);
    if (!aufnahme) $("aufnehmen").disabled = an;
  }

  // Aufnahme mit dem Mikrofon (nur im sicheren Kontext)
  const uhr = $("uhr");
  $("aufnehmen").addEventListener("click", async () => {
    if (aufnahme) { aufnahme.stop(); return; }
    if (beschaeftigt) return;
    zustand("");
    let strom;
    try {
      strom = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
    } catch (e) {
      zustand(e && e.name === "NotAllowedError" ? t("sp-mikro-verweigert") : t("sp-mikro-fehlt"), true, e && e.message);
      return;
    }
    const teile = [];
    const rec = new MediaRecorder(strom);
    const beginn = Date.now();
    rec.ondataavailable = (e) => { if (e.data && e.data.size) teile.push(e.data); };
    const tick = setInterval(() => {
      const s = Math.floor((Date.now() - beginn) / 1000);
      uhr.textContent = Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
      if (s >= SE.max_sekunden) rec.stop();
    }, 250);
    rec.onstop = () => {
      clearInterval(tick);
      strom.getTracks().forEach((tr) => tr.stop());
      aufnahme = null;
      $("aufnehmen").classList.remove("laeuft");
      $("aufnehmen-text").textContent = t("sp-aufnehmen");
      uhr.hidden = true;
      const blob = new Blob(teile, { type: rec.mimeType || "audio/webm" });
      if (blob.size) verarbeiten(blob);
    };
    aufnahme = rec;
    rec.start(1000);
    uhr.textContent = "0:00";
    uhr.hidden = false;
    $("aufnehmen").classList.add("laeuft");
    $("aufnehmen-text").textContent = t("sp-aufnahme-stopp");
    sttStatus.textContent = t("sp-nimmt-auf");
  });

  $("datei").addEventListener("change", (e) => {
    const f = e.target.files && e.target.files[0];
    e.target.value = "";
    if (f) verarbeiten(f);
  });

  // 16-bit-WAV aus Mono-Werten
  function wav(werte, rate) {
    const b = new ArrayBuffer(44 + werte.length * 2);
    const v = new DataView(b);
    const str = (o, s) => { for (let i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); };
    str(0, "RIFF"); v.setUint32(4, 36 + werte.length * 2, true); str(8, "WAVEfmt ");
    v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
    v.setUint32(24, rate, true); v.setUint32(28, rate * 2, true); v.setUint16(32, 2, true);
    v.setUint16(34, 16, true); str(36, "data"); v.setUint32(40, werte.length * 2, true);
    for (let i = 0; i < werte.length; i++) {
      const x = Math.max(-1, Math.min(1, werte[i]));
      v.setInt16(44 + i * 2, x < 0 ? x * 32768 : x * 32767, true);
    }
    return new Blob([b], { type: "audio/wav" });
  }

  // Audio im Browser dekodieren und auf 16 kHz mono bringen.
  async function zuWav16(blob) {
    const AC = window.AudioContext || window.webkitAudioContext;
    const OAC = window.OfflineAudioContext || window.webkitOfflineAudioContext;
    if (!AC || !OAC) throw new Error("Web Audio fehlt");
    const daten = await blob.arrayBuffer();
    const ac = new AC();
    let ton;
    try {
      ton = await new Promise((ok, err) => {
        const p = ac.decodeAudioData(daten, ok, err);
        if (p && p.then) p.then(ok, err);
      });
    } finally {
      if (ac.close) ac.close();
    }
    if (ton.duration > SE.max_sekunden) return { zuLang: true };
    const n = Math.max(1, Math.ceil(ton.duration * 16000));
    const off = new OAC(1, n, 16000);
    const q = off.createBufferSource();
    q.buffer = ton;
    q.connect(off.destination);
    q.start();
    const r = await off.startRendering();
    return { blob: wav(r.getChannelData(0), 16000) };
  }

  async function verarbeiten(blob) {
    if (beschaeftigt) return;
    zustand("");
    sttSperren(true);
    sttStatus.textContent = t("status-umwandeln");
    try {
      let body = null, typ = "audio/wav";
      try {
        const r = await zuWav16(blob);
        if (r.zuLang) { zustand(t("fehler-audio-lang", { min: Math.round(SE.max_sekunden / 60) }), true); return; }
        body = r.blob;
      } catch (_) {
        // Rückfall: der Server dekodiert (MP3, M4A/AAC, FLAC, Ogg Vorbis, WAV)
        body = blob;
        typ = blob.type && /^(audio|video)\//.test(blob.type) ? blob.type : "application/octet-stream";
      }
      if (body.size > MAX_BYTES) { zustand(t("fehler-audio-gross", { max: SE.max_mb }), true); return; }
      await hochladen(body, typ);
    } finally {
      sttSperren(false);
      sttStatus.textContent = "";
    }
  }

  async function hochladen(body, typ) {
    sttStatus.textContent = t("status-hochladen");
    const q = new URLSearchParams({ sprache: $("stt-sprache").value, modell: $("stt-modell").value });
    let r;
    try {
      r = await fetch("api/stt?" + q, { method: "POST", headers: Object.assign({ "Content-Type": typ }, KOPF), body });
    } catch (e) {
      zustand(t("fehler-netz"), true, String(e));
      return;
    }
    if (!r.ok) { const f = await fehlerAus(r); zustand(f.text, true, f.detail); return; }
    const leser = r.body.getReader();
    const dec = new TextDecoder();
    let puffer = "";
    for (;;) {
      const { value, done } = await leser.read();
      if (done) break;
      puffer += dec.decode(value, { stream: true });
      let i;
      while ((i = puffer.indexOf("\n")) >= 0) {
        const zeile = puffer.slice(0, i).trim();
        puffer = puffer.slice(i + 1);
        if (zeile) ereignis(JSON.parse(zeile));
      }
    }
  }

  function ereignis(e) {
    if (e.art === "status") {
      sttStatus.textContent = t("status-" + e.status);
    } else if (e.art === "fehler") {
      zustand(e.text, true, e.detail);
    } else if (e.art === "ergebnis") {
      const name = (SE.sprachen.find((s) => s.code === e.sprache) || {}).name || e.sprache || "?";
      sttStatus.textContent = "";
      if (e.stille || !e.text) {
        zustand(t("sp-stille"), true);
      } else {
        sttText.value = sttText.value.trim() ? sttText.value.replace(/\s+$/, "") + "\n" + e.text : e.text;
        sttText.scrollTop = sttText.scrollHeight;
      }
      $("stt-info").textContent = t("sp-erkannt-info", {
        sekunden: zahl(e.sekunden, 1), sprache: name,
        stufe: t("sp-stufe-" + e.modell), dauer: zahl(e.ms / 1000, 1),
      });
    }
  }

  $("stt-leeren").addEventListener("click", () => { sttText.value = ""; $("stt-info").textContent = ""; sttText.focus(); });
  $("kopieren").addEventListener("click", async () => {
    const text = sttText.value;
    if (!text) return;
    try {
      if (!navigator.clipboard) throw new Error("ohne Zwischenablage");
      await navigator.clipboard.writeText(text);
    } catch (_) {
      sttText.focus();
      sttText.select();
      document.execCommand("copy");
    }
    const k = $("kopieren");
    k.textContent = t("sp-kopiert");
    setTimeout(() => { k.textContent = t("sp-kopieren"); }, 1500);
  });

  // ---------------------------------------------------------------- Vorlesen
  const V = F.vorlesen;
  const ttsText = $("tts-text");
  const ttsStatus = $("tts-status");
  const bereit = V.sprachen.filter((s) => s.status === "bereit");
  if (!V.eingebaut || !bereit.length) {
    $("tts-leer-text").textContent = !V.eingebaut ? t("sp-tts-nicht-eingebaut") : t("sp-tts-leer");
    $("tts-leer").hidden = false;
  } else {
    $("tts-arbeit").hidden = false;
    const sel = $("tts-sprache");
    for (const s of bereit) {
      for (const st of s.stimmen) {
        const o = new Option(s.stimmen.length > 1 ? s.name + " – " + st.name : s.name, s.code + "|" + st.stimme);
        sel.add(o);
      }
    }
    const lang = document.documentElement.lang;
    const start = [...sel.options].find((o) => o.value.startsWith(lang + "|"));
    if (start) sel.value = start.value;
    const fehlt = V.sprachen.filter((s) => s.status === "nicht-verfuegbar").map((s) => s.grund);
    const laden = V.sprachen.filter((s) => s.status === "fehlt").map((s) => s.name);
    const hinweise = [];
    if (laden.length) hinweise.push(t("sp-weitere-stimmen", { liste: laden.join(", ") }));
    hinweise.push(...fehlt);
    if (!V.espeak) hinweise.unshift(t("fehler-espeak-fehlt"));
    if (hinweise.length) { $("tts-hinweis").textContent = hinweise.join(" "); $("tts-hinweis").hidden = false; }
    const nennung = () => {
      const [code, stimme] = sel.value.split("|");
      const s = (bereit.find((x) => x.code === code) || { stimmen: [] }).stimmen.find((x) => x.stimme === stimme);
      $("nennung").textContent = s ? s.nennung : "";
      const h = $("stimm-hinweis");
      h.textContent = s && s.hinweis ? s.hinweis : "";
      h.hidden = !(s && s.hinweis);
    };
    sel.addEventListener("change", nennung);
    nennung();
  }

  const zaehler = () => {
    const n = [...ttsText.value].length;
    const z = $("zaehler");
    z.textContent = t("sp-zaehler", { n: n.toLocaleString("de"), max: V.max_zeichen.toLocaleString("de") });
    z.classList.toggle("zaehler-zu-lang", n > V.max_zeichen);
  };
  ttsText.addEventListener("input", zaehler);
  zaehler();
  $("tts-leeren").addEventListener("click", () => { ttsText.value = ""; zaehler(); ttsText.focus(); });
  const tempo = $("tempo");
  const tempoZeigen = () => { $("tempo-wert").textContent = zahl(Number(tempo.value), 1) + "×"; };
  tempo.addEventListener("input", tempoZeigen);
  tempoZeigen();

  // Text in Stücke: ganze Sätze, je höchstens ~400 Zeichen.
  function stuecke(text) {
    const saetze = text.match(/[^.!?。！？\n]+(?:[.!?。！？]+|\n+|$)\s*/g) || [text];
    const out = [];
    let akt = "";
    for (const s of saetze) {
      if (akt && (akt + s).length > 400) { out.push(akt); akt = ""; }
      akt += s;
    }
    if (akt.trim()) out.push(akt);
    return out.map((x) => x.trim()).filter((x) => /[\p{L}\p{N}]/u.test(x));
  }

  const spieler = new Audio();
  let lauf = 0;
  function stopp() {
    lauf++;
    spieler.pause();
    spieler.removeAttribute("src");
    $("stopp").hidden = true;
    $("abspielen").disabled = false;
    ttsStatus.textContent = "";
  }
  $("stopp").addEventListener("click", stopp);

  async function holen(text, sprache, stimme) {
    const r = await fetch("api/tts", {
      method: "POST",
      headers: Object.assign({ "Content-Type": "application/json" }, KOPF),
      body: JSON.stringify({ text, sprache, stimme, tempo: Number(tempo.value) }),
    });
    if (!r.ok) throw await fehlerAus(r);
    return r.blob();
  }

  function spielen(blob) {
    return new Promise((ok, err) => {
      const url = URL.createObjectURL(blob);
      const ende = (fehler) => {
        spieler.onended = spieler.onerror = spieler.onpause = null;
        URL.revokeObjectURL(url);
        fehler ? err(fehler) : ok();
      };
      spieler.onended = () => ende();
      spieler.onpause = () => ende();
      spieler.onerror = () => ende({ text: t("sp-abspielen-fehler") });
      spieler.src = url;
      spieler.play().catch((e) => ende({ text: t("sp-abspielen-fehler"), detail: String(e) }));
    });
  }

  $("abspielen").addEventListener("click", async () => {
    const text = ttsText.value;
    if (!text.trim()) { ttsText.focus(); return; }
    if ([...text].length > V.max_zeichen) { zustand(t("fehler-zu-lang", { max: V.max_zeichen }), true); return; }
    const [sprache, stimme] = $("tts-sprache").value.split("|");
    const teile = stuecke(text);
    if (!teile.length) return;
    stopp();
    zustand("");
    const mein = ++lauf;
    $("abspielen").disabled = true;
    $("stopp").hidden = false;
    try {
      ttsStatus.textContent = t("sp-bereitet-vor");
      let naechstes = holen(teile[0], sprache, stimme);
      for (let i = 0; i < teile.length; i++) {
        const blob = await naechstes;
        if (mein !== lauf) return;
        if (i + 1 < teile.length) {
          naechstes = holen(teile[i + 1], sprache, stimme);
          naechstes.catch(() => {});
        }
        ttsStatus.textContent = teile.length > 1 ? t("sp-liest-teil", { i: i + 1, n: teile.length }) : t("sp-liest");
        await spielen(blob);
        if (mein !== lauf) return;
      }
    } catch (e) {
      if (mein === lauf) zustand(e.text || t("fehler-netz"), true, e.detail || (e.message ? String(e.message) : ""));
    } finally {
      if (mein === lauf) stopp();
    }
  });
  ttsText.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); $("abspielen").click(); }
  });
})();
