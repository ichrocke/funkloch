// Funkloch Vorsorge – Komfort. Alles Wesentliche geht auch ohne dieses Skript
// (normale Links und Formulare). Gerechnet wird immer im Modul, nie hier.
(function () {
  "use strict";

  // Mit Skript: Knöpfe „Drucken“ zeigen, Hinweise für „ohne Skript“ ausblenden.
  document.documentElement.classList.add("js");
  document.querySelectorAll("[data-drucken]").forEach(function (knopf) {
    knopf.hidden = false;
    knopf.addEventListener("click", function () { window.print(); });
  });

  // Checkliste: Haken sofort speichern (schickt das Formular ab).
  document.querySelectorAll("form.haken").forEach(function (formular) {
    formular.addEventListener("change", function (e) {
      if (e.target && e.target.type === "checkbox") {
        formular.submit();
      }
    });
  });

  // Rechner und Filter: bei jeder Eingabe neu rechnen lassen und nur das
  // Ergebnis austauschen. Schlägt das fehl, bleibt der Knopf „Rechnen“.
  document.querySelectorAll("form[data-sofort]").forEach(function (formular) {
    var ziel = document.getElementById(formular.getAttribute("data-sofort"));
    if (!ziel || !window.fetch || !window.URLSearchParams || !window.DOMParser) { return; }
    var warten = null;
    var laufend = 0;
    function rechnen() {
      var adresse = formular.getAttribute("action") + "?" +
        new URLSearchParams(new FormData(formular)).toString();
      var nummer = ++laufend;
      fetch(adresse, { credentials: "same-origin" })
        .then(function (antwort) { return antwort.ok ? antwort.text() : Promise.reject(); })
        .then(function (text) {
          if (nummer !== laufend) { return; }
          var neu = new DOMParser().parseFromString(text, "text/html").getElementById(ziel.id);
          if (!neu) { return; }
          ziel.replaceWith(neu);
          ziel = neu;
          if (window.history && history.replaceState) { history.replaceState(null, "", adresse); }
        })
        .catch(function () { /* Knopf „Rechnen“ bleibt */ });
    }
    formular.addEventListener("input", function () {
      window.clearTimeout(warten);
      warten = window.setTimeout(rechnen, 250);
    });
  });

  // Morse-Trainer (Bereich Funk): Zeichen als Ton (Web Audio) und Blinklicht,
  // dazu Abfrage. Reiner Komfort; die Texte kommen aus data-Attributen der
  // Seite. Ohne Web Audio gibt es nur das Blinklicht.
  (function () {
    var wurzel = document.getElementById("morse-trainer");
    if (!wurzel) { return; }
    var daten;
    try { daten = JSON.parse(wurzel.getAttribute("data-zeichen")); } catch (e) { return; }
    if (!daten || !daten.buchstaben || !daten.ziffern) { return; }
    wurzel.hidden = false;

    function el(id) { return document.getElementById(id); }
    function text(name) { return wurzel.getAttribute("data-" + name) || ""; }
    function schoen(code) { return code.replace(/\./g, "·").replace(/-/g, "−"); }
    function einfach(s) {
      return s.replace(/[·•∙]/g, ".").replace(/[−–—_]/g, "-").replace(/\s+/g, "");
    }

    var AC = window.AudioContext || window.webkitAudioContext;
    var ctx = null;
    var tonKnopf = el("t-ton");
    if (!AC) {
      tonKnopf.checked = false;
      tonKnopf.disabled = true;
      el("t-meldung").textContent = text("text-kein-ton");
    }

    var lampe = el("t-lampe");
    var zeiten = [];
    function anhalten() {
      zeiten.forEach(function (z) { window.clearTimeout(z); });
      zeiten = [];
      lampe.classList.remove("an");
    }

    // Spielt ein Muster ab: Strich = 3 Punkte, Pause im Zeichen = 1 Punkt (ITU-R M.1677-1).
    function abspielen(code) {
      anhalten();
      var punkt = 1200 / parseInt(el("t-tempo").value, 10); // Millisekunden
      var mitTon = tonKnopf.checked && AC;
      var start = 0.08; // Sekunden Vorlauf
      if (mitTon) {
        try {
          ctx = ctx || new AC();
          if (ctx.state === "suspended") { ctx.resume(); }
        } catch (e) { mitTon = false; }
      }
      var t = start * 1000;
      code.split("").forEach(function (zeichen) {
        var dauer = zeichen === "." ? punkt : 3 * punkt;
        zeiten.push(window.setTimeout(function () { lampe.classList.add("an"); }, t));
        zeiten.push(window.setTimeout(function () { lampe.classList.remove("an"); }, t + dauer));
        if (mitTon) {
          try {
            var beginn = ctx.currentTime + t / 1000;
            var osz = ctx.createOscillator();
            var pegel = ctx.createGain();
            osz.type = "sine";
            osz.frequency.value = 600;
            // Weiche Flanken gegen Knacken.
            pegel.gain.setValueAtTime(0, beginn);
            pegel.gain.linearRampToValueAtTime(0.3, beginn + 0.005);
            pegel.gain.setValueAtTime(0.3, beginn + dauer / 1000 - 0.005);
            pegel.gain.linearRampToValueAtTime(0, beginn + dauer / 1000);
            osz.connect(pegel);
            pegel.connect(ctx.destination);
            osz.start(beginn);
            osz.stop(beginn + dauer / 1000 + 0.02);
          } catch (e) { /* kein Ton, das Licht läuft weiter */ }
        }
        t += dauer + punkt;
      });
    }

    var aktuell = null;
    var geprueft = false;
    var richtig = 0;
    var gesamt = 0;
    var letztes = "";

    function modus() { return el("t-modus").value; }
    function vorrat() {
      var m = el("t-menge").value;
      if (m === "ziffern") { return daten.ziffern; }
      if (m === "beides") { return daten.buchstaben.concat(daten.ziffern); }
      return daten.buchstaben;
    }
    function stand() {
      el("t-stand").textContent = gesamt === 0 ? "" :
        text("text-stand").replace("%r", String(richtig)).replace("%g", String(gesamt));
    }
    function nochmalZeigen() { el("t-nochmal").hidden = modus() === "morsen"; }

    function weiter() {
      anhalten();
      var liste = vorrat();
      var wahl = liste[Math.floor(Math.random() * liste.length)];
      if (liste.length > 1) {
        while (wahl[0] === letztes) { wahl = liste[Math.floor(Math.random() * liste.length)]; }
      }
      letztes = wahl[0];
      aktuell = { z: wahl[0], code: wahl[1] };
      geprueft = false;
      el("t-antwort").value = "";
      el("t-meldung").textContent = "";
      var m = modus();
      el("t-aufgabe").textContent = text("aufgabe-" + m);
      el("t-muster").textContent = m === "lesen" ? schoen(aktuell.code) : (m === "morsen" ? aktuell.z : "");
      nochmalZeigen();
      if (m !== "morsen") { abspielen(aktuell.code); }
      el("t-antwort").focus();
    }

    function pruefen() {
      if (!aktuell) { el("t-meldung").textContent = text("text-start"); return; }
      var eingabe = el("t-antwort").value.trim();
      if (eingabe === "") { el("t-meldung").textContent = text("text-leer"); return; }
      var ok = modus() === "morsen" ? einfach(eingabe) === aktuell.code :
        eingabe.toUpperCase() === aktuell.z;
      if (!geprueft) {
        geprueft = true;
        gesamt += 1;
        if (ok) { richtig += 1; }
        stand();
      }
      el("t-meldung").textContent = ok ? text("text-richtig") :
        text("text-falsch").replace("%z", aktuell.z).replace("%m", schoen(aktuell.code));
      if (!ok && modus() === "hoeren") { abspielen(aktuell.code); }
    }

    el("t-weiter").addEventListener("click", weiter);
    el("t-nochmal").addEventListener("click", function () { if (aktuell) { abspielen(aktuell.code); } });
    el("t-pruefen").addEventListener("click", pruefen);
    el("t-antwort").addEventListener("keydown", function (e) {
      if (e.key === "Enter") { e.preventDefault(); if (geprueft) { weiter(); } else { pruefen(); } }
    });
    ["t-modus", "t-menge"].forEach(function (id) {
      el(id).addEventListener("change", function () {
        anhalten();
        aktuell = null;
        el("t-aufgabe").textContent = text("text-start");
        el("t-muster").textContent = "";
        el("t-meldung").textContent = "";
        nochmalZeigen();
      });
    });
    nochmalZeigen();
  })();
})();
