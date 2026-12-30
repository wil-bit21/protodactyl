const page = (url) => new URL(url).pathname.split("/").pop().replace(/\.html$/, "") || "index";

const moveOf = (from, to, returning) => {
  const there = moves[`${page(from)} ${page(to)}`];
  const other = moves[`${page(to)} ${page(from)}`];
  const back = other && { ...other, back: !other.back };
  return (returning && back) || there || back;
};

const nameLayers = () => {
  for (const el of document.querySelectorAll("[data-mock-id]:not([data-mock-id=root])")) {
    const box = el.getBoundingClientRect();
    if (box.bottom > 0 && box.top < innerHeight) {
      el.style.viewTransitionName = `layer-${el.dataset.mockId.replace(/[^\w-]/g, "_")}`;
    }
  }
};

const forgetLayers = () => {
  for (const el of document.querySelectorAll("[data-mock-id]")) el.style.viewTransitionName = "";
};

addEventListener("pageswap", (event) => {
  const to = event.activation?.entry?.url;
  if (!event.viewTransition || !to) return;
  const move = moveOf(location.href, to, event.activation.navigationType === "traverse");
  if (move?.kind !== "smart") return;
  nameLayers();
  event.viewTransition.finished.finally(forgetLayers);
});

addEventListener("pagereveal", (event) => {
  const activation = window.navigation?.activation;
  if (!event.viewTransition || !activation?.from?.url) return;
  const move = moveOf(activation.from.url, location.href, activation.navigationType === "traverse");
  if (!move) return;
  if (move.kind === "instant" || !move.ms) {
    event.viewTransition.skipTransition();
    return;
  }
  const root = document.documentElement;
  root.dataset.move = move.back ? `${move.kind}-back` : move.kind;
  root.style.setProperty("--move-ms", `${move.ms}ms`);
  root.style.setProperty("--move-ease", move.ease);
  root.style.setProperty("--move-x", move.x);
  root.style.setProperty("--move-y", move.y);
  const screen = document.querySelector("[data-mock-id=root]") || document.body;
  root.style.setProperty("--move-under", getComputedStyle(screen).backgroundColor);
  if (move.kind === "smart") nameLayers();
  event.viewTransition.finished.finally(() => {
    delete root.dataset.move;
    root.removeAttribute("style");
    forgetLayers();
  });
});
