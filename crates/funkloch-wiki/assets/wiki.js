// Funkloch Wiki – kleine Hilfen. Alles funktioniert auch ohne dieses Skript.
(function () {
  'use strict';
  // Pfadpräfix hinter einem Reverse-Proxy (--base-path), sonst leer.
  var base = document.documentElement.getAttribute('data-base') || '';

  // Vorschläge beim Tippen (Titelsuche über /api/search, nur dieser Server).
  // Eigene Liste statt <datalist>: schließt zuverlässig, scrollt, nur Titel.
  var input = document.querySelector('.search input[name=q]');
  var list = document.getElementById('vorschlaege');
  if (input && list && window.fetch) {
    var form = input.form;
    var timer = null;
    var ticket = 0; // veraltete Antworten verwerfen
    var items = []; // { title, url }
    var active = -1;

    input.setAttribute('role', 'combobox');
    input.setAttribute('aria-autocomplete', 'list');
    input.setAttribute('aria-controls', 'vorschlaege');
    input.setAttribute('aria-expanded', 'false');

    var isOpen = function () { return !list.hidden; };

    var mark = function (i) {
      var rows = list.children;
      if (active >= 0 && rows[active]) { rows[active].setAttribute('aria-selected', 'false'); }
      active = i;
      if (i >= 0 && rows[i]) {
        rows[i].setAttribute('aria-selected', 'true');
        input.setAttribute('aria-activedescendant', rows[i].id);
        rows[i].scrollIntoView({ block: 'nearest' });
      } else {
        input.removeAttribute('aria-activedescendant');
      }
    };

    var close = function () {
      ticket++;
      clearTimeout(timer);
      list.hidden = true;
      list.textContent = '';
      items = [];
      active = -1;
      input.setAttribute('aria-expanded', 'false');
      input.removeAttribute('aria-activedescendant');
    };

    var go = function (i) {
      var it = items[i];
      close();
      if (it) { window.location.href = it.url; }
    };

    var show = function (hits) {
      list.textContent = '';
      items = hits;
      active = -1;
      hits.forEach(function (h, i) {
        var li = document.createElement('li');
        li.id = 'vorschlag-' + i;
        li.setAttribute('role', 'option');
        li.setAttribute('aria-selected', 'false');
        li.textContent = h.title;
        li.title = h.title;
        li.addEventListener('mousemove', function () { if (active !== i) { mark(i); } });
        list.appendChild(li);
      });
      list.hidden = hits.length === 0;
      list.scrollTop = 0;
      input.setAttribute('aria-expanded', hits.length ? 'true' : 'false');
    };

    // Maus/Finger: Fokus im Feld lassen, dann auswählen.
    list.addEventListener('mousedown', function (e) { e.preventDefault(); });
    list.addEventListener('click', function (e) {
      var li = e.target.closest ? e.target.closest('li') : null;
      if (li) { go(Array.prototype.indexOf.call(list.children, li)); }
    });

    input.addEventListener('input', function () {
      clearTimeout(timer);
      var q = input.value.trim();
      if (q.length < 2) { close(); return; }
      var mine = ++ticket;
      timer = setTimeout(function () {
        fetch(base + '/api/search?nur=titel&limit=20&q=' + encodeURIComponent(q))
          .then(function (r) { return r.ok ? r.json() : []; })
          .then(function (hits) {
            // Nur anzeigen, wenn das Feld noch aktiv ist und der Text noch stimmt.
            if (mine !== ticket || document.activeElement !== input) { return; }
            show(hits.map(function (h) { return { title: h.title, url: h.url }; }));
          })
          .catch(function () {});
      }, 150);
    });

    input.addEventListener('keydown', function (e) {
      var k = e.key;
      if (k === 'Escape') {
        if (isOpen()) { close(); e.preventDefault(); }
      } else if (k === 'ArrowDown' || k === 'ArrowUp') {
        if (!isOpen() || items.length === 0) { return; }
        e.preventDefault();
        var n = items.length;
        mark(k === 'ArrowDown' ? (active + 1) % n : (active <= 0 ? n - 1 : active - 1));
      } else if (k === 'Enter') {
        if (isOpen() && active >= 0) { e.preventDefault(); go(active); }
        else { close(); }
      }
    });

    // Fokus verlassen (Tab, Klick woanders, auch in den Artikelrahmen).
    input.addEventListener('blur', close);
    document.addEventListener('pointerdown', function (e) {
      if (isOpen() && !(e.target.closest && e.target.closest('.field'))) { close(); }
    });
    window.addEventListener('blur', close);
    if (form) { form.addEventListener('submit', close); }
    // Zurück-Navigation (bfcache) und Laden: immer geschlossen.
    window.addEventListener('pageshow', close);
    window.addEventListener('pagehide', close);
  }

  // Artikelrahmen: Adresse und Titel des Fensters mitführen,
  // Links ins Internet in einem neuen Tab öffnen.
  var frame = document.querySelector('iframe.article');
  if (!frame) { return; }
  if (location.hash) {
    frame.src = frame.getAttribute('src') + location.hash;
  }
  frame.addEventListener('load', function () {
    try {
      var w = frame.contentWindow;
      var p = w.location.pathname;
      var inhalt = base + '/inhalt/';
      if (p.indexOf(inhalt) === 0) {
        var lesen = base + '/lesen/' + p.slice(inhalt.length);
        history.replaceState(null, '', lesen + w.location.search + w.location.hash);
        // Umschalter Original-/Funkloch-Darstellung: zurück zum gerade gezeigten Artikel.
        var toggle = document.querySelector('.license-bar a.darstellung');
        if (toggle) {
          toggle.setAttribute('href', toggle.getAttribute('href')
            .replace(/zurueck=[^&]*/, 'zurueck=' + encodeURIComponent(lesen)));
        }
      }
      var t = w.document.title;
      if (t) { document.title = t + ' – Funkloch Wiki'; }
      var links = w.document.querySelectorAll('a[href^="http://"], a[href^="https://"]');
      for (var i = 0; i < links.length; i++) {
        links[i].target = '_blank';
        links[i].rel = 'noopener noreferrer';
      }
    } catch (e) { /* anderer Ursprung: nichts tun */ }
  });
}());
