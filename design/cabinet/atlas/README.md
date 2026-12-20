# Infinite Cabinet · Living Lenses

**Concept prototype, not a capture of the shipped app.** Open [index.html](index.html) in a local browser, e.g. `open design/cabinet/atlas/index.html` on macOS. No server, installation, external assets, network requests or filesystem access. All 36 prints are drawn by [art.js](art.js). File names, sizes, dates, groups and tags are illustrative. The drawings are not full-resolution TIFFs.

1. Start at **Atlas**. Scroll or drag the background to pan. Pinch (or Ctrl/⌘ + wheel) over a print to scale around the pointer. Labels emerge at higher magnification. Click the active Atlas tab to fit again.
2. Click a print to select it. Click it again, press Return, click **Inspect** or use + for **Detail**. Use the filmstrip or arrow keys; Escape or − returns to the lens. The Atlas camera is retained when switching lenses.
3. Press 1–4 or click **Atlas / Time / Similarity / Space**. Track the mint outline, check mark and selection bar. Animations follow print IDs and respect the browser’s reduced-motion preference. Search matches print and place names; Escape dismisses it.
4. For a clean board reload with `#Atlas`, `#Detail`, `#Time`, `#Similarity` or `#Space`. The artboard is 1440 × 940 logical pixels; shrink to fit, not a responsive product layout. The WebPs below are Chromium headless exports at that size, quality 92.

| Board | Question | Visual choice |
| --- | --- | --- |
| [Atlas](Atlas.webp) | Where is it? | Places form islands. A dotted field separates continuous space from ordinary view chrome. |
| [Detail](Detail.webp) | Is this the print? | The print takes over, leaving six siblings and a route back. |
| [Time](Time.webp) | When did I make these? | One column per **occupied** month, not elapsed time. Dates deliberately coincide with places in this small fixture. |
| [Similarity](Similarity.webp) | What else has that subject? | Each family gathers prints from multiple folders. Motifs are scripted, not inferred. |
| [Space](Space.webp) | Where are the bytes? | Relative area before gutters represents logical bytes. The image remains faintly visible; color denotes folder, not risk or reclaimable space. |

The board uses a finite set of hand-placed islands, not an infinite renderer. Detail is an explicit step, not a continuous deep-zoom decoder. Header badges, traffic lights, the scale track and path are illustrative. No native actions, live scans, model inference, persistent history or transfer operations. The HTML is disposable design tooling; do not embed it into Cabinet.

[Runtime design, implementation sequence and acceptance tests](../../../plans/cabinet-atlas.md)
