// Run check for one artboard. Loaded after the canvas runtime has the page.
// Result goes into <pre id="__result"> as lines "KEY: value". With #open=1,4 in the URL it only opens those <details> (for screenshots).
(function () {
  var fails = [], notes = [], info = {};
  function fail(m) { fails.push(m); }
  function vis(el) {
    var r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden';
  }
  function label(el) {
    return (el.getAttribute('aria-label') || el.textContent || el.value || '').replace(/\s+/g, ' ').trim().slice(0, 44);
  }
  function all(sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); }
  function sumOf(d) { for (var i = 0; i < d.children.length; i++) if (d.children[i].tagName === 'SUMMARY') return d.children[i]; return null; }

  function targets(scope, where) {
    all('button, a[href], summary, select, input, [role="switch"]', scope).forEach(function (el) {
      if (!vis(el)) return;
      var box = el;
      if (el.tagName === "INPUT" && /^(text|search)$/.test(el.type) && el.getBoundingClientRect().height < 43.5) { box = el.parentElement; }
      if (el.tagName === 'INPUT' && /^(checkbox|radio)$/.test(el.type)) { box = el.closest('label') || el; }
      if (el.tagName === 'INPUT' && el.type === 'range') return;
      var r = box.getBoundingClientRect();
      var inline = el.tagName === 'A' && getComputedStyle(el).display === 'inline';
      if (inline) { info.inlineLinks = (info.inlineLinks || 0) + 1; return; }
      if (r.height < 43.5 || r.width < 43.5) fail('target under 44px' + where + ': ' + el.tagName.toLowerCase() + ' "' + label(el) + '" ' + Math.round(r.width) + 'x' + Math.round(r.height));
    });
  }

  function check() {
    var W = window.innerWidth;
    if (document.querySelector('x-dc')) fail('runtime did not render: x-dc is still in the page');
    var main = document.querySelector('main');
    if (!main) fail('no main element');
    if ((document.body.innerText || '').length < 150) fail('page is nearly empty');
    (window.__errs || []).forEach(function (e) { fail('script error: ' + e); });

    // images
    var imgs = all('img');
    imgs.forEach(function (im) { if (!im.complete || !im.naturalWidth) fail('image did not load: ' + im.getAttribute('src')); });
    info.images = imgs.length;

    // names and labels
    all('button, [role="switch"]').forEach(function (b) { if (!label(b)) fail('button without a name'); });
    all('input, select').forEach(function (el) {
      if (!(el.labels && el.labels.length) && !el.getAttribute('aria-label') && !el.getAttribute('aria-labelledby')) fail('field without a label: ' + el.tagName.toLowerCase() + ' ' + (el.type || ''));
    });
    var ids = {}; all('[id]').forEach(function (el) { if (el.id.indexOf('__') === 0) return; if (ids[el.id]) fail('duplicate id ' + el.id); ids[el.id] = 1; });

    // closed state: layout and targets
    if (document.documentElement.scrollWidth > W + 1) fail('page scrolls sideways at ' + W + 'px: ' + document.documentElement.scrollWidth);
    info.height = document.documentElement.scrollHeight; info.viewport = W + "x" + window.innerHeight;
    if (info.height > window.innerHeight + 1) fail("content is taller than its frame: " + info.height + " in " + window.innerHeight);
    all('div').forEach(function (d) { if (d.scrollWidth > d.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(d).overflowX)) notes.push('a block scrolls sideways (' + d.scrollWidth + ' in ' + d.clientWidth + ')'); });
    targets(document, '');

    // every details opens and closes on a click on its summary
    var ds = all('details'), toggled = 0, list = [];
    ds.forEach(function (d, i) {
      var s = sumOf(d);
      if (!s) { fail('details without summary'); return; }
      var parents = []; var p = d.parentElement && d.parentElement.closest('details');
      while (p) { if (!p.open) { p.open = true; parents.push(p); } p = p.parentElement && p.parentElement.closest('details'); }
      if (!vis(s)) { fail('summary not visible: ' + label(s)); return; }
      var was = d.open;
      s.click();
      if (d.open === was) { fail('click does not toggle: ' + label(s)); }
      else {
        toggled++;
        if (!d.open) s.click();
        // opened state
        var inner = all('button, a[href], input, select', d).filter(vis).length;
        if (!inner && d.textContent.replace(s.textContent, '').trim().length < 10) fail('opens to nothing: ' + label(s));
        var panel = d.querySelector('.mnl');
        if (panel) {
          var r = panel.getBoundingClientRect();
          if (r.left < 0 || r.right > W + 1) fail('menu leaves the window: ' + label(s) + ' ' + Math.round(r.left) + '..' + Math.round(r.right));
          if (r.height < 40) fail('menu panel is empty: ' + label(s));
        }
        if (document.documentElement.scrollWidth > W + 1) fail('page scrolls sideways when open: ' + label(s));
        targets(d, ' (inside ' + label(s).slice(0, 24) + ')');
        list.push(i + '=' + label(s).slice(0, 26) + (d.getAttribute('name') ? '*' : '') + '(' + inner + ')');
        d.open = was;
      }
      parents.forEach(function (q) { q.open = false; });
    });
    info.details = ds.length; info.toggled = toggled; info.list = list.join(' | ');

    // menus that share a name close each other
    var groups = {};
    ds.forEach(function (d) { var n = d.getAttribute('name'); if (n && vis(sumOf(d))) (groups[n] = groups[n] || []).push(d); });
    Object.keys(groups).forEach(function (n) {
      var g = groups[n]; if (g.length < 2) return;
      g.forEach(function (d) { d.open = false; });
      sumOf(g[0]).click(); sumOf(g[1]).click();
      if (g[0].open || !g[1].open) fail('menus "' + n + '" do not close each other');
      else info.exclusive = (info.exclusive || 0) + 1;
      g.forEach(function (d) { d.open = false; });
    });

    info.buttons = all('button').length;
    var links = {}; all('a[href]').forEach(function (a) { var h = a.getAttribute('href'); if (/\.dc\.html/.test(h)) links[h.replace(/[#?].*$/, '')] = 1; else if (!/^https?:/.test(h)) fail('odd link: ' + h); });
    info.links = Object.keys(links).join(' ');

    var out = [(fails.length ? 'FAIL' : 'PASS')];
    Object.keys(info).forEach(function (k) { out.push(k + ': ' + info[k]); });
    fails.forEach(function (f) { out.push('fail: ' + f); });
    notes.forEach(function (f) { out.push('note: ' + f); });
    var pre = document.createElement('pre'); pre.id = '__result'; pre.textContent = out.join('\n').replace(/[<>&]/g, '_');
    document.body.appendChild(pre);
  }

  function openOnly(spec) {
    var ds = all('details');
    spec.split(',').forEach(function (k) {
      if (k === 'adv') { all('details.adv').forEach(function (d) { d.open = true; }); return; }
      var d = ds[+k]; if (!d) return;
      var p = d.parentElement && d.parentElement.closest('details'); while (p) { p.open = true; p = p.parentElement && p.parentElement.closest('details'); }
      d.open = true;
    });
  }

  var tries = 0;
  (function wait() {
    tries++;
    var ready = !document.querySelector('x-dc') && document.querySelector('main') && all('img').every(function (im) { return im.complete; });
    if (!ready && tries < 60) return setTimeout(wait, 100);
    setTimeout(function () {
      var m = /open=([\w,]+)/.exec(location.hash);
      try { if (m) openOnly(m[1]); else check(); }
      catch (e) { var pre = document.createElement('pre'); pre.id = '__result'; pre.textContent = 'FAIL\nfail: test crashed: ' + e.message; document.body.appendChild(pre); }
    }, 300);
  })();
})();
