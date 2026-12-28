/* The cards of TC.html. Coordinates are those of the test scene each card names, in metres.
 * `bad` draws how the case got stuck; `ok` draws only what that test asserts. */
(function () {
  var t = PK.t, WAIT = { wait: 1 };

  /* Cuts the drawing to its own width: the kit widens narrow ones for a full-width card. */
  function draw(S, body, label) {
    var w = Math.max(S.width, 430), x = (w - S.width) / 2;
    return S.svg(body, label).replace(/viewBox="[^"]*"/, 'viewBox="' + (-x) + ' 0 ' + w + ' ' + S.height + '"');
  }
  function R(S, p, c, o) { return S.hold(p, c, S.ring) + S.robot(p, c, c.toUpperCase(), o); }
  function stage(o) { var S = PK.stage(o); S.ring = o.ring; return S; }
  function line(prefix, from, to, back) {
    var out = [];
    for (var i = from; i < to; i++) out.push(back ? [prefix + (i + 1), prefix + i] : [prefix + i, prefix + (i + 1)]);
    return out;
  }
  function row(prefix, from, to, step, y) {
    var out = {};
    for (var i = from; i <= to; i++) out[prefix + i] = [i * step, y];
    return out;
  }
  function join() { return Object.assign.apply(null, [{}].concat([].slice.call(arguments))); }
  /* Labels under (or over) every node of a row. */
  function under(prefix, from, to, dy) {
    var out = {};
    for (var i = from; i <= to; i++) out[prefix + i] = [0, dy];
    return out;
  }
  function owner(c) { return c ? t("구역: " + c + "의 것", "Zone: " + c + "'s") : t("구역", "Zone"); }

  function named(S, box, c, at, name) {
    return S.zone(box[0], box[1], box[2], box[3], "", c ? c.toLowerCase() : "lane") + S.text(at, name || owner(c), { anchor: "start", cls: "nid" });
  }

  /* zone_on_a_line and scenes built on it: N0 to N9, the zone over N4 and N5. */
  function zoneLine(from, to, more, links, labels, view, crossed) {
    var S = stage({ nodes: join(row("N", from, to, 4, 0), more || {}), links: line("N", from, to).concat(links || []), scale: 12.5, pad: 30, ring: 20, view: view, labels: join(under("N", from, to, 36), labels || {}) });
    S.z = function (c) { return crossed ? named(S, [14, -5, 22, 5], c, [16.4, 3.6], c && t(c + "의 것", c + "'s")) : named(S, [14, -5, 22, 5], c, [14.4, 3.6]); };
    return S;
  }
  var L01 = stage({ nodes: join(row("T", 3, 9, 4, 0), row("B", 2, 8, 4, 2)), links: line("T", 3, 9).concat(line("B", 2, 8, true)), scale: 14.5, pad: 26, ring: 17, view: [8, -5, 36, 5], labels: join(under("T", 3, 9, 40), under("B", 2, 8, -28)) });
  function zones01(a, b) { return L01.zone(14, -5, 22, 5, "", a[1]) + L01.zone(22, -5, 30, 5, "", b[1]) + L01.text([14.4, -4.6], a[0], { anchor: "start", cls: "nid" }) + L01.text([22.4, -4.6], b[0], { anchor: "start", cls: "nid" }); }
  var L05 = zoneLine(2, 9, null, null, null, [8, -5, 36, 5]);
  var L06 = stage({ nodes: join(row("N", 0, 7, 4, 0), { U: [16, -12], V: [16, 12], Q: [8, 12] }), links: line("N", 0, 7, true).concat([["U", "N4"], ["N4", "V"], ["N2", "Q"]]), scale: 12, pad: 34, ring: 20, view: [0, -12, 28, 12], labels: join(under("N", 0, 7, 36), { N3: [0, -28], N4: [20, 28], N2: [-20, 34], N6: [18, 28], U: [-32, 5], V: [32, 5], Q: [-28, 5] }) });
  var L08 = zoneLine(1, 7, { U: [16, -12], V: [16, 12] }, [["U", "N4"], ["N4", "V"]], { N4: [20, 28], U: [-32, 5], V: [32, 5] }, [4, -12, 28, 12], true);
  var L22 = zoneLine(1, 9, { T: [12, -12], S: [8, 12], E: [24, -12] }, [["N3", "T"], ["S", "N3"], ["N6", "E"]], { N3: [-14, 44], N6: [20, 28], T: [32, 5], S: [28, 5], E: [32, 5] }, [4, -12, 36, 12]);

  /* entry_pair: a one-link lane between E1 and E2, and what each scene adds to it. */
  function pair(more, links, labels, scale) {
    return stage({ nodes: join({ E1: [0, 0], E2: [4, 0], P: [-4, 0], O: [0, -4], Q: [4, 4], G: [8, 0] }, more || {}), links: [["E1", "E2", "two"], ["P", "E1"], ["E1", "O"], ["Q", "E2"], ["E2", "G"]].concat(links || []), scale: scale || 26, pad: 40, ring: 20, labels: join({ E1: [-14, -28], E2: [20, -28], P: [0, 38], O: [-30, 5], Q: [28, 5], G: [6, -28] }, labels || {}) });
  }
  var P07 = pair();
  var P15 = pair({ W: [0, -8], X: [12, 0], Y: [12, -8] }, [["O", "W"], ["G", "X"], ["X", "Y"], ["Y", "W"]], { W: "none", X: [28, 5], Y: [28, 5], G: [0, 38] }, 21);
  var P17 = pair({ K: [8, -4] }, [["O", "K"], ["K", "G"]], { K: [28, 5] });

  var L11 = stage({ nodes: join(row("M", 1, 8, 4, 0), { W: [20, -4], X: [24, 4] }), links: line("M", 1, 8).concat([["M5", "W", "two"], ["M6", "X"]]), scale: 13, pad: 30, ring: 18, labels: join(under("M", 1, 8, 34), { M5: [6, -26], M6: [16, 32], W: "none", X: [32, 5] }) });
  var Q13 = stage({ nodes: { a: [0, 0], b: [8, 0], c: [8, 8], d: [0, 8] }, links: [["a", "b", "two"], ["c", "d", "two"], ["b", "c"], ["d", "a"]], scale: 25, pad: 46, labels: { a: [-34, 6], b: [34, 6], c: [34, 6], d: [-34, 6] } });

  /* wait_core: A, M and B 10 m apart. The close view shows the arrival radius (0.2 m) at true scale. */
  var L19 = stage({ nodes: { A: [0, 0], M: [10, 0], B: [20, 0] }, links: [["A", "M", "two"], ["M", "B", "two"]], scale: 17, pad: 40, view: [0, -1.5, 20, 1.5], labels: { A: "none", M: "none", B: [0, 38] } });
  function near(node, links, view) {
    var nodes = {};
    nodes[node] = [0, 0];
    nodes._l = [-0.62, 0]; nodes._r = [0.62, 0];
    var labels = { _l: "none", _r: "none" };
    labels[node] = [0, 26];
    var S = stage({ nodes: nodes, links: links, scale: 260, pad: 30, view: view, labels: labels });
    S.net = function () {
      var o = S.xy([0, 0]);
      return S.graph(["_l", "_r"]) +
        '<path d="M' + S.xy([-0.62, 0]).join(" ") + 'L' + S.xy([-0.03, 0]).join(" ") + 'M' + S.xy([0.03, 0]).join(" ") + 'L' + S.xy([0.62, 0]).join(" ") + '" stroke="var(--lane)" stroke-width="2"/>' +
        '<circle cx="' + o[0] + '" cy="' + o[1] + '" r="' + 0.2 * 260 + '" fill="none" stroke="var(--lane)" stroke-width="1.5" stroke-dasharray="3 4"/>';
    };
    return S;
  }
  var C18 = near("E1", [], [-0.62, -0.32, 0.62, 0.32]);
  var C21 = near("M", [], [-0.62, -0.32, 0.62, 0.32]);

  var L20 = stage({ nodes: { Q: [0, 0], Z1: [4, 0], Z2: [4, 4], X: [0, 4], W: [-4, 4], D: [-4, 0] }, links: [["Q", "Z1"], ["Z1", "Z2"], ["Z2", "X"], ["X", "W"], ["Q", "D"], ["X", "Q", "two"]], scale: 32, pad: 42, view: [-4, -0.5, 6, 4.5], labels: { Q: [0, 40], Z1: [20, -12], Z2: [20, 22], X: [0, -30], W: [0, -30], D: [0, 40] } });
  function zone20(c) { return L20.zone(2, -1, 6, 5, owner(c), c ? c.toLowerCase() : "lane"); }

  /* ring_of_three with a longer way round for each. */
  function ring(ports) {
    var S = stage({ nodes: { a: [0, 0], b: [8, 0], c: [4, 8], Ta: [12, 0], Tb: [4, 12], Tc: [-4, 0], wa: [8, -4], wb: [12, 8], wc: [-4, 8] }, links: [["a", "b"], ["b", "c"], ["c", "a"], ["b", "Ta"], ["c", "Tb"], ["a", "Tc"], ["a", "wa"], ["wa", "Ta"], ["b", "wb"], ["wb", "Tb"], ["c", "wc"], ["wc", "Tc"]], scale: 19, pad: 40, ring: 20, labels: { a: [-18, 34], b: [30, -12], c: [32, 6], Ta: [0, 34], Tb: [0, -22], Tc: [0, 34], wa: [0, 26], wb: [26, 5], wc: [-26, 5] } });
    S.ends = function () {
      return ["Ta", "Tb", "Tc"].map(function (n) {
        var q = S.xy(n);
        return ports ? '<rect x="' + (q[0] - 14) + '" y="' + (q[1] - 14) + '" width="28" height="28" rx="3" fill="var(--lane)" fill-opacity=".14" stroke="var(--lane)" stroke-width="1.5"/>' : S.parking(n);
      }).join("");
    };
    S.stuck = function () {
      return S.graph() + S.ends() + S.waits("a", "b", -34) + S.waits("b", "c", -34) + S.waits("c", "a", -34) + R(S, "a", "a", WAIT) + R(S, "b", "b", WAIT) + R(S, "c", "c", WAIT);
    };
    S.turned = function () {
      return S.graph() + S.ends() + S.path(["a", "wa", "Ta"], "a") + S.waits("b", "c", -34) + S.waits("c", "a", -34) + S.cross([4, 0]) + R(S, "a", "a") + R(S, "b", "b", WAIT) + R(S, "c", "c", WAIT);
    };
    return S;
  }
  var L25 = ring(false), L29 = ring(true);

  /* dock_off_a_line with a way round by O. */
  var D26 = stage({ nodes: { P: [-4, 0], E: [0, 0], G: [4, 0], D: [0, 4], O: [0, -4] }, links: [["P", "E"], ["E", "G"], ["E", "D", "two"], ["D", "G"], ["P", "O"], ["O", "G"]], scale: 30, pad: 46, labels: { P: [-36, 6], E: [-26, -22], G: [32, 6], D: [-50, 6], O: [0, 40] } });
  function dock(name) { return D26.zone(-1.1, 2.9, 1.1, 5.1, "", "lane") + D26.text("D", name, { dx: 40, dy: -14, cls: "nid", anchor: "start" }); }
  function DOCK() { return dock(t("도크", "Dock")); }
  function PORT() { return dock(t("설비 도크", "Machine dock")); }

  var L28 = stage({ nodes: join(row("N", 1, 8, 1, 0), { B: [4, -6] }), links: line("N", 1, 8).concat([["B", "N4"]]), scale: 48, pad: 44, view: [1, -6, 8, 0], labels: join(under("N", 1, 8, 36), { N3: [-8, 42], N4: [16, 38], B: [32, 5] }) });
  var L30 = stage({ nodes: { A: [0, 0], M: [5, 0], N: [5, 5], B: [9, 0], W: [9, 6] }, links: [["A", "M", "two"], ["M", "N", "two"], ["M", "B", "two"], ["B", "W", "two"]], scale: 32, pad: 42, view: [0, -1, 9.6, 6], labels: { A: [0, 30], M: [0, 44], N: [-26, 5], B: [0, 44], W: "none" } });
  function field() { return L30.area([[3.6, -0.75], [9.5, -0.75], [9.5, 0.75], [3.6, 0.75]], "bad"); }
  var L31 = stage({ nodes: { N3: [0, 0], G: [-4, 0], N1: [4, 4], CH: [4, -4], X: [8, -4], W2: [8, 4], Y: [4, 8] }, links: [["N1", "Y", "two"], ["N3", "N1", "two"], ["N3", "CH", "two"], ["CH", "X", "two"], ["N3", "G", "two"], ["N1", "W2", "two"]], scale: 24, pad: 38, ring: 20, view: [-4, -5, 8, 8], labels: { N3: [0, 38], G: [0, 38], N1: [26, -12], CH: [22, -12], X: [34, 5], W2: "none", Y: [22, 5] } });
  function zone31(c) { return named(L31, [2, -5, 6, 5], c, [2.4, 0.5]); }

  /* merge_beside_a_link_with_a_way_aside, from 6.5 m up the 16 m link to M: its start is below the drawing. */
  var L33 = stage({ nodes: { M: [0, 16], V: [5.25, 12], W: [1.25, 12], D: [5.25, 8], O: [0, 20], P: [0, 24], Q: [8, 20] }, links: [["V", "W"], ["W", "M"], ["M", "O"], ["O", "P"], ["O", "Q"], ["W", "D"], ["D", "V", "two"]], scale: 19, pad: 32, ring: 18, view: [-1, 6.5, 8.5, 24], labels: { M: [-38, 5], V: [28, 5], W: [22, -16], D: [28, 5], O: [-26, 5], P: [-30, 5], Q: [0, 38] } });
  L33.net = function () {
    var from = L33.xy([0, 6.5]), to = L33.xy("M"), head = L33.xy([0, 13.6]);
    return '<path d="M' + from.join(" ") + "L" + to.join(" ") + '" stroke="var(--lane)" stroke-width="2"/><path d="M' + head.join(" ") + 'l6 12h-12z" fill="var(--lane)"/>' + L33.graph() + L33.parking("D");
  };

  var TP = {
    "TP-01": ["마주 선 두 대", "Two robots face to face"], "TP-02": ["갈 만큼만 길 내주기", "Only as much way as needed"], "TP-03": ["한 자리에 한 대", "One robot to a spot"],
    "TP-04": ["양방향 통로 한 방향", "A two-way lane, one way at a time"], "TP-05": ["교차로 들어가는 조건", "Entering a junction"], "TP-06": ["길이 막히면 돌아간다", "Taking another way"],
    "TP-07": ["일 없는 로봇 비켜 세우기", "Moving idle robots aside"], "TP-10": ["서로 기다림 찾기", "Finding robots that wait for each other"], "TP-11": ["끝나면 대기 자리로", "To a waiting spot when done"],
    "TP-14": ["도크 입구 지키기", "Keeping a dock's entry"]
  };

  /* Cases a policy page already draws: [name, English name, page]. */
  var DRAWN = {
    "02": ["한 지점을 두 대가 함께 받음", "Two robots let onto one spot", "TP-03"],
    "03": ["좁은 통로에서 마주 섬", "Head on in a narrow lane", "TP-04"],
    "04": ["교차로 출구에 다른 로봇이 섬", "Way out of the junction taken", "TP-05"],
    "09": ["다음 일이 없는 로봇이 길을 막음", "A robot with no way on in the way", "TP-06"],
    "10": ["쉬는 로봇이 길을 막음", "An idle robot in the way", "TP-07"],
    "12": ["마주 섰는데 돌아갈 길이 없음", "Face to face with no way round", "TP-01"],
    "14": ["세 대가 꼬리를 물고 기다림", "Three robots each waiting for the next", "TP-10"],
    "16": ["도크에서 나올 자리에 다른 로봇이 섬", "The spot out of a dock taken", "TP-14"],
    "23": ["교차로 앞에서 계속 순서가 밀림", "Passed over at a junction again and again", "TP-05"],
    "24": ["지점 사이에 선 로봇이 안 보임", "A robot between spots goes unseen", "TP-03"],
    "32": ["충전기가 줄지은 통로를 못 지나감", "Held before a row of chargers", "TP-02"]
  };

  /* title, ledger (the name in the case catalogue), def, bad, rule, sees (what the test asserts), tp, test. */
  var CASES = [
    { id: "01", title: ["맞붙은 두 교차로를 하나씩 받아 서로 막힘", "Two joined junctions, taken one each"], ledger: "상호 구역 점유 교착",
      bad: ["A는 왼쪽 구역 안에서 오른쪽 구역을, B는 오른쪽 구역 안에서 왼쪽 구역을 기다립니다. 구역에는 한 대만 들어가므로 둘 다 못 움직입니다.", "A, inside the left zone, waits for the right one. B, inside the right zone, waits for the left one. A zone takes one robot, so neither moves."],
      rule: ["맞붙은 구역은 한꺼번에 받을 때만 들어갑니다.", "Zones that touch are entered only once both are given."],
      sees: ["두 대 모두 끝까지 갑니다. 한 구역에 두 대가 함께 있는 때가 없습니다.", "Both drive to the end, and no zone ever holds two robots."],
      figBad: function () { return draw(L01, zones01([t("A의 것", "A's"), "a"], [t("B의 것", "B's"), "b"]) + L01.graph() + L01.waits("T5", [27, 0], -34) + L01.waits("B6", [17, 2], -34) + R(L01, "T5", "a", WAIT) + R(L01, "B6", "b", WAIT), t("A와 B가 서로의 구역을 기다리는 장면", "A and B wait for each other's zone")); },
      figOk: function () { return draw(L01, zones01(["", "lane"], ["", "lane"]) + L01.graph() + L01.path(["T3", "T9"], "a", 0, 1) + L01.path(["B8", "B2"], "b", 0, 1) + R(L01, "T9", "a") + R(L01, "B2", "b"), t("두 대가 모두 끝에 도착한 장면", "Both robots at their ends")); },
      tp: "TP-05", test: "abutting_zones" },
    { id: "05", title: ["뒤 로봇이 먼저 허가를 받아 앞 로봇이 못 감", "The robot behind is let in first"], ledger: "진입 허가 역전",
      bad: ["A가 구역을 받았지만 B가 앞을 막아 들어갈 수 없습니다. B는 A가 가진 구역을 기다립니다.", "A holds the zone but cannot reach it past B. B waits for the zone A holds."],
      rule: ["구역은 바로 들어갈 수 있는 로봇에게만 줍니다.", "A zone goes only to a robot that can drive straight in."],
      sees: ["두 대 모두 구역을 지나 끝까지 갑니다.", "Both drive through the zone to the end."],
      figBad: function () { return draw(L05, L05.z("A") + L05.graph() + L05.waits("N2", "N3", 40) + L05.waits("N3", [18, 0], 56) + R(L05, "N2", "a", WAIT) + R(L05, "N3", "b", WAIT), t("A가 구역을 쥐고 B 뒤에 막힌 장면", "A holds the zone but is stuck behind B")); },
      figOk: function () { return draw(L05, L05.z() + L05.graph() + L05.path(["N2", "N8"], "a", 5, 1) + L05.path(["N3", "N9"], "b", -5, 1) + R(L05, "N8", "a") + R(L05, "N9", "b"), t("두 대가 모두 구역을 지난 장면", "Both robots past the zone")); },
      tp: "TP-05", test: "zone_granted_behind" },
    { id: "06", title: ["구역 끝에 걸친 지점을 출구로 잘못 봄", "A spot on the zone's edge taken for its way out"], ledger: "경계 노드 출구 오판",
      bad: ["A는 왼쪽으로 갑니다. 들어오는 쪽 경계의 N6을 나가는 곳으로 잘못 보고 A를 들였습니다. 진짜 출구 N2에는 B가 서 있어 A는 구역 안에서 멈춥니다. C는 구역이 비기를 기다립니다.", "A drives left. N6, on the edge it comes in by, was taken for its way out, so A was let in. B stands at N2, the real way out, and A stops inside. C waits for the zone."],
      rule: ["출구는 구역을 완전히 벗어나는 첫 지점입니다. 거기가 비어야 들입니다.", "The way out is the first spot fully clear of the zone. Only when it is free is a robot let in."],
      sees: ["B가 N2를 떠나기 전에 C가 먼저 건너갑니다. A도 결국 끝까지 갑니다.", "C crosses before B leaves N2. A gets to its end too."],
      figBad: function () { return draw(L06, named(L06, [12, -5, 24, 5], "A", [16.5, 3.5]) + L06.graph() + L06.waits("N3", "N2", 34) + L06.waits("U", "N3", -30) + R(L06, "N3", "a", WAIT) + R(L06, "N2", "b") + R(L06, "U", "c", WAIT), t("A가 구역 안에 갇혀 C를 막은 장면", "A is stuck inside the zone and keeps C out")); },
      figOk: function () { return draw(L06, named(L06, [12, -5, 24, 5], "", [16.5, 3.5]) + L06.graph() + L06.path(["U", "V"], "c", 0, 1) + R(L06, "N2", "b") + R(L06, "V", "c"), t("B가 서 있는 동안 C가 건너간 장면", "C has crossed while B still stands")); },
      tp: "TP-05", test: "zone_boundary_exit" },
    { id: "07", title: ["짧은 통로 양 끝에서 서로의 자리로 가려 함", "Each at one end of a short lane, wanting the other's spot"], ledger: "통로 양단 상호 대기 교착",
      bad: ["B는 E2에서 일을 마치고 통로를 건너려 합니다. 그사이 A가 반대쪽 E1에 들어왔습니다. 서로 상대의 자리가 비기를 기다립니다.", "B, done at E2, is to cross the lane. Meanwhile A came to E1 at the other end. Each waits for the other's spot."],
      rule: ["반대쪽 끝의 로봇이 이 통로로 오거나 아직 갈 곳을 모르면, 통로를 건널 로봇은 입구에도 서지 않습니다.", "While a robot at the far end drives through the lane next, or does not know its next way yet, one due to cross does not even come to the mouth."],
      sees: ["A가 언제 출발하든 두 대 모두 끝까지 갑니다.", "Whenever A sets off, both drive to the end."],
      figBad: function () { return draw(P07, P07.graph() + P07.waits("E1", "E2", 44) + P07.waits("E2", "E1", 44) + R(P07, "E1", "a", WAIT) + R(P07, "E2", "b", WAIT), t("A와 B가 통로 양 끝에서 서로를 기다리는 장면", "A and B wait for each other at the ends of the lane")); },
      figOk: function () { return draw(P07, P07.graph() + P07.path(["P", "E1", "E2", "G"], "a", -5, 1) + P07.path(["E2", "E1", "O"], "b", 5, 1) + R(P07, "G", "a") + R(P07, "O", "b"), t("A는 G에, B는 O에 도착한 장면", "A at G and B at O")); },
      tp: "TP-04", test: "lane_end_swap" },
    { id: "08", title: ["못 들어가는 로봇이 교차로를 혼자 쥠", "A junction held by a robot that cannot go in"], ledger: "미진입 허가 독점 차단",
      bad: ["A의 출구 N6에 B가 쉬고 있어 A는 들어갈 수 없습니다. 그런데도 A가 구역을 쥐고 있어, 지나갈 수 있는 C까지 막힙니다.", "B rests at N6, A's way out, so A cannot go in. A holds the zone all the same, and C, which could cross, is kept out."],
      rule: ["출구가 막힌 로봇은 구역을 요청하지 않습니다.", "A robot whose way out is taken does not ask for the zone."],
      sees: ["C는 건너갑니다. A만 출구가 비기를 기다립니다.", "C crosses. Only A is left, waiting for its way out."],
      figBad: function () { return draw(L08, L08.z("A") + L08.graph() + L08.waits("N3", "N6", 60) + L08.waits("U", "N3", -30) + R(L08, "N3", "a", WAIT) + R(L08, "N6", "b") + R(L08, "U", "c", WAIT), t("A가 못 들어가면서 구역을 쥐어 C를 막은 장면", "A holds the zone it cannot enter and keeps C out")); },
      figOk: function () { return draw(L08, L08.z() + L08.graph() + L08.path(["U", "V"], "c", 0, 1) + L08.waits("N3", "N6", 60) + R(L08, "N3", "a", WAIT) + R(L08, "N6", "b") + R(L08, "V", "c"), t("C가 건너가고 A만 기다리는 장면", "C has crossed and only A waits")); },
      tp: "TP-05", test: "zone_granted_no_exit" },
    { id: "11", title: ["비켜 세우기가 되풀이되어 새 일을 못 함", "Moved aside again and again, never starting its work"], ledger: "유휴 로봇 반복 밀어내기",
      bad: ["B는 A의 길을 막아 P로 비키라는 지시를 받습니다. 그 무렵 X로 가는 일도 들어옵니다. 비키라는 지시가 되풀이되어 B는 일을 시작하지 못합니다.", "B is in A's way and is told to move to P. About then it is also given work at X. Told to move aside over and over, it never starts."],
      rule: ["일을 받은 로봇은 비켜 세우지 않습니다. 일하러 가면서 길이 빕니다.", "A robot given work is not moved aside. Going to its work clears the way."],
      sees: ["일이 언제 들어오든 B는 X에, A는 M8에 도착합니다.", "Whenever the work comes in, B gets to X and A to M8."],
      figBad: function () { return draw(L11, L11.graph() + L11.parking("W") + L11.path(["M5", "W"], "b") + L11.waits("M4", "M5", 40) + R(L11, "M4", "a", WAIT) + R(L11, "M5", "b"), t("B가 비키라는 지시를 되풀이해 받는 장면", "B is told to move aside over and over")); },
      figOk: function () { return draw(L11, L11.graph() + L11.parking("W") + L11.path(["M1", "M8"], "a", 0, 1) + R(L11, "M8", "a") + R(L11, "X", "b"), t("A는 M8에, B는 X에 도착한 장면", "A at M8 and B at X")); },
      tp: "TP-07", test: "push_livelock" },
    { id: "13", title: ["통로를 쓰지 않는 로봇 때문에 셋이 함께 멈춤", "Three held up by a robot that does not use the lane"], ledger: "통로 끝 오판 고리 교착",
      bad: ["C는 빈 a로 가려 합니다. 관제가 통로 건너편 b의 A를 통로를 쓰는 로봇으로 잘못 보아 C를 세웠습니다. A는 B를, B는 C를 기다립니다.", "C wants to go to a, which is free. The fleet took A, at the far end of the lane, for a robot using the lane and held C. A waits for B and B waits for C."],
      rule: ["통로 끝의 로봇은 다음 길이 그 통로일 때만 통로를 쥡니다. A의 다음 길은 c 쪽입니다.", "A robot at a lane's end holds the lane only if it drives through it next. A drives on toward c."],
      sees: ["세 대가 모두 두 지점씩 나아갑니다.", "All three drive two spots on."],
      figBad: function () { return draw(Q13, Q13.graph() + Q13.waits("b", "c", -34) + Q13.waits("c", "d", -40) + Q13.waits("d", "b", 0) + R(Q13, "b", "a", WAIT) + R(Q13, "c", "b", WAIT) + R(Q13, "d", "c", WAIT), t("세 대가 고리에서 서로를 기다리는 장면", "Three robots wait for each other round the ring")); },
      figOk: function () { return draw(Q13, Q13.graph() + Q13.path(["b", "c", "d"], "a", 0, 1) + Q13.path(["d", "a", "b"], "c", 0, 1) + R(Q13, "d", "a") + R(Q13, "a", "b") + R(Q13, "b", "c"), t("세 대가 두 지점씩 나아간 장면", "Each robot two spots on")); },
      tp: "TP-04", test: "ring_held_by_lane_end" },
    { id: "15", title: ["비켜 준다는 길이 기다리는 로봇 쪽으로 남", "Moved aside straight into the robot that waits"], ledger: "회피 경로 역행 교착",
      bad: ["E1로 오는 A를 위해 쉬던 B를 P로 비키게 했습니다. 가장 짧은 길이 통로를 거슬러 E1을 지납니다. B는 A가 받은 E1을, A는 B가 선 E2를 기다립니다.", "B, idle, is moved to P for A, which is coming to E1. Its shortest way runs back through the lane past E1. B waits for E1, which is A's, and A for E2, where B stands."],
      rule: ["비키는 길은 기다리는 로봇이 서 있거나 받은 지점을 지나지 않습니다.", "The way aside keeps off every spot the waiting robot stands at or was given."],
      sees: ["B는 G · X · Y를 거치는 긴 길로 갑니다. 그런 길이 없으면 B를 움직이지 않습니다.", "B is sent the long way, by G, X and Y. Where there is no such way it is not moved."],
      figBad: function () { return draw(P15, P15.graph() + P15.parking("W") + P15.path(["E2", "E1", "O", "W"], "b") + P15.resv("E1", "a", 20) + P15.waits("E2", "E1", 34) + P15.waits([-2, 0], "E2", 60) + R(P15, [-2, 0], "a", WAIT) + R(P15, "E2", "b", WAIT), t("B의 비키는 길이 A 쪽으로 난 장면", "B's way aside runs toward A")); },
      figOk: function () { return draw(P15, P15.graph() + P15.parking("W") + P15.path(["E2", "G", "X", "Y", "W"], "b") + P15.resv("E1", "a", 20) + R(P15, [-2, 0], "a") + R(P15, "E2", "b"), t("B가 먼 길로 비키는 장면", "B is sent aside the long way")); },
      tp: "TP-07", test: "aside_through_the_waiter" },
    { id: "17", title: ["이미 떠난 로봇을 계속 피해 돌아갈 길이 없음", "Still keeping off a robot that has gone"], ledger: "낡은 회피 노드",
      bad: ["A는 전에 O에 있던 로봇을 피해 돌아간 적이 있습니다. 그 로봇은 떠났는데 O를 계속 피합니다. E2에는 B가 있으므로 갈 길이 없습니다.", "A was once sent round a robot at O. That robot has gone, but O is still kept off. With B at E2, A has no way left."],
      rule: ["지금도 로봇이 서 있는 자리만 피합니다.", "Only spots where a robot still stands are kept off."],
      sees: ["A는 E2만 피해 다시 길을 받습니다. 이 지도에서는 O를 지나는 길입니다.", "A is sent round again, keeping off E2 alone. On this map that is the way by O."],
      figBad: function () { return draw(P17, P17.graph() + P17.cross("O") + P17.waits("E1", "E2", 44) + R(P17, "E1", "a", WAIT) + R(P17, "E2", "b"), t("O가 비었는데도 피해서 A가 갈 곳이 없는 장면", "O is free yet kept off, so A has no way")); },
      figOk: function () { return draw(P17, P17.graph() + P17.path(["E1", "O", "K", "G"], "a") + R(P17, "E1", "a") + R(P17, "E2", "b"), t("A가 O를 지나 돌아가는 장면", "A is sent round by O")); },
      tp: "TP-06", test: "stale_way_round" },
    { id: "18", title: ["지점 가장자리에 선 로봇을 지점 밖으로 봄", "Standing on a spot's edge, read as off it"], ledger: "도착 반경 경계 이탈",
      bad: ["로봇은 도착 범위(점선 원, 반지름 0.2 m)에 닿으면 멈추므로 가장자리에 섭니다. 아주 조금 바깥이면 어느 지점에도 없는 로봇이 됩니다. 관제는 A를 돌려보내지 못했습니다.", "A robot stops as it reaches the arrival circle (dashed, 0.2 m), so it stands on its edge. A hair outside, it counted as at no spot, and the fleet could not send A round."],
      rule: ["지점에 섰는지 볼 때 5 cm 여유를 둡니다.", "Standing at a spot is judged with 5 cm to spare."],
      sees: ["가장자리에 서 있어도, 돌아갈 길이 있는 A를 돌려보냅니다.", "Even on the edge, A, the one with a way round, is sent round."],
      figBad: function () { return draw(C18, C18.net() + C18.robot([-0.205, 0], "a", "A", WAIT) + C18.text([0, 0.2], t("도착 범위", "Arrival circle"), { dy: -8, cls: "nid" }), t("A가 도착 범위의 가장자리에 선 장면", "A stands on the edge of the arrival circle")); },
      figOk: function () { return draw(P17, P17.graph() + P17.path(["E1", "O", "K", "G"], "a") + P17.waits("E2", "E1", 44) + R(P17, "E1", "a") + R(P17, "E2", "b", WAIT), t("A가 O로 돌아가는 장면", "A is sent round by O")); },
      tp: "TP-06", test: "of_two_facing_the_one_with_a_way_round_is_sent_round" },
    { id: "19", title: ["길 한가운데서 불러 세워 다시 출발하지 못함", "Called back mid-way and unable to set off again"], ledger: "링크 위 불러오기 고립",
      bad: ["대기 자리로 가던 A에게 일을 주려고 이동을 취소했습니다. A는 두 지점 사이에서 길을 가로질러 보고 멈췄습니다. 길 위에서는 돌 수 없어 출발할 곳이 없습니다.", "A, on its way to a waiting spot, was called back for work. It stopped between two spots, facing across the way. Robots do not turn there, so it can set off for nothing."],
      rule: ["선 자리에서 바로 출발할 수 있을 때만 불러 세웁니다.", "A robot is called back only where it could set off again."],
      sees: ["일이 들어와도 이동을 취소하지 않습니다. A는 가던 길을 계속 갑니다.", "The move is not cancelled when work comes in. A drives on."],
      figBad: function () { return draw(L19, L19.graph() + L19.parking("A") + L19.parking("M") + L19.cross([12.4, 0]) + R(L19, [15, 0], "a", { wait: 1, heading: 90 }), t("A가 길 한가운데에서 가로로 선 장면", "A stands across the way between two spots")); },
      figOk: function () { return draw(L19, L19.graph() + L19.parking("A") + L19.parking("M") + L19.path([[15, 0], "M"], "a") + R(L19, [15, 0], "a", { heading: 90 }), t("A가 가던 대기 자리로 계속 가는 장면", "A keeps on to its waiting spot")); },
      tp: "TP-11", test: "a_robot_that_could_set_off_by_no_node_is_not_called_back" },
    { id: "20", title: ["곧 떠날 로봇 때문에 교차로에 못 들어감", "Kept out by a robot about to drive on"], ledger: "떠날 로봇이 쥔 구역 출구",
      bad: ["A의 출구 X에 B가 있어 A를 들이지 않습니다. 그런데 B는 A가 선 Q로 가려고 기다립니다. 서로를 기다립니다.", "B stands at X, A's way out, so A is not let in. But B is waiting to go to Q, where A stands. Each waits for the other."],
      rule: ["출구의 로봇이 구역을 지나지 않고 곧 떠날 로봇이면 A를 들입니다. A는 구역 안에서 출구를 기다립니다.", "If the robot at the way out will drive on clear of the zone, A is let in and waits inside."],
      sees: ["두 대 모두 끝까지 갑니다. A는 W에, B는 D에 도착합니다.", "Both drive to the end: A to W and B to D."],
      figBad: function () { return draw(L20, zone20() + L20.graph() + L20.waits("Q", "X", -40) + L20.waits("X", "Q", -40) + R(L20, "Q", "a", WAIT) + R(L20, "X", "b", WAIT), t("A와 B가 서로의 자리를 기다리는 장면", "A and B wait for each other's spot")); },
      figOk: function () { return draw(L20, zone20() + L20.graph() + L20.path(["Q", "Z1", "Z2", "X", "W"], "a", 0, 1) + L20.path(["X", "Q", "D"], "b", 0, 1) + R(L20, "W", "a") + R(L20, "D", "b"), t("A는 W에, B는 D에 도착한 장면", "A at W and B at D")); },
      tp: "TP-05", test: "zone_exit_held_by_one_driving_on" },
    { id: "21", title: ["지점 끝에서 돌다 멈춰 다시 출발하지 못함", "Stopped while turning on a spot's edge"], ledger: "노드 가장자리 회전 중 돌려보내기 고립",
      bad: ["A는 M에 닿아 다음 길 쪽으로 돌던 중에 멈췄습니다. M에서 0.21 m, 도착 범위 바로 바깥입니다. 길 위에 가로로 선 로봇으로 보여 출발할 곳이 없었습니다.", "A had reached M and was turning to its next way when it was stopped, 0.21 m from M and just outside the circle. Read as standing across the way, it could set off for nothing."],
      rule: ["출발할 곳을 찾을 때도 같은 여유로 지점에 섰는지 먼저 봅니다.", "Where a robot can set off from is judged with the same room to spare."],
      sees: ["A는 M에서 출발할 수 있는 로봇입니다. 길 한가운데에 같은 방향으로 섰다면 여전히 출발할 수 없습니다.", "A counts as able to set off from M. Halfway along the way, turned the same, it still does not."],
      figBad: function () { return draw(C21, C21.net() + C21.robot([-0.21, 0], "a", "A", { wait: 1, heading: 90 }) + C21.text([0, 0.2], t("도착 범위", "Arrival circle"), { dy: -8, cls: "nid" }), t("A가 도착 범위 바로 바깥에서 돌다 멈춘 장면", "A stopped mid-turn just outside the arrival circle")); },
      figOk: function () { return draw(C21, C21.net() + C21.hold([0, 0], "a", 65) + C21.robot([-0.21, 0], "a", "A", { heading: 90 }) + C21.text([0, 0.25], t("M에 선 것으로 봄", "Counts as at M"), { dy: -10, cls: "nid" }), t("A를 M에 선 로봇으로 보는 장면", "A counts as standing at M")); },
      tp: "TP-06", test: "a_robot_turned_on_the_edge_of_a_node_sets_off_from_it" },
    { id: "22", title: ["옆으로 빠질 로봇 뒤에서 교차로를 먼저 받음", "Given the junction from behind one turning off"], ledger: "옆으로 빠질 앞 로봇 뒤의 구역 허가",
      bad: ["B는 N3에서 T로 빠질 로봇이라 길을 막지 않는다고 보고 뒤의 A에게 구역을 줬습니다. C는 A의 구역을, B는 C가 선 N3을, A는 B를 기다립니다.", "B will turn off at N3 to T, so it was not counted as in the way and A, behind it, got the zone. C waits for A's zone, B for N3 where C stands, and A for B."],
      rule: ["구역 앞이 막혀 있으면, 막은 로봇이 곧 떠나더라도 구역을 요청하지 않습니다.", "With a robot in the way before the zone, none is asked for, even if that robot will turn off."],
      sees: ["세 대가 모두 끝까지 갑니다. C가 언제 N3에 와도 같습니다.", "All three drive to the end, whenever C comes to N3."],
      figBad: function () { return draw(L22, L22.z("A") + L22.graph() + L22.waits("N1", "N2", 34) + L22.waits("N2", "N3", 34) + L22.waits("N3", [18, 0], 50) + R(L22, "N1", "a", WAIT) + R(L22, "N2", "b", WAIT) + R(L22, "N3", "c", WAIT), t("세 대가 차례로 서로를 기다리는 장면", "Three robots wait for each other in turn")); },
      figOk: function () { return draw(L22, L22.z() + L22.graph() + R(L22, "E", "a") + R(L22, "T", "b") + R(L22, "N9", "c"), t("A는 E, B는 T, C는 N9에 도착한 장면", "A at E, B at T and C at N9")); },
      tp: "TP-05", test: "zone_granted_behind_one_turning_off" },
    { id: "25", title: ["대기 자리로 가던 로봇끼리 물고 기다림", "Robots on their way to waiting spots, stuck in a ring"], ledger: "대기 이동끼리의 고리",
      bad: ["세 대 모두 일을 마치고 대기 자리 P로 가는 중입니다. 저마다 다음 로봇이 선 자리를 기다립니다. 일하는 로봇의 고리만 풀어서 이 고리는 그대로 남았습니다.", "All three are done and on their way to waiting spots P, each waiting for the next one's spot. Only rings of robots at work were untangled, so this one stayed."],
      rule: ["관제가 보낸 이동도 일과 똑같이 돌려보냅니다.", "Moves the fleet itself sends are sent round just like work."],
      sees: ["세 대 중 한 대만 돌려보냅니다. 같은 대기 자리로, 기다리던 지점을 피해 다시 갑니다. 그림은 A가 뽑힌 경우입니다.", "Only one of the three is sent round, to the same waiting spot, keeping off the spot it waited for. Drawn here with A as that one."],
      figBad: function () { return draw(L25, L25.stuck(), t("대기 자리로 가던 세 대가 서로를 기다리는 장면", "Three robots bound for waiting spots wait for each other")); },
      figOk: function () { return draw(L25, L25.turned(), t("A가 wa를 거쳐 대기 자리로 돌아가는 장면", "A is sent round to its waiting spot by wa")); },
      tp: "TP-10", test: "a_ring_of_moves_to_wait_nodes_is_sent_round" },
    { id: "26", title: ["돌아가는 길이 도크 입구에서 또 막힘", "Sent round, only to be held at the dock's entry"], ledger: "도크 진입 노드 관통 우회",
      bad: ["A는 D의 B를 피해 E를 지나는 길을 받았습니다. E는 B가 나올 자리라 비지 않습니다. A는 P에서 다시 기다립니다.", "A is sent round B by way of E. E is kept for B to come out at, so A only waits again at P."],
      rule: ["도크에 선 로봇을 피할 때는 입구 E도 함께 피합니다.", "Going round a robot in a dock also keeps off the dock's entry."],
      sees: ["A의 새 길은 D와 E를 모두 피합니다. 이 지도에서는 O로 도는 길입니다.", "A's new way keeps off both D and E. On this map that is the way by O."],
      figBad: function () { return draw(D26, DOCK() + D26.graph() + D26.path(["P", "E", "G"], "a") + D26.hold("E", "b") + D26.waits("P", "E", 40) + R(D26, "P", "a", WAIT) + R(D26, "D", "b"), t("A의 새 길이 B가 나올 E를 지나는 장면", "A's new way runs through E, where B comes out")); },
      figOk: function () { return draw(D26, DOCK() + D26.graph() + D26.path(["P", "O", "G"], "a") + D26.cross("E") + D26.cross([0, 2.35]) + R(D26, "P", "a") + R(D26, "D", "b"), t("A가 D와 E를 피해 O로 도는 장면", "A keeps off D and E and goes by O")); },
      tp: "TP-06", test: "a_way_round_a_robot_in_a_dock_keeps_off_the_entry_node" },
    { id: "27", title: ["곧 나올 로봇을 두고 먼 길로 돌아감", "Sent a long way round a robot about to come out"], ledger: "포트 작업 로봇 우회",
      bad: ["B는 설비에서 일하는 중이고 끝나면 스스로 나옵니다. 그런데 갈 곳 없이 선 로봇으로 보고 A를 먼 길로 돌려보냈습니다. 돌아간 A가 다른 로봇과 새로 막혔습니다.", "B is working at a machine and comes out by itself when done. Taken for a robot with nowhere to go, it had A sent a long way round, where A ran into another robot."],
      rule: ["설비에서 일하는 로봇은 기다립니다. 비상정지로 선 로봇이면 돌아갑니다.", "A robot at work at a machine is waited for. One stopped by an emergency stop is gone round."],
      sees: ["B가 일하는 동안 A를 돌려보내지 않습니다. B가 비상정지로 서면 돌려보냅니다.", "A is not sent round while B works, and is once B is stopped by an emergency stop."],
      figBad: function () { return draw(D26, PORT() + D26.graph() + D26.path(["P", "O", "G"], "a") + R(D26, "P", "a") + R(D26, "D", "b"), t("일하는 B를 피해 A가 먼 길로 도는 장면", "A is sent the long way round B at work")); },
      figOk: function () { return draw(D26, PORT() + D26.graph() + D26.waits("P", "D", 34) + R(D26, "P", "a", WAIT) + R(D26, "D", "b"), t("A가 B의 일이 끝나기를 기다리는 장면", "A waits for B to finish")); },
      tp: "TP-06", test: "a_robot_at_work_at_a_port_is_waited_behind_not_sent_round" },
    { id: "28", title: ["길이 합쳐지는 곳에서 계속 순서가 밀림", "Passed over again and again where two ways join"], ledger: "합류 노드 기아",
      bad: ["A는 N4가 비기를 먼저 기다렸습니다. 순서를 정하는 차례가 늘 같아서, 아래에서 새로 오는 C 같은 로봇이 매번 먼저 갑니다.", "A was the first to wait for N4. The order of judging never changed, so robots like C, newly coming from below, went first every time."],
      rule: ["먼저 기다린 로봇에게 먼저 줍니다.", "The robot that has waited longer goes first."],
      sees: ["A가 N4를 받습니다. C는 A 뒤에서 기다립니다.", "A is given N4. C waits for A."],
      figBad: function () { return draw(L28, L28.graph() + L28.path(["B", "N4"], "c") + L28.resv("N4", "c") + L28.waits("N3", "N4", 64) + R(L28, "N3", "a", WAIT) + R(L28, "B", "c"), t("새로 온 C가 N4를 먼저 받는 장면", "C, newly come, is given N4 first")); },
      figOk: function () { return draw(L28, L28.graph() + L28.resv("N4", "a") + L28.waits("B", "N3", -40) + R(L28, "N3", "a") + R(L28, "B", "c", WAIT), t("먼저 기다린 A가 N4를 받는 장면", "A, first to wait, is given N4")); },
      tp: "TP-03", test: "a_robot_held_short_of_a_merging_node_takes_it_before_one_coming_to_it" },
    { id: "29", title: ["설비로 가던 로봇끼리 물고 기다림", "Robots on their way to machines, stuck in a ring"], ledger: "포트 이동 로봇 고리",
      bad: ["세 대 모두 설비(사각형)로 가는 중입니다. 관제는 설비로 가는 로봇을 이미 일하는 로봇으로 보아 기다리기만 했습니다. 아무도 돌려보내지 않아 고리가 남았습니다.", "All three are on their way to machines (squares). The fleet took a robot on its way for one already at work and just waited. None was sent round, so the ring stayed."],
      rule: ["설비에 도착해 일하는 로봇만 기다립니다. 가는 중인 로봇은 돌려보낼 수 있습니다.", "Only a robot that has arrived and works is waited for. One still on its way may be sent round."],
      sees: ["세 대 중 한 대만 돌려보냅니다. 그림은 A가 뽑힌 경우입니다.", "Only one of the three is sent round. Drawn here with A as that one."],
      figBad: function () { return draw(L29, L29.stuck(), t("설비로 가던 세 대가 서로를 기다리는 장면", "Three robots bound for machines wait for each other")); },
      figOk: function () { return draw(L29, L29.turned(), t("A가 wa를 거쳐 설비로 돌아가는 장면", "A is sent round to its machine by wa")); },
      tp: "TP-10", test: "a_ring_of_robots_on_their_way_to_ports_is_sent_round" },
    { id: "30", title: ["쉬는 로봇이 안전 감지 영역에 걸려 출발 못 함", "Stopped by an idle robot in its safety field"], ledger: "보호 필드 안 쉬는 로봇",
      bad: ["C는 M에서 위로 꺾어 갈 로봇입니다. 앞을 살피는 영역(빨강)에 쉬는 B가 걸려 섰습니다. B는 C의 길 위에 있지 않아 비켜 세우기의 대상이 아니었습니다.", "C is to turn up at M. The area it scans ahead (red) reaches B, which is idle, so C stopped. B is not on C's way, so nothing moved it aside."],
      rule: ["감지 영역에 10초 넘게 걸려 있으면, 앞에서 가장 가까운 로봇이 쉬는 로봇일 때 비켜 세웁니다.", "After 10 seconds stopped on its field, the nearest robot ahead is moved aside if it is idle."],
      sees: ["10초가 되는 때 B를 영역 밖의 대기 자리 P로 보냅니다. 그 전에는 보내지 않습니다.", "At 10 seconds B is sent to the waiting spot P, clear of the field, and not before."],
      figBad: function () { return draw(L30, field() + L30.graph() + L30.parking("W") + L30.path([[3, 0], "M", "N"], "c") + R(L30, [3, 0], "c", WAIT) + R(L30, "B", "b"), t("C가 쉬는 B 때문에 선 장면", "C is stopped by B, which is idle")); },
      figOk: function () { return draw(L30, field() + L30.graph() + L30.parking("W") + L30.path(["B", "W"], "b") + L30.resv("W", "b") + R(L30, [3, 0], "c", WAIT) + R(L30, "B", "b"), t("B를 대기 자리로 비켜 세우는 장면", "B is sent to the waiting spot")); },
      tp: "TP-07", test: "an_idle_robot_ahead_of_a_robot_stopped_on_its_field_is_moved_out_of_it" },
    { id: "31", title: ["한 대는 교차로를, 한 대는 지점을 기다림", "One waits for the junction, the other for a spot"], ledger: "구역 대기와 노드 대기가 섞인 고리",
      bad: ["A는 B가 든 구역이 비기를, B는 A가 선 N3이 비기를 기다립니다. 관제가 지점을 기다리는 로봇만 세어 이 고리를 알아채지 못했습니다.", "A waits for the zone B is in, and B for N3 where A stands. Only waits for spots were counted, so the fleet did not see the ring."],
      rule: ["구역을 기다리는 것도 함께 셉니다. 한 대가 대기 자리로 물러납니다.", "Waits for zones count too. One robot backs off to a waiting spot."],
      sees: ["B만 한 번 물러나고, 두 대 모두 끝까지 갑니다. A는 X에, B는 G에 도착합니다.", "B alone backs off, once, and both drive to the end: A to X and B to G."],
      figBad: function () { return draw(L31, zone31("B") + L31.graph() + L31.parking("W2") + L31.waits("N3", [4, -1.6], -26) + L31.waits("N1", "N3", 34) + R(L31, "N3", "a", WAIT) + R(L31, "N1", "b", WAIT), t("A는 구역을, B는 N3을 기다리는 장면", "A waits for the zone and B for N3")); },
      figOk: function () { return draw(L31, zone31() + L31.graph() + L31.parking("W2") + L31.path(["N3", "CH", "X"], "a", 0, 1) + R(L31, "X", "a") + R(L31, "G", "b"), t("A는 X에, B는 G에 도착한 장면", "A at X and B at G")); },
      tp: "TP-01", test: "a_ring_of_a_zone_wait_and_a_node_wait_gives_way" },
    { id: "33", title: ["길 위에 멈춘 로봇과 그 옆 로봇이 서로를 기다림", "A robot stopped on a link and the one beside it, each waiting for the other"], ledger: "링크 위에 선 로봇과 그 옆 노드의 로봇",
      bad: ["두 대가 같은 순간에 허가를 받아, A는 M으로 가는 길에 들어서고 B는 그 길 옆 W에 섰습니다. A는 옆의 B와 너무 가까워 멈췄고, B는 A가 잡아 둔 M을 기다립니다. A는 길 한가운데라 다른 곳으로 보낼 수 없고, B에게는 비키라고 하지 않았습니다.", "Let on at the same moment, A set out on the way to M and B came to W beside it. A stopped, too close to B, and B waits for M, which A has reserved. A is part-way along and can be sent nowhere else, and B was never asked to move."],
      rule: ["한 대가 길에 들어서면 그 길을 바로 잡아, 옆자리로 다른 로봇을 들이지 않습니다. 그래도 이렇게 서면 옆의 로봇이 대기 자리 D로 비킵니다.", "A robot let onto a link holds it at once, so no other is let in beside it. If two still stop like this, the one beside backs off to the waiting spot D."],
      sees: ["두 대를 함께 보내도, B가 나중에 W에 나타나도 두 대 모두 끝까지 갑니다. A는 P에, B는 Q에 도착합니다.", "Sent together, or with B turning up at W later, both drive to the end: A to P and B to Q."],
      figBad: function () { return draw(L33, L33.net() + L33.path([[0, 8.6], "M"], "a") + L33.resv("M", "a") + L33.waits([0, 8.6], "W", -26) + L33.waits("W", "M", -34) + R(L33, [0, 8.6], "a", WAIT) + R(L33, "W", "b", WAIT), t("A는 길 위에서 B 때문에, B는 W에서 M 때문에 선 장면", "A is stopped on the link by B, and B waits at W for M")); },
      figOk: function () { return draw(L33, L33.net() + L33.path([[0, 6.5], "P"], "a", 0, 1) + R(L33, "P", "a") + R(L33, "Q", "b"), t("A는 P에, B는 Q에 도착한 장면", "A at P and B at Q")); },
      tp: "TP-01", test: ["a_robot_beside_the_link_of_one_stopped_on_it_gives_way", "two_let_on_in_one_tick_do_not_meet_beside_a_link"] }
  ];

  function two(v) { return t(v[0], v[1]); }
  function page(tp) { return '<a href="' + tp + '.html">' + tp + " " + two(TP[tp]) + "</a>"; }

  PK.onLang(function () {
    var byId = {};
    CASES.forEach(function (c) { byId[c.id] = c; });
    var list = "";
    for (var i = 1; i <= 33; i++) {
      var id = (i < 10 ? "0" : "") + i, c = byId[id], d = DRAWN[id];
      list += '<span><span class="id">TC-' + id + "</span>" + (c ? '<a href="#tc-' + id + '">' + two(c.title) + "</a>" : '<a href="' + d[2] + '.html">' + t(d[0], d[1]) + "</a> · <span style=\"white-space:nowrap\">" + t("정책 ", "policy ") + d[2] + "</span>") + "</span>";
    }
    document.getElementById("list").innerHTML = list;
    document.getElementById("cases").innerHTML = CASES.map(function (c) {
      return '<section class="card case" id="tc-' + c.id + '"><h2><span class="id">TC-' + c.id + "</span>" + two(c.title) + "</h2>" +
        '<div class="pair"><div><span class="tag bad">✕ ' + t("막히던 모양", "How it got stuck") + "</span>" + c.figBad() + "<p>" + two(c.bad) + "</p></div>" +
        '<div><span class="tag ok">✓ ' + t("지금", "Now") + "</span>" + c.figOk() + "<p>" + two(c.rule) + "</p><p>" + two(c.sees) + "</p></div></div>" +
        '<p class="legend src">' + t("정책: ", "Policy: ") + page(c.tp) + " · " + t("시험: ", "Test: ") + [].concat(c.test).map(function (n) { return "<code>" + n + "</code>"; }).join(" · ") + " · " + t("목록의 이름: ", "Catalogue name: ") + c.ledger + "</p></section>";
    }).join("");
    if (location.hash.indexOf("#tc-") === 0) { var at = document.getElementById(location.hash.slice(1)); if (at) at.scrollIntoView(); }
  });
})();
