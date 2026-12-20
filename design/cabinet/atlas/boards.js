// Fixed design keyframes, not a filesystem or a live semantic index.
const $ = (q) => document.querySelector(q),
  scene = $("#scene");
const paths = {
  back: "M15 5l-7 7 7 7",
  next: "M9 5l7 7-7 7",
  check: "M5 12l5 5L20 7",
  side: "M3 4h18v16H3zM9 4v16M5 8h2M5 11h2",
  search: "M16 16l5 5M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0",
  Atlas: "M2 4h8v7H2zM14 2h7v7h-7zM4 15h7v6H4zM15 13h7v7h-7z",
  Time: "M4 6a10 10 0 1 1-1 10M4 2v5h5M12 6v6l4 2",
  Similarity: "M16 12a7 7 0 1 1-14 0 7 7 0 1 1 14 0M22 12a7 7 0 1 1-14 0 7 7 0 1 1 14 0",
  Space: "M2 3h20v18H2zM12 3v18M12 12h10M17 12v9",
  folder: "M2 6q0-2 2-2h5l3 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2z",
  down: "M6 9l6 6 6-6",
  minus: "M5 12h14",
  plus: "M5 12h14M12 5v14",
  expand: "M3 10V3h7M14 3h7v7M21 14v7h-7M10 21H3v-7",
  info: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 11v5M12 7v.5",
  grid: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  close: "M6 6l12 12M18 6L6 18",
  sun: "M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0M12 1v3m0 16v3M1 12h3m16 0h3M4 4l2 2m12 12 2 2M4 20l2-2M18 6l2-2",
};
const icon = (name) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${paths[name]}"/></svg>`;
const modes = ["Atlas", "Time", "Similarity", "Space"];
const groups = collection.places.map((p) => p.name);
const months = collection.places.map((p) =>
  new Date(collection.year, p.month - 1).toLocaleString("en-US", { month: "short" }),
);
const count = collection.prints.length;
const files = Array.from({ length: groups.length * count }, (_, i) => i);
const folder = (i) => Math.floor(i / count);
const printAt = (i) => collection.prints[i % count];
const name = (i) => printAt(i).title + (i >= count ? " " + (folder(i) + 1) : "") + ".tif";
const mb = (i) => printAt(i).mb * collection.places[folder(i)].scale;
const total = files.reduce((s, i) => s + mb(i), 0);
let selected = 0,
  last = "Atlas",
  mode;
