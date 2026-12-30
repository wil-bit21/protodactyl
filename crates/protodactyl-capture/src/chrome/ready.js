async function () {
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve()));
  const layout = () => {
    const parts = [];
    for (const el of document.body.getElementsByTagName("*")) {
      const r = el.getBoundingClientRect();
      parts.push(r.x + "," + r.y + "," + r.width + "," + r.height);
    }
    parts.push(document.documentElement.scrollWidth + "," + document.documentElement.scrollHeight);
    return parts.join(";");
  };
  const settle = () => {
    for (const animation of document.getAnimations()) {
      if (animation.timeline !== document.timeline) continue;
      if (animation.effect?.getComputedTiming().endTime === Infinity) animation.cancel();
      else if (animation.playState === "running" && animation.playbackRate !== 0) animation.finish();
    }
  };
  const resources = () => performance.getEntriesByType("resource").length;
  for (;;) {
    if (document.readyState !== "complete" || document.fonts.status !== "loaded") {
      await sleep(50);
      continue;
    }
    const count = resources();
    await sleep(500);
    if (resources() !== count || document.fonts.status !== "loaded") continue;
    settle();
    const before = layout();
    await frame();
    await frame();
    settle();
    if (layout() === before) return true;
  }
}
