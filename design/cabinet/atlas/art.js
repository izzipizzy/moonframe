// Original procedural prints for the concept. No files, network or fonts to install.
const papers = [
  ["#f7dcaa", "#ef8061", "#df4023", "#697c83", "#315368", "#102c40", "#091c2a"],
  ["#d5e7de", "#8dafbb", "#faffdd", "#7c9da5", "#40677b", "#194258", "#102834"],
  ["#f3d3af", "#cab2b8", "#fff4c6", "#988494", "#625a79", "#37374e", "#262338"],
  ["#f0dfa9", "#9cbeb3", "#e75029", "#84a48e", "#43756e", "#225256", "#103335"],
  ["#eecb96", "#d6824c", "#fff6bd", "#a66745", "#6f4c3d", "#45343a", "#29242b"],
  ["#9cc2cc", "#385071", "#fff8d4", "#587997", "#32516b", "#172d49", "#0e1c30"],
];
const prints = new Map();
function artwork(id, large = false) {
  const key = id + (large ? "big" : "");
  if (prints.has(key)) return prints.get(key);
  const can = document.createElement("canvas"),
    c = can.getContext("2d");
  const scale = large ? 2 : 0.65;
  can.width = 1200 * scale;
  can.height = 800 * scale;
  c.scale(scale, scale);
  let seed = 667 + id * 981;
  const r = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
  const p = papers[(id + Math.floor(id / 6) * 2) % 6],
    motif = id % 3;
  const rect = (x, y, w, h, col) => {
    c.fillStyle = col;
    c.fillRect(x, y, w, h);
  };
  function poly(pts, col) {
    c.fillStyle = col;
    c.beginPath();
    for (let a of pts) c.lineTo(...a);
    c.closePath();
    c.fill();
  }
  function gradient(a, b, y, h) {
    const g = c.createLinearGradient(0, y, 0, y + h);
    g.addColorStop(0, a);
    g.addColorStop(1, b);
    return g;
  }
  const water = 515 + r() * 68,
    sun = id === 0 ? 865 : 190 + r() * 820,
    sy = id === 0 ? 213 : 130 + r() * 182;
  rect(0, 0, 1200, 800, gradient(p[1], p[0], 0, water));
  c.fillStyle = p[2];
  c.beginPath();
  c.arc(sun, sy, id === 0 ? 119 : 52 + r() * 80, 0, 7);
  c.fill();
  for (let i = 0; i < 30; i++) {
    let x = r() * 1270 - 100,
      y = 60 + r() * 355;
    for (let j = 0; j < 8; j++) rect(x + r() * 130, y + r() * 8, r() * 205, 1 + r() * 2, p[0] + "5b");
  }
  function ridge(y, amp, col, tilt = 0) {
    let a = r() * 10,
      b = r() * 30,
      pts = [[0, 810]];
    for (let x = 0; x <= 1200; x += 2)
      pts.push([
        x,
        y +
          tilt * (x / 1200 - 0.5) +
          amp *
            (Math.sin(x / 145 + a) +
              0.34 * Math.sin(x / 41 + b) +
              0.12 * Math.sin(x / 13 + a) +
              0.05 * Math.sin(x / 5) +
              0.08 * r()),
      ]);
    poly([...pts, [1200, 810]], col);
  }
  ridge(443, 42, p[3]);
  if (motif === 0) {
    const peak = id === 0 ? 454 : 320 + r() * 540,
      top = id === 0 ? 175 : 115 + r() * 164;
    const base = (x) =>
      top +
      Math.pow(Math.max(0, Math.abs(x - peak) - 40) / 545, 0.79) * (water - top) +
      3 * Math.cos(x / 13) +
      r() * 4;
    let edge = [];
    for (let x = 0; x <= 1200; x += 3) edge.push([x, base(x)]);
    poly([...edge, [1200, 800], [0, 800]], p[4]);
    c.save();
    c.clip();
    for (let i = 0; i < 620; i++) {
      let x = peak - 158 + r() * 316,
        y = base(x),
        dx = (x - peak) * (r() * 4 + 0.6),
        len = r() * 250;
      poly(
        [
          [x, y],
          [x + dx, y + len],
          [x + 3 + r() * 10, y + 3],
        ],
        r() > 0.6 ? p[3] + "80" : p[5] + "8a",
      );
    }
    for (let x = peak - 159; x < peak + 144; x += 2) {
      let y = base(x),
        d = (x - peak) / 160,
        l = (1 - Math.abs(d)) * (65 + 52 * Math.sin(x / 16) ** 2 + 73 * r());
      poly(
        [
          [x - 4, y + 1],
          [x + d * l * 1.6, y + l],
          [x + 7, y + 6],
        ],
        x > peak - 25 ? p[0] : p[3],
      );
    }
    c.restore();
  }
  ridge(502, 42, p[5], id % 2 ? 80 : -45);
  rect(0, water, 1200, 300, gradient(p[0], p[4], water, 250));
  for (let i = 0; i < 1900; i++) {
    let x = r() * 1200,
      y = water + r() * 300;
    rect(
      x,
      y,
      3 + r() * 93,
      1 + r() * 2,
      Math.abs(x - sun + 20) < r() * 85 ? p[0] + "eb" : r() > 0.55 ? p[5] + "38" : p[3] + "66",
    );
  }
  if (motif === 1) {
    const x = 390 + r() * 420,
      y = water + 49,
      h = 239;
    for (let side of [-1, 1]) {
      const a = x + side * 93;
      poly(
        [
          [a - 11, y],
          [a + 11, y],
          [a + 8 - side * 8, y - h],
          [a - 8 - side * 8, y - h],
        ],
        "#ad3727",
      );
      rect(a - 12, y - 37, 24, 37, p[6]);
    }
    rect(x - 135, y - h + 53, 270, 13, "#ad3727");
    rect(x - 12, y - h + 15, 24, 40, "#ad3727");
    poly(
      [
        [x - 168, y - h - 9],
        [x, y - h + 7],
        [x + 168, y - h - 9],
        [x + 155, y - h + 16],
        [x, y - h + 27],
        [x - 155, y - h + 16],
      ],
      "#ad3727",
    );
    poly(
      [
        [x - 175, y - h - 18],
        [x, y - h],
        [x + 175, y - h - 18],
        [x + 166, y - h - 3],
        [x, y - h + 13],
        [x - 166, y - h - 3],
      ],
      p[6],
    );
  }
  if (motif === 2) {
    for (let i = 0; i < 4; i++) {
      const x = 75 + r() * 1050,
        y = water + 25 + r() * 159,
        h = 35 + r() * 100;
      poly(
        [
          [x, y],
          [x, y - h],
          [x + h * 0.48, y],
        ],
        p[0],
      );
      rect(x - 2, y - h - 7, 2, h + 9, p[6]);
      poly(
        [
          [x - 28, y],
          [x + h * 0.64, y],
          [x + h * 0.49, y + 10],
          [x - 17, y + 10],
        ],
        p[6],
      );
    }
  }
  for (let i = 0; i < 7; i++) {
    let x = 392 + Math.sin(id + 2) * 234 + r() * 135,
      y = 60 + r() * 74;
    poly(
      [
        [x - 12, y - 4],
        [x, y],
        [x + 11, y - 5],
        [x, y + 3],
      ],
      p[5],
    );
  }
  function pine(x, y, h) {
    rect(x - h * 0.013, y - h, h * 0.026, h, p[6]);
    for (let i = 0; i < 25; i++) {
      const dy = h * (0.05 + i / 32),
        w = (0.06 + (0.13 * i) / 25) * h;
      for (let s of [-1, 1])
        poly(
          [
            [x, y - h + dy - h * 0.11],
            [x + s * w * (0.46 + r()), y - h + dy + h * 0.05],
            [x, y - h + dy],
          ],
          p[6],
        );
    }
  }
  for (let side of [0, 1]) {
    let stretch = side ? 280 + r() * 240 : 420 + r() * 120;
    for (let i = 0; i < stretch; i += 2) {
      let x = side ? 1200 - i : i,
        y = 800 - (1 - i / stretch) * (side ? 135 : 191) + 11 * Math.sin(i / 41);
      rect(x, y, 3, 210, p[6]);
      pine(x, y + 8, (1 - i / stretch) * (20 + r() ** 4 * 212));
    }
  }
  ridge(802, 17, p[6]);
  const image = c.getImageData(0, 0, can.width, can.height),
    data = image.data;
  for (let i = 0; i < data.length; i += 4) {
    let n = (r() - 0.5) * 24;
    for (let k = 0; k < 3; k++) data[i + k] += n;
  }
  c.putImageData(image, 0, 0);
  prints.set(key, can);
  return can;
}
