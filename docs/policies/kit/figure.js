/* Figure kit for the policy pages. Coordinates are metres, y up.
 *
 * var S = PK.stage({nodes:{E1:[0,0],E2:[4,0]}, links:[["E1","E2","two"]], scale:42,
 *                   view:[minX,minY,maxX,maxY], labels:{E1:[dx,dy,"text"]}, pad:70});
 * Link kinds: "one" (a to b), "two", "off" (closed or unused: dashed, no head).
 * A "point" is a node id or [x,y] in metres. Colours: "a" "b" "c" "g" "bad" "ok" "lane" "fg".
 * Every drawing method returns an SVG string; join them in drawing order and wrap with S.svg().
 */
var PK = (function () {
  var uid = 0, redraws = [];

  /* English unless the reader chose Korean; the choice is kept where storage works. */
  var lang = "en";
  try { if (location.hash === "#ko" || localStorage.getItem("pk-lang") === "ko") lang = "ko"; } catch (e) { }

  /* Picks the string for the current language. Call it at draw time, not once at load. */
  function t(ko, en) { return lang === "en" ? en : ko; }
  /* Runs `fn` now and again after every language change. */
  function onLang(fn) { redraws.push(fn); fn(); }

  /* Static text carries data-l="ko" or data-l="en"; only the current one shows. */
  (function () {
    var root = document.documentElement;
    if (!root || !document.head) return;
    var css = document.createElement("style");
    css.textContent = ':root:not([data-lang="en"]) [data-l="en"]{display:none!important}:root[data-lang="en"] [data-l="ko"]{display:none!important}';
    document.head.appendChild(css);
    var b = document.createElement("button");
    b.type = "button";
    b.style.justifySelf = "end";
    var header = document.querySelector("header");
    if (header) header.insertBefore(b, header.firstChild);
    if (header) header.style.display = "grid";
    function apply() {
      root.setAttribute("data-lang", lang);
      root.lang = lang;
      b.textContent = lang === "en" ? "한국어" : "English";
    }
    b.onclick = function () {
      lang = lang === "en" ? "ko" : "en";
      try { localStorage.setItem("pk-lang", lang); } catch (e) { }
      apply();
      redraws.forEach(function (fn) { fn(); });
    };
    apply();
  })();

  function stage(o) {
    var nodes = o.nodes || {}, links = o.links || [], k = o.scale || 42, pad = o.pad == null ? 70 : o.pad;
    var v = o.view;
    if (!v) {
      var xs = [], ys = [];
      Object.keys(nodes).forEach(function (n) { xs.push(nodes[n][0]); ys.push(nodes[n][1]); });
      v = [Math.min.apply(null, xs), Math.min.apply(null, ys), Math.max.apply(null, xs), Math.max.apply(null, ys)];
    }
    var W = (v[2] - v[0]) * k + 2 * pad, H = (v[3] - v[1]) * k + 2 * pad, id = "p" + (++uid);

    function xy(p) {
      var m = typeof p === "string" ? nodes[p] : p;
      return [pad + (m[0] - v[0]) * k, pad + (v[3] - m[1]) * k];
    }
    function col(c) { return "var(--" + c + ")"; }
    function seg(a, b, attr) { return '<line x1="' + a[0] + '" y1="' + a[1] + '" x2="' + b[0] + '" y2="' + b[1] + '" ' + attr + '/>'; }
    function head(a, b, t, fill) {
      var dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy) || 1, ux = dx / l, uy = dy / l, x = a[0] + dx * t, y = a[1] + dy * t;
      return '<path d="M' + (x + ux * 7) + ' ' + (y + uy * 7) + 'L' + (x - ux * 5 - uy * 6) + ' ' + (y - uy * 5 + ux * 6) + 'L' + (x - ux * 5 + uy * 6) + ' ' + (y - uy * 5 - ux * 6) + 'Z" fill="' + fill + '"/>';
    }
    function d(points, off) {
      return points.map(function (p, i) { var q = xy(p); return (i ? "L" : "M") + q[0] + " " + (q[1] + (off || 0)); }).join("");
    }
    function text(p, t, opt) {
      opt = opt || {};
      var q = xy(p);
      return '<text x="' + (q[0] + (opt.dx || 0)) + '" y="' + (q[1] + (opt.dy || 0)) + '" text-anchor="' + (opt.anchor || "middle") + '"' +
        (opt.cls ? ' class="' + opt.cls + '"' : "") + (opt.c ? ' style="fill:' + col(opt.c) + ';font-weight:700"' : "") + '>' + t + '</text>';
    }

    var S = { xy: xy, scale: k, width: W, height: H, text: text };

    /* Links, then nodes. `hide` leaves out those node ids together with their links. */
    S.graph = function (hide) {
      hide = hide || [];
      var s = "", out = function (n) { return hide.indexOf(n) >= 0; };
      links.forEach(function (l) {
        if (out(l[0]) || out(l[1])) return;
        var a = xy(l[0]), b = xy(l[1]), kind = l[2] || "one";
        if (kind === "off") { s += seg(a, b, 'stroke="var(--lane)" stroke-width="2" stroke-dasharray="6 5"'); return; }
        s += seg(a, b, 'stroke="var(--lane)" stroke-width="2"') + head(a, b, kind === "two" ? 0.68 : 0.6, "var(--lane)");
        if (kind === "two") s += head(b, a, 0.68, "var(--lane)");
      });
      Object.keys(nodes).forEach(function (n) {
        if (out(n)) return;
        var q = xy(n), lab = (o.labels || {})[n] || [-22, -20];
        s += '<circle cx="' + q[0] + '" cy="' + q[1] + '" r="7" fill="var(--paper)" stroke="var(--lane)" stroke-width="2"/>';
        if (lab !== "none") s += text(n, lab[2] || n, { dx: lab[0], dy: lab[1], cls: "nid" });
      });
      return s;
    };

    /* Held = solid ring with hatching; reserved = dashed ring. */
    S.hold = function (p, c, r) { var q = xy(p); return '<circle cx="' + q[0] + '" cy="' + q[1] + '" r="' + (r || 23) + '" fill="url(#' + id + c + ')" stroke="' + col(c) + '" stroke-width="2.5"/>'; };
    S.resv = function (p, c, r) { var q = xy(p); return '<circle cx="' + q[0] + '" cy="' + q[1] + '" r="' + (r || 23) + '" fill="none" stroke="' + col(c) + '" stroke-width="2.5" stroke-dasharray="6 4"/>'; };
    S.holdLink = function (a, b, c) { return seg(xy(a), xy(b), 'stroke="url(#' + id + c + ')" stroke-width="16"') + seg(xy(a), xy(b), 'stroke="' + col(c) + '" stroke-width="3.5"'); };
    S.resvLink = function (a, b, c) { return seg(xy(a), xy(b), 'stroke="' + col(c) + '" stroke-width="10" stroke-dasharray="9 6" opacity=".6"'); };
    /* Intended way, dotted. `off` shifts it in pixels so two ways on one link stay apart. */
    S.path = function (points, c, off, faded) { return '<path d="' + d(points, off) + '" fill="none" stroke="' + col(c) + '" stroke-width="4" stroke-linecap="round" stroke-dasharray="1 9"' + (faded ? ' opacity=".35"' : "") + '/>'; };

    /* opt: wait (pause badge), heading (degrees, 0 = +x, counter-clockwise), load (box badge), fault. */
    S.robot = function (p, c, name, opt) {
      opt = opt || {};
      var q = xy(p), x = q[0], y = q[1], s = "";
      if (opt.heading != null) {
        var h = -opt.heading * Math.PI / 180, ux = Math.cos(h), uy = Math.sin(h);
        s += '<path d="M' + (x + ux * 25) + ' ' + (y + uy * 25) + 'L' + (x + ux * 16 - uy * 6) + ' ' + (y + uy * 16 + ux * 6) + 'L' + (x + ux * 16 + uy * 6) + ' ' + (y + uy * 16 - ux * 6) + 'Z" fill="' + col(opt.fault ? "bad" : c) + '"/>';
      }
      s += '<circle cx="' + x + '" cy="' + y + '" r="15" fill="' + col(opt.fault ? "bad" : c) + '" stroke="var(--paper)" stroke-width="2"/>' +
        '<text x="' + x + '" y="' + (y + 5) + '" text-anchor="middle" style="fill:var(--paper);font-weight:700">' + name + '</text>';
      if (opt.wait) s += '<rect x="' + (x + 10) + '" y="' + (y + 10) + '" width="18" height="16" rx="4" fill="var(--paper)" stroke="var(--fg)"/><path d="M' + (x + 16) + ' ' + (y + 14) + 'v8M' + (x + 22) + ' ' + (y + 14) + 'v8" stroke="var(--fg)" stroke-width="2"/>';
      if (opt.load) s += '<rect x="' + (x + 10) + '" y="' + (y - 27) + '" width="16" height="15" rx="2" fill="var(--paper)" stroke="var(--fg)"/><path d="M' + (x + 10) + ' ' + (y - 22) + 'h16M' + (x + 18) + ' ' + (y - 27) + 'v5" stroke="var(--fg)"/>';
      if (opt.fault) s += S.octagon([x, y - 30]);
      return s;
    };

    /* Takes pixel coordinates, unlike the other methods. */
    S.octagon = function (px) {
      var x = px[0], y = px[1];
      return '<path d="M' + (x - 4.5) + ' ' + (y - 10) + 'h9l6 6v9l-6 6h-9l-6 -6v-9z" fill="var(--bad)"/><text x="' + x + '" y="' + (y + 5) + '" text-anchor="middle" style="fill:var(--paper);font-weight:700">!</text>';
    };

    /* "a waits for b": dash-dot curve. A positive bend bows upward for a left-to-right pair. */
    S.waits = function (a, b, bend) {
      var p = xy(a), q = xy(b), dx = q[0] - p[0], dy = q[1] - p[1], l = Math.hypot(dx, dy) || 1, ux = dx / l, uy = dy / l;
      var b2 = bend == null ? 60 : bend, s = [p[0] + ux * 20, p[1] + uy * 20], e = [q[0] - ux * 20, q[1] - uy * 20];
      var m = [(p[0] + q[0]) / 2 + uy * b2, (p[1] + q[1]) / 2 - ux * b2];
      return '<path d="M' + s[0] + ' ' + s[1] + 'Q' + m[0] + ' ' + m[1] + ' ' + e[0] + ' ' + e[1] + '" fill="none" stroke="var(--bad)" stroke-width="2.5" stroke-dasharray="11 4 3 4"/>' + head(m, e, 0.92, "var(--bad)");
    };
    S.deadlock = function (p, label) { var q = xy(p); return S.octagon([q[0] - 34, q[1] - 5]) + '<text x="' + (q[0] - 16) + '" y="' + q[1] + '" style="fill:var(--bad);font-weight:700">' + label + '</text>'; };

    S.cross = function (p) { var q = xy(p); return '<path d="M' + (q[0] - 9) + ' ' + (q[1] - 9) + 'l18 18M' + (q[0] + 9) + ' ' + (q[1] - 9) + 'l-18 18" stroke="var(--bad)" stroke-width="3.5" fill="none"/>'; };
    /* Zone or equipment rectangle from (x0,y0) to (x1,y1). */
    S.zone = function (x0, y0, x1, y1, label, c) {
      var a = xy([x0, y1]), b = xy([x1, y0]);
      return '<rect x="' + a[0] + '" y="' + a[1] + '" width="' + (b[0] - a[0]) + '" height="' + (b[1] - a[1]) + '" rx="4" fill="' + col(c || "lane") + '" fill-opacity=".10" stroke="' + col(c || "lane") + '" stroke-width="1.5"/>' +
        (label ? '<text x="' + (a[0] + 6) + '" y="' + (a[1] + 17) + '" class="nid">' + label + '</text>' : "");
    };
    /* Polygon: dashed = warning area, solid = protective area. */
    S.area = function (points, c, dashed) { return '<path d="' + d(points) + 'Z" fill="' + col(c) + '" fill-opacity="' + (dashed ? ".06" : ".18") + '" stroke="' + col(c) + '" stroke-width="2"' + (dashed ? ' stroke-dasharray="6 4"' : "") + '/>'; };
    S.person = function (p) { var q = xy(p); return '<circle cx="' + q[0] + '" cy="' + (q[1] - 11) + '" r="7" fill="var(--fg)"/><path d="M' + (q[0] - 12) + ' ' + (q[1] + 14) + 'v-7a12 10 0 0 1 24 0v7z" fill="var(--fg)"/>'; };
    S.parking = function (p) { return text(p, "P", { dy: 5 }); };
    /* Dimension line with a label; `off` moves it down in pixels. */
    S.dim = function (a, b, label, off) {
      var p = xy(a), q = xy(b), o2 = off || 0;
      return '<path d="M' + p[0] + ' ' + (p[1] + o2 - 5) + 'v10M' + q[0] + ' ' + (q[1] + o2 - 5) + 'v10M' + p[0] + ' ' + (p[1] + o2) + 'L' + q[0] + ' ' + (q[1] + o2) + '" stroke="var(--muted)" fill="none"/>' +
        '<text x="' + ((p[0] + q[0]) / 2) + '" y="' + ((p[1] + q[1]) / 2 + o2 + 17) + '" text-anchor="middle" class="nid">' + label + '</text>';
    };

    S.svg = function (body, label) {
      var defs = ["a", "b", "c", "g", "bad"].map(function (c) { return '<pattern id="' + id + c + '" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="7" stroke="var(--' + c + ')" stroke-width="2.5"/></pattern>'; }).join("");
      /* Narrow drawings are centred instead of being blown up to the card width. */
      var w = Math.max(W, 640), dx = (w - W) / 2;
      return '<svg viewBox="' + (-dx) + ' 0 ' + w + ' ' + H + '" role="img" aria-label="' + label + '"><defs>' + defs + '</defs>' + body + '</svg>';
    };
    return S;
  }

  /* Draws `steps` inside #id. Each is [title, text, function returning an svg string];
   * title and text are a string or a [Korean, English] pair. */
  function stepper(id, steps) {
    var el = document.getElementById(id), i = 0;
    function pick(v) { return typeof v === "string" ? v : t(v[0], v[1]); }
    el.innerHTML = '<div></div><div class="steps"><button type="button"></button><button type="button"></button><span class="count"></span></div><p class="say" aria-live="polite"></p>';
    var fig = el.children[0], bar = el.children[1], say = el.children[2], prev = bar.children[0], next = bar.children[1], count = bar.children[2];
    el.style.display = "grid";
    el.style.gap = "10px";
    function draw() {
      fig.innerHTML = steps[i][2]();
      say.innerHTML = "<b>" + pick(steps[i][0]) + "</b>" + pick(steps[i][1]);
      prev.textContent = t("이전", "Back");
      next.textContent = t("다음", "Next");
      count.textContent = (i + 1) + " / " + steps.length;
      prev.disabled = i === 0;
      next.disabled = i === steps.length - 1;
    }
    prev.onclick = function () { i--; draw(); };
    next.onclick = function () { i++; draw(); };
    onLang(draw);
  }

  return { stage: stage, stepper: stepper, t: t, onLang: onLang };
})();
