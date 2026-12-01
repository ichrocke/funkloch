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
})();
