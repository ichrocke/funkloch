// Funkloch Wiki – kleine Hilfen. Alles funktioniert auch ohne dieses Skript.
(function () {
  'use strict';
  // Pfadpräfix hinter einem Reverse-Proxy (--base-path), sonst leer.
  var base = document.documentElement.getAttribute('data-base') || '';

  // Vorschläge beim Tippen (Titelsuche über /api/search, nur dieser Server).
  var input = document.querySelector('.search input[name=q]');
  var list = document.getElementById('vorschlaege');
  if (input && list && window.fetch) {
    var timer = null;
    var last = '';
    input.addEventListener('input', function () {
      clearTimeout(timer);
      timer = setTimeout(function () {
        var q = input.value.trim();
        if (q.length < 2 || q === last) { return; }
        last = q;
        fetch(base + '/api/search?limit=8&q=' + encodeURIComponent(q))
          .then(function (r) { return r.ok ? r.json() : []; })
          .then(function (hits) {
            list.textContent = '';
            hits.forEach(function (h) {
              var o = document.createElement('option');
              o.value = h.title;
              list.appendChild(o);
            });
          })
          .catch(function () {});
      }, 150);
    });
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
        history.replaceState(null, '', base + '/lesen/' + p.slice(inhalt.length) + w.location.search + w.location.hash);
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
