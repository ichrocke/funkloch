// Funkloch Notizen – Komfort im Browser. Alles Wichtige geht auch ohne dieses
// Skript (Liste, Suche, Lesen, Bearbeiten per Formular).
(function () {
  'use strict';
  var base = document.documentElement.getAttribute('data-base') || '';
  var lang = document.documentElement.lang || 'de';
  var T = {};
  try { T = JSON.parse(document.getElementById('texte').textContent); } catch (e) { T = {}; }
  var tr = function (k, args) {
    var s = T[k] || '';
    if (args) {
      Object.keys(args).forEach(function (a) {
        s = s.split('{$' + a + '}').join(args[a]).split('{ $' + a + ' }').join(args[a]);
      });
    }
    return s;
  };

  // Zeiten in Ortszeit des Browsers zeigen (der Server kennt nur UTC).
  var zwei = function (n) { return (n < 10 ? '0' : '') + n; };
  var heute = new Date();
  var tag = function (d) { return d.getFullYear() * 10000 + d.getMonth() * 100 + d.getDate(); };
  var gestern = new Date(heute.getTime() - 86400000);
  Array.prototype.forEach.call(document.querySelectorAll('time[datetime]'), function (el) {
    var d = new Date(el.getAttribute('datetime'));
    if (isNaN(d.getTime())) { return; }
    var uhr = zwei(d.getHours()) + ':' + zwei(d.getMinutes());
    var datum = zwei(d.getDate()) + '.' + zwei(d.getMonth() + 1) + '.' + d.getFullYear();
    var text;
    if (tag(d) === tag(heute)) { text = tr('js-heute', { zeit: uhr }); }
    else if (tag(d) === tag(gestern)) { text = tr('js-gestern', { zeit: uhr }); }
    else { text = el.closest('.notizen') ? datum : datum + ' ' + uhr; }
    el.textContent = text;
    el.title = datum + ' ' + uhr;
  });

  // Liste: beim Tippen sofort filtern (Suche über Titel und Inhalt auf dem Server).
  var feld = document.querySelector('.search input[name=q]');
  var liste = document.getElementById('notizen');
  if (feld && liste && window.fetch) {
    var zeilen = Array.prototype.slice.call(liste.querySelectorAll('li[data-url]'));
    var anzahl = document.getElementById('anzahl');
    var nichts = document.getElementById('nichts');
    var weg = document.querySelector('.zuruecksetzen');
    var los = 0;
    var timer = null;
    var zeigen = function (treffer, q) {
      var n = 0;
      zeilen.forEach(function (li) {
        var url = li.getAttribute('data-url');
        var aus = li.querySelector('.ausschnitt');
        var t = treffer ? treffer[url] : '';
        var sichtbar = treffer === null || t !== undefined;
        li.hidden = !sichtbar;
        if (aus) { aus.textContent = sichtbar && treffer ? t : ''; }
        if (sichtbar) { n++; }
      });
      if (anzahl) {
        anzahl.textContent = treffer === null ? anzahl.getAttribute('data-alle')
          : tr('js-filter', { anzahl: n, gesamt: anzahl.getAttribute('data-gesamt') });
      }
      if (nichts) { nichts.hidden = n > 0; }
      if (weg) { weg.hidden = true; }
      var ziel = base + '/' + (q ? '?q=' + encodeURIComponent(q) : '');
      try { history.replaceState(null, '', ziel); } catch (e) { /* egal */ }
    };
    var filtern = function () {
      var q = feld.value.trim();
      var mein = ++los;
      if (!q) { zeigen(null, ''); return; }
      fetch(base + '/api/search?limit=5000&q=' + encodeURIComponent(q), { credentials: 'same-origin' })
        .then(function (r) { return r.ok ? r.json() : null; })
        .then(function (hits) {
          if (!hits || mein !== los) { return; }
          var m = {};
          hits.forEach(function (h) { m[h.url] = h.snippet || ''; });
          zeigen(m, q);
        })
        .catch(function () {});
    };
    feld.addEventListener('input', function () { clearTimeout(timer); timer = setTimeout(filtern, 120); });
    feld.form.addEventListener('submit', function (e) { e.preventDefault(); clearTimeout(timer); filtern(); });
    feld.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && feld.value) { feld.value = ''; filtern(); }
    });
  }

  // Bearbeiten: automatisch zwischenspeichern, Zustand anzeigen, beim
  // Verlassen mit ungespeicherten Änderungen warnen.
  var form = document.getElementById('editor');
  if (!form || !window.fetch || !window.URLSearchParams) { return; }
  var status = document.getElementById('status');

  // Knopf „Eintrag mit Zeitstempel anfügen“: neue Zeile mit Ortszeit des Geräts
  // am Ende des Textes. Ohne Skript gibt es den Knopf nicht (nichts hängt daran).
  var textfeld = document.getElementById('text');
  var leiste = status && status.parentNode;
  if (textfeld && leiste) {
    var stempel = document.createElement('button');
    stempel.type = 'button';
    stempel.textContent = tr('js-zeitstempel');
    stempel.addEventListener('click', function () {
      var d = new Date();
      var z = d.getFullYear() + '-' + zwei(d.getMonth() + 1) + '-' + zwei(d.getDate()) +
        ' ' + zwei(d.getHours()) + ':' + zwei(d.getMinutes());
      var v = textfeld.value;
      textfeld.value = v + (v && v.charAt(v.length - 1) !== '\n' ? '\n' : '') + z + ' ';
      textfeld.focus();
      textfeld.setSelectionRange(textfeld.value.length, textfeld.value.length);
      textfeld.scrollTop = textfeld.scrollHeight;
      form.dispatchEvent(new Event('input', { bubbles: true }));
    });
    leiste.insertBefore(stempel, status);
  }
  var fassung = form.querySelector('input[name=fassung]');
  var auto = form.getAttribute('data-autospeichern') === 'ja';
  var stand = 0;        // Zähler der Änderungen
  var gesichert = 0;    // Stand, der zuletzt gespeichert wurde
  var laeuft = false;
  var gestoppt = !auto; // nach Konflikt: nur noch per Knopf
  var absenden = false;
  var timer2 = null;

  var zeige = function (k, warn) {
    if (!status) { return; }
    status.textContent = k ? tr(k) : '';
    status.className = 'status' + (warn ? ' warn' : '');
  };
  var ungespeichert = function () { return stand !== gesichert; };

  var daten = function () {
    var p = new URLSearchParams();
    Array.prototype.forEach.call(form.elements, function (el) {
      if (el.name) { p.append(el.name, el.value); }
    });
    p.append('js', '1');
    return p;
  };

  var speichern = function (behalten) {
    if (gestoppt || laeuft || !ungespeichert()) { return; }
    laeuft = true;
    var meinStand = stand;
    zeige('js-speichert');
    fetch(form.action, {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: daten().toString(),
      keepalive: !!behalten
    }).then(function (r) {
      if (r.status === 403) { return { status: 403, j: { grund: 'veraltet' } }; }
      return r.json().then(function (j) { return { status: r.status, j: j }; });
    }).then(function (a) {
      laeuft = false;
      if (a.j && a.j.ok) {
        fassung.value = a.j.fassung;
        form.action = a.j.speichern;
        Array.prototype.forEach.call(document.querySelectorAll('.zurueck a, .knoepfe a'), function (l) {
          l.href = a.j.url;
        });
        try { history.replaceState(null, '', a.j.bearbeiten); } catch (e) { /* egal */ }
        gesichert = meinStand;
        if (ungespeichert()) { plane(); zeige('js-ungespeichert'); } else { zeige('js-gespeichert'); }
      } else if (a.j && (a.j.grund === 'konflikt' || a.j.grund === 'weg' || a.j.grund === 'veraltet')) {
        gestoppt = true;
        zeige('js-' + a.j.grund, true);
      } else {
        zeige('js-fehler', true);
      }
    }).catch(function () {
      laeuft = false;
      zeige('js-fehler', true);
    });
  };
  var plane = function () {
    clearTimeout(timer2);
    timer2 = setTimeout(function () { speichern(false); }, 1500);
  };

  form.addEventListener('input', function () {
    stand++;
    if (gestoppt) { return; }
    zeige('js-ungespeichert');
    plane();
  });
  form.addEventListener('submit', function () { absenden = true; });
  document.addEventListener('keydown', function (e) {
    if ((e.ctrlKey || e.metaKey) && (e.key === 's' || e.key === 'S')) {
      e.preventDefault();
      if (gestoppt) { absenden = true; form.submit(); } else { clearTimeout(timer2); speichern(false); }
    }
  });
  document.addEventListener('visibilitychange', function () {
    if (document.visibilityState === 'hidden') { clearTimeout(timer2); speichern(true); }
  });
  window.addEventListener('beforeunload', function (e) {
    if (!absenden && ungespeichert()) {
      e.preventDefault();
      e.returnValue = '';
      return '';
    }
  });
}());
