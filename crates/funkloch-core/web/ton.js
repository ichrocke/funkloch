// Funkloch – gemeinsame Ton-Bausteine für Browser-Oberflächen (Funkloch Sprache,
// Funkloch Übersetzer). Wird beim Bauen eingebettet (funkloch_core::web::TON_JS)
// und von jedem Modul unter seiner eigenen Adresse als static/ton.js
// ausgeliefert – keine Abhängigkeit zur Laufzeit, strenge CSP bleibt.
// Keine Oberflächentexte: Fehler kommen als Kennung zurück.
//
// - mikrofon(): Geht eine Aufnahme mit dem Mikrofon? (nur im sicheren Kontext)
// - aufnehmen({maxSekunden, tick, fertig, fehler}): Aufnahme starten → {stop()}
// - vorbereiten(blob, maxSekunden): im Browser in 16-kHz-Mono-WAV umwandeln
//   (decodeAudioData + OfflineAudioContext, beides ohne sicheren Kontext);
//   gelingt das nicht, geht die Datei unverändert an den Server
// - ndjson(antwort, ereignis): NDJSON-Strom Zeile für Zeile lesen
// - stuecke(text): Text in ganze Sätze, je höchstens ~400 Zeichen
// - vorleser(): Stücke nacheinander holen und abspielen, mit Stopp
"use strict";
window.FunklochTon = (() => {
  const mikrofon = () => !!(window.isSecureContext && navigator.mediaDevices &&
    navigator.mediaDevices.getUserMedia && window.MediaRecorder);

  // Aufnahme mit dem Mikrofon. tick(sekunden) jede Viertelsekunde,
  // fertig(blob) am Ende, fehler(kennung, meldung) wenn kein Mikrofon.
  async function aufnehmen(o) {
    let strom;
    try {
      strom = await navigator.mediaDevices.getUserMedia({
        audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
      });
    } catch (e) {
      o.fehler(e && e.name === "NotAllowedError" ? "verweigert" : "fehlt", e && e.message);
      return null;
    }
    const teile = [];
    const rec = new MediaRecorder(strom);
    const beginn = Date.now();
    rec.ondataavailable = (e) => { if (e.data && e.data.size) teile.push(e.data); };
    const uhr = setInterval(() => {
      const s = Math.floor((Date.now() - beginn) / 1000);
      if (o.tick) o.tick(s);
      if (s >= o.maxSekunden && rec.state !== "inactive") rec.stop();
    }, 250);
    rec.onstop = () => {
      clearInterval(uhr);
      strom.getTracks().forEach((tr) => tr.stop());
      o.fertig(new Blob(teile, { type: rec.mimeType || "audio/webm" }));
    };
    rec.start(1000);
    if (o.tick) o.tick(0);
    return { stop: () => { if (rec.state !== "inactive") rec.stop(); } };
  }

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
  async function zuWav16(blob, maxSekunden) {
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
    if (ton.duration > maxSekunden) return { zuLang: true };
    const n = Math.max(1, Math.ceil(ton.duration * 16000));
    const off = new OAC(1, n, 16000);
    const q = off.createBufferSource();
    q.buffer = ton;
    q.connect(off.destination);
    q.start();
    const r = await off.startRendering();
    return { blob: wav(r.getChannelData(0), 16000) };
  }

  // → {body, typ} zum Hochladen oder {zuLang: true}
  async function vorbereiten(blob, maxSekunden) {
    try {
      const r = await zuWav16(blob, maxSekunden);
      if (r.zuLang) return r;
      return { body: r.blob, typ: "audio/wav" };
    } catch (_) {
      // Rückfall: der Server dekodiert (MP3, M4A/AAC, FLAC, Ogg Vorbis, WAV)
      const typ = blob.type && /^(audio|video)\//.test(blob.type) ? blob.type : "application/octet-stream";
      return { body: blob, typ };
    }
  }

  // Liest einen NDJSON-Strom und ruft ereignis(objekt) je Zeile.
  async function ndjson(antwort, ereignis) {
    const leser = antwort.body.getReader();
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
    if (puffer.trim()) ereignis(JSON.parse(puffer.trim()));
  }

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

  // Vorleser: spielt die Stücke nacheinander (das nächste wird schon geholt).
  // lesen(teile, holen, status) → Promise; holen(text) → Promise<Blob>;
  // status(i, n) vor jedem Stück. stopp() bricht ab (Promise endet ohne Fehler).
  // Fehler beim Holen oder Abspielen: das Promise wird mit dem Fehler abgelehnt
  // (beim Abspielen {kennung: "abspielen", detail}).
  function vorleser() {
    const spieler = new Audio();
    let lauf = 0;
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
        spieler.onerror = () => ende({ kennung: "abspielen" });
        spieler.src = url;
        spieler.play().catch((e) => ende({ kennung: "abspielen", detail: String(e) }));
      });
    }
    function stopp() {
      lauf++;
      spieler.pause();
      spieler.removeAttribute("src");
    }
    async function lesen(teile, holen, status) {
      stopp();
      const mein = ++lauf;
      if (!teile.length) return;
      let naechstes = holen(teile[0]);
      for (let i = 0; i < teile.length; i++) {
        const blob = await naechstes;
        if (mein !== lauf) return;
        if (i + 1 < teile.length) {
          naechstes = holen(teile[i + 1]);
          naechstes.catch(() => {});
        }
        if (status) status(i, teile.length);
        await spielen(blob);
        if (mein !== lauf) return;
      }
    }
    return { lesen, stopp };
  }

  return { mikrofon, aufnehmen, wav, zuWav16, vorbereiten, ndjson, stuecke, vorleser };
})();
