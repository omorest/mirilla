// The hero demo: a draggable region on a fake screen, mirrored into a fake call.
(() => {
const screen = document.getElementById("screen");
const region = document.getElementById("region");
const sizeTag = document.getElementById("regionSize");
const stage = document.getElementById("callStage");
const view = document.getElementById("callView");
const clone = document.getElementById("sceneBox").cloneNode(true);
clone.removeAttribute("id");
view.appendChild(clone);

// Fractions of the screen, so the region survives any resize.
const r = { x: 0.06, y: 0.14, w: 0.52, h: 0.64 };
const MIN = 0.16;
const clamp = (v, lo, hi) => Math.min(Math.max(v, lo), hi);

function render() {
  const W = screen.clientWidth, H = screen.clientHeight;
  if (!W || !H) return;
  region.style.left = r.x * 100 + "%";
  region.style.top = r.y * 100 + "%";
  region.style.width = r.w * 100 + "%";
  region.style.height = r.h * 100 + "%";
  sizeTag.textContent = Math.round(r.w * 1440) + " × " + Math.round(r.h * 900);

  const rw = r.w * W, rh = r.h * H;
  const k = Math.min(stage.clientWidth / rw, stage.clientHeight / rh);
  view.style.width = rw * k + "px";
  view.style.height = rh * k + "px";
  clone.style.width = W + "px";
  clone.style.height = H + "px";
  clone.style.transform = `scale(${k}) translate(${-r.x * W}px, ${-r.y * H}px)`;
}

let drag = null;
region.addEventListener("pointerdown", (e) => {
  drag = { h: e.target.dataset.h || "", px: e.clientX, py: e.clientY, x1: r.x, y1: r.y, x2: r.x + r.w, y2: r.y + r.h };
  region.setPointerCapture(e.pointerId);
  region.classList.add("dragging");
  e.preventDefault();
});
region.addEventListener("pointermove", (e) => {
  if (!drag) return;
  const dx = (e.clientX - drag.px) / screen.clientWidth;
  const dy = (e.clientY - drag.py) / screen.clientHeight;
  let { x1, y1, x2, y2, h } = drag;
  if (!h) {
    const w = x2 - x1, ht = y2 - y1;
    x1 = clamp(x1 + dx, 0, 1 - w); y1 = clamp(y1 + dy, 0, 1 - ht);
    x2 = x1 + w; y2 = y1 + ht;
  } else {
    if (h.includes("w")) x1 = clamp(x1 + dx, 0, x2 - MIN);
    if (h.includes("e")) x2 = clamp(x2 + dx, x1 + MIN, 1);
    if (h.includes("n")) y1 = clamp(y1 + dy, 0, y2 - MIN);
    if (h.includes("s")) y2 = clamp(y2 + dy, y1 + MIN, 1);
  }
  r.x = x1; r.y = y1; r.w = x2 - x1; r.h = y2 - y1;
  render();
});
const end = () => { drag = null; region.classList.remove("dragging"); };
region.addEventListener("pointerup", end);
region.addEventListener("pointercancel", end);

region.addEventListener("keydown", (e) => {
  const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
  if (!d) return;
  e.preventDefault();
  const s = 0.02;
  if (e.shiftKey) {
    r.w = clamp(r.w + d[0] * s, MIN, 1 - r.x);
    r.h = clamp(r.h + d[1] * s, MIN, 1 - r.y);
  } else {
    r.x = clamp(r.x + d[0] * s, 0, 1 - r.w);
    r.y = clamp(r.y + d[1] * s, 0, 1 - r.h);
  }
  render();
});

new ResizeObserver(render).observe(screen);
new ResizeObserver(render).observe(stage);
render();
})();