const box = (x, y, w, h) => `left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
const pic = (i, big = false) => `<canvas data-id="${i}" ${big ? "data-big" : ""}></canvas>`;
const btn = (act, label, html) =>
  `<button title="${label}" aria-label="${label}" onclick="${act}">${html}</button>`;
function tile(i, x, y, w, h, text = "", kind = "") {
  const on = selected === i;
  return `<button class="tile ${on ? "selected" : ""}" style="${box(x, y, w, h)}" title="${name(i)} · ${mb(i)} MB" onclick="pick(${i})" ondblclick="go('Detail')">${kind || pic(i)}${on ? `<span class="check">${icon("check")}</span>` : ""}${text ? `<span class="caption">${text}</span>` : ""}</button>`;
}
function go(page) {
  if (page === "Atlas" && mode === "Atlas") Object.assign(camera, { x: 0, y: 0, z: 1 });
  if (location.hash === "#" + page) render();
  else location.hash = page;
}
function pick(i) {
  if (selected === i && mode !== "Detail") go("Detail");
  else {
    selected = i;
    render();
  }
}
function intro(title, desc, tag, glyph) {
  return `<div class="intro"><h1>${title}</h1><div class="sub">${desc}</div></div><div class="badge">${icon(glyph)} ${tag}</div>`;
}
function heading(title, count, on) {
  return `<div class="row label ${on ? "active" : ""}">${icon("folder")}${title} <small>${count}</small></div>`;
}
function atlas() {
  // Same six files per place. Use an asymmetric silhouette so each area is recognizable.
  const slots = [
    [458, 151, 1.25],
    [79, 92, 0.81],
    [993, 78, 0.93],
    [99, 446, 0.9],
    [980, 437, 1.03],
    [545, 519, 0.75],
  ];
  return slots
    .map(([x, y, z], g) => {
      const [a, b, c, d, e, f] = files.slice(g * 6, g * 6 + 6);
      const order = [a, b, c, d, e, f];
      if (g === 2) order.reverse();
      if (g === 4) order.push(order.shift());
      const parts = [
        [0, 0, 239, 159],
        [250, 0, 105, 73],
        [250, 84, 105, 75],
        [0, 170, 112, 64],
        [123, 170, 116, 64],
        [250, 170, 105, 64],
      ];
      return `<div class="group" style="${box(x, y, 355 * z, 235 * z)}">${g === folder(selected) ? '<div class="halo"></div>' : ""}<div style="position:absolute;bottom:calc(100% + 17px)">${heading(groups[g], 6, g === folder(selected))}</div>${parts.map(([l, t, w, h], k) => tile(order[k], l * z, t * z, w * z, h * z)).join("")}</div>`;
    })
    .join("");
}
function detail() {
  const i = selected,
    g = folder(i);
  return `<div id="hero" style="position:absolute;${box(211, 26, 1018, 678)};border-radius:8px;overflow:hidden;box-shadow:0 20px 60px #0007">${pic(i, true)}</div>
  <div style="position:absolute;top:31px;left:44px">${btn(`go('${last}')`, "Back to lens", icon("back") + " " + last)}</div>
  <div class="row" style="position:absolute;left:210px;top:726px"><div><b>${name(i)}</b><div class="meta">${groups[g]} · ${months[g]} 2026</div></div></div>
  ${files
    .slice(g * 6, g * 6 + 6)
    .map((j, k) => tile(j, 477 + k * 83, 726, 73, 48))
    .join("")}
  <div class="meta" style="position:absolute;right:211px;top:726px;text-align:right">6,000 × 4,000 px<br>16-bit TIFF · ${mb(i)} MB</div>`;
}
function similar() {
  const labels = [...new Set(collection.prints.map((p) => p.subject))];
  return (
    intro(
      "Visual families",
      "36 prints across 6 folders · Grouped by subject, not location",
      "On this Mac",
      "Similarity",
    ) +
    labels
      .map((title, g) => {
        const ids = files.filter((i) => printAt(i).subject === title),
          x = 55 + g * 450;
        return (
          `<div class="group" style="${box(x, 147, 429, 535)}"><div class="row label ${title === printAt(selected).subject ? "active" : ""}">${title} <small>12</small></div>` +
          ids
            .map((i, k) => {
              if (k === 0) return tile(i, 0, 39, 278, 189, name(i));
              if (k <= 2) return tile(i, 290, 39 + (k - 1) * 100, 136, 89);
              return tile(i, ((k - 3) % 3) * 146, 240 + Math.floor((k - 3) / 3) * 101, 134, 89);
            })
            .join("") +
          "</div>"
        );
      })
      .join("")
  );
}
function time() {
  return (
    intro(
      "A year in prints",
      "April – December 2026 · 36 files by creation date",
      "Created · Month",
      "Time",
    ) +
    `<div class="timeline">${Array.from({ length: 129 }, (_, i) => `<i class="tick" style="left:${58 + 10 * i}px;height:${i % 22 ? 6 : 15}px"></i>`).join("")}</div>` +
    months
      .map((m, g) => {
        const active = folder(selected) === g,
          top = 208 + [0, 73, 18, 71, 37, 65][g];
        return `<div class="group" style="${box(58 + 220 * g, 167, 198, 540)}"><span class="year ${active ? "accent" : ""}">${m} <span class="ghost">2026</span></span><div style="position:absolute;top:-4px;left:-4px;width:9px;height:9px;background:${active ? "#9ce6d4" : "#838b90"};border-radius:100%"></div><div style="position:absolute;top:8px;height:${top - 188}px;border-left:1px dashed #ffffff35"></div><div style="position:absolute;top:${top - 167}px">${heading(groups[g], "", active)}${files
          .slice(g * 6, g * 6 + 6)
          .map((i, k) => {
            const pos = [
              [0, 38, 198, 132],
              [0, 180, 94, 74],
              [104, 180, 94, 74],
              [0, 264, 198, 89],
              [0, 363, 94, 61],
              [104, 363, 94, 61],
            ][k];
            return tile(i, ...pos, k === 0 && active ? name(i) : "");
          })
          .join("")}</div></div>`;
      })
      .join("")
  );
}
function space() {
  const colors = ["#326b65", "#3e5972", "#76503d", "#5d4a64", "#65633f", "#345366"];
  return (
    intro(
      `${total / 1000} GB`,
      "36 files · Each rectangle represents the logical size of a file",
      "Logical bytes",
      "Space",
    ) +
    groups
      .map((group, g) => {
        const ids = files.slice(g * 6, g * 6 + 6),
          sum = ids.reduce((s, i) => s + mb(i), 0);
        // Three columns containing equal total bytes (1 + .5, .75 + .75, 1 + .5).
        const col = g % 3,
          height = (506 * sum) / (total / 3),
          left = 55 + col * 447,
          top = g < 3 ? 139 : 139 + 506 - height + 44;
        const w = 424,
          h = height - 16;
        const parts = [
          [0, 0, 0.4, 1],
          [0.4, 0, 0.6, 1 / 3],
          [0.4, 1 / 3, 0.225, 2 / 3],
          [0.625, 1 / 3, 0.15, 2 / 3],
          [0.775, 1 / 3, 0.225, 1 / 3],
          [0.775, 2 / 3, 0.225, 1 / 3],
        ];
        return (
          `<div class="group" style="${box(left, top, w, height)}">${heading(group, `${sum} MB`, folder(selected) === g)}` +
          ids
            .map((i, k) => {
              const [a, b, c, d] = parts[k];
              const content = `<div class="metric" style="--tint:${colors[g]}">${pic(i)}${c * w > 115 && d * h > 60 ? `<span>${name(i)}</span>` : ""}${c * w > 78 && d * h > 43 ? `<strong style="font-size:${c * w < 110 ? 14 : 19}px">${mb(i)} MB</strong>` : ""}</div>`;
              return tile(i, a * w, 32 + b * h, c * w - 5, d * h - 5, "", content);
            })
            .join("") +
          "</div>"
        );
      })
      .join("")
  );
}
function search() {
  const sheet = document.createElement("div");
  sheet.className = "sheet";
  scene.append(sheet);
  sheet.innerHTML = '<input aria-label="Find a print" placeholder="Find a print or place…"><div></div>';
  const input = sheet.querySelector("input");
  input.oninput = () => {
    const hits = files.filter((i) =>
      (name(i) + " " + groups[folder(i)]).toLowerCase().includes(input.value.toLowerCase()),
    );
    sheet.lastChild.innerHTML =
      hits
        .slice(0, 9)
        .map((i) => btn(`pick(${i})`, name(i), name(i) + "　·　" + groups[folder(i)]))
        .join("") || "No matches";
  };
  input.oninput();
  input.focus();
}
function frames() {
  const result = new Map();
  for (const c of scene.querySelectorAll(".tile canvas, #hero canvas")) {
    if (mode === "Detail" && !c.closest("#hero")) continue;
    result.set(c.dataset.id, c.closest(".tile,#hero"));
  }
  return result;
}
function render() {
  const prev = mode,
    before = new Map([...frames()].map(([k, e]) => [k, e.getBoundingClientRect()]));
  mode = location.hash.slice(1);
  if (![...modes, "Detail"].includes(mode)) mode = "Atlas";
  if (mode !== "Detail") last = mode;
  $("header").innerHTML =
    `<div class="row"><div class="dots"></div>${btn(`go('Atlas')`, "Atlas", icon("Atlas"))}<span>Library</span>${icon("next")}<b>Japan Prints</b></div><nav>${modes.map((m) => `<button class="${last === m ? "on" : ""}" onclick="go('${m}')">${icon(m)}${m}</button>`).join("")}</nav><div class="row"><button class="search" onclick="search()">${icon("search")}Find a print<small>⌘ F</small></button></div>`;
  scene.className = mode === "Atlas" ? "map" : "";
  scene.innerHTML = { Atlas: atlas, Detail: detail, Time: time, Similarity: similar, Space: space }[mode]();
  if (mode !== "Detail")
    scene.innerHTML += `<div class="row floating">${pic(selected)}<div>${name(selected)}<small>${groups[folder(selected)]} · ${mb(selected)} MB</small></div><i class="rule"></i>${btn(`go('Detail')`, "Inspect print", icon("expand") + " Inspect")}</div>`;
  $("footer").innerHTML =
    `<div class="row"><i class="dot"></i>36 prints <span class="ghost">/</span> 6 folders<i class="rule"></i>1 selected</div><div class="row">${icon("folder")}Library <span class="ghost">/</span> Japan Prints <span class="ghost">/</span> ${groups[folder(selected)]}</div><div class="row">${btn(`go('${last}')`, "Collection", icon("minus"))}<span class="track"><i style="width:${mode === "Detail" ? 93 : 33}%"></i></span>${btn(`go('Detail')`, "Inspect", icon("plus"))}<i class="rule"></i>${mode === "Detail" ? "Detail" : "Collection"}</div>`;
  for (const el of scene.querySelectorAll("canvas")) {
    const src = artwork(Number(el.dataset.id), el.hasAttribute("data-big"));
    el.width = src.width;
    el.height = src.height;
    el.getContext("2d").drawImage(src, 0, 0);
  }
  scene.onwheel = scene.onpointerdown = scene.onpointermove = null;
  if (mode === "Atlas") mountAtlas();
  if (prev === mode || !before.size || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  // Match print identities, not card positions, including a retarget mid-flight.
  for (const [k, el] of frames()) {
    const a = before.get(k);
    if (!a) continue;
    const b = el.getBoundingClientRect(),
      z = $("main").getBoundingClientRect().width / 1440;
    el.style.transformOrigin = "0 0";
    el.animate(
      [
        {
          transform: `translate(${(a.x - b.x) / z}px,${(a.y - b.y) / z}px) scale(${a.width / b.width},${a.height / b.height})`,
        },
        { transform: "none" },
      ],
      { duration: 360, easing: "cubic-bezier(.2,.74,.21,1)" },
    );
  }
}
const camera = { x: 0, y: 0, z: 1 };
function mountAtlas() {
  const world = document.createElement("div");
  world.style.cssText = "position:absolute;inset:0;transform-origin:0 0;touch-action:none;cursor:grab";
  world.append(...scene.querySelectorAll(".group"));
  scene.prepend(world);
  for (const [id, tile] of frames()) {
    const label = document.createElement("span");
    label.className = "caption";
    label.textContent = name(Number(id));
    tile.append(label);
  }
  function draw() {
    world.style.transform = `translate(${camera.x}px,${camera.y}px) scale(${camera.z})`;
    for (const label of world.querySelectorAll(".caption")) {
      label.hidden = false;
      label.style.display =
        camera.z > 1.35 && label.parentNode.offsetWidth * camera.z > 165 ? "flex" : "none";
      label.style.fontSize = 14 / camera.z + "px";
      label.style.padding = `${30 / camera.z}px ${10 / camera.z}px ${8 / camera.z}px`;
    }
  }
  draw();
  scene.onwheel = (e) => {
    e.preventDefault();
    const b = scene.getBoundingClientRect(),
      s = b.width / 1440;
    if (e.ctrlKey || e.metaKey) {
      const z = Math.max(0.6, Math.min(4, camera.z * Math.exp(-e.deltaY * 0.01)));
      const x = (e.clientX - b.left) / s,
        y = (e.clientY - b.top) / s;
      camera.x = x - ((x - camera.x) * z) / camera.z;
      camera.y = y - ((y - camera.y) * z) / camera.z;
      camera.z = z;
    } else {
      camera.x -= e.deltaX / s;
      camera.y -= e.deltaY / s;
    }
    draw();
  };
  scene.onpointerdown = (e) => {
    if (mode !== "Atlas" || e.target.closest("button,.floating")) return;
    scene.setPointerCapture(e.pointerId);
    const z = scene.getBoundingClientRect().width / 1440;
    scene.onpointermove = (m) => {
      camera.x += m.movementX / z;
      camera.y += m.movementY / z;
      draw();
    };
    scene.onlostpointercapture = () => (scene.onpointermove = null);
  };
}
function fit() {
  const z = Math.min(innerWidth / 1440, innerHeight / 940);
  $("main").style.transform =
    `translate(${(innerWidth - 1440 * z) / 2}px,${(innerHeight - 940 * z) / 2}px) scale(${z})`;
}
onresize = fit;
onhashchange = render;
onkeydown = (e) => {
  if (e.key === "Escape") {
    if ($(".sheet")) $(".sheet").remove();
    else go(last);
    return;
  }
  if (e.metaKey && e.key === "f") {
    e.preventDefault();
    search();
    return;
  }
  if (e.target.tagName === "INPUT") return;
  if ("1234".includes(e.key)) go(modes[Number(e.key) - 1]);
  if (e.key === "Enter" && e.target.tagName !== "BUTTON") go("Detail");
  if (e.key === "ArrowRight" || e.key === "ArrowLeft")
    pick((selected + (e.key === "ArrowRight" ? 1 : 35)) % 36);
};
fit();
render();
