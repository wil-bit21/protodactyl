function (idAttr) {
  const hex2 = (n) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0").toUpperCase();
  const canvas = document.createElement("canvas");
  canvas.width = 1;
  canvas.height = 1;
  const g = canvas.getContext("2d", { willReadFrequently: true });
  const viaCanvas = (value) => {
    if (!g) return null;
    g.clearRect(0, 0, 1, 1);
    g.fillStyle = "#000000";
    g.fillStyle = value;
    g.fillRect(0, 0, 1, 1);
    const d = g.getImageData(0, 0, 1, 1).data;
    if (d[3] === 0) return null;
    let out = "#" + hex2(d[0]) + hex2(d[1]) + hex2(d[2]);
    if (d[3] < 255) out += hex2(d[3]);
    return out;
  };
  const toHex = (value) => {
    if (!value || value === "transparent") return null;
    const m = value.match(/^rgba?\(([^)]+)\)$/);
    if (!m) return viaCanvas(value);
    const tokens = m[1].split(/[\s,\/]+/).filter(Boolean);
    const parts = tokens.map(parseFloat);
    if (parts.length < 3 || parts.slice(0, 3).some(Number.isNaN)) return viaCanvas(value);
    let alpha = 1;
    if (parts.length > 3 && !Number.isNaN(parts[3])) {
      alpha = tokens[3].endsWith("%") ? parts[3] / 100 : parts[3];
    }
    if (alpha <= 0) return null;
    let out = "#" + hex2(parts[0]) + hex2(parts[1]) + hex2(parts[2]);
    if (alpha < 1) out += hex2(alpha * 255);
    return out;
  };
  const px = (value) => {
    const n = parseFloat(value);
    return Number.isNaN(n) ? null : n;
  };
  const firstFamily = (value) => {
    if (!value) return null;
    const first = value.split(",")[0].trim().replace(/^["']|["']$/g, "").trim();
    return first || null;
  };
  const interactiveSelector = "button, a[href], input, textarea, select, [role]";
  const mediaSelector = "img, svg, canvas, video";
  const roleOf = (el) => {
    const aria = el.getAttribute("role");
    if (aria) return aria.toLowerCase() === "textbox" ? "textfield" : aria.toLowerCase();
    const tag = el.tagName.toLowerCase();
    if (tag === "button") return "button";
    if (tag === "a") return "link";
    if (tag === "textarea" || tag === "select") return "textfield";
    if (tag === "input") {
      const type = (el.getAttribute("type") || "text").toLowerCase();
      if (type === "checkbox") return "checkbox";
      if (type === "radio") return "radio";
      if (type === "range") return "slider";
      if (type === "button" || type === "submit" || type === "reset") return "button";
      return "textfield";
    }
    if (/^h[1-6]$/.test(tag)) return "heading";
    if (tag === "img" || tag === "svg") return "image";
    if (tag === "ul" || tag === "ol") return "list";
    if (tag === "li") return "listitem";
    return "none";
  };
  const inlineTags = new Set(["em", "strong", "b", "i", "u", "s", "small", "mark", "sub", "sup", "span", "a", "code", "abbr", "cite", "q", "kbd", "samp", "var", "time", "label"]);
  const blockers = "button, input, textarea, select, [role], img, svg, video, canvas";
  const hiddenNow = (el, cs) =>
    cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.opacity) === 0;
  const absorbable = (el) => {
    if (el.getAttribute(idAttr) !== null) return false;
    if (!inlineTags.has(el.tagName.toLowerCase())) return false;
    const cs = getComputedStyle(el);
    if (cs.display !== "inline" || hiddenNow(el, cs)) return false;
    if (el.querySelector("[" + idAttr + "]")) return false;
    return !el.querySelector(blockers);
  };
  const rawText = (el) => {
    let text = "";
    for (const child of el.childNodes) {
      if (child.nodeType === 3) text += child.nodeValue;
      else if (child.nodeType === 1 && absorbable(child)) text += rawText(child);
    }
    return text;
  };
  const typed = new Set(["text", "search", "email", "tel", "url", "number"]);
  const fieldText = (el) => {
    const tag = el.tagName.toLowerCase();
    const type = (el.getAttribute("type") || "text").toLowerCase();
    if (tag !== "textarea" && !(tag === "input" && typed.has(type))) return "";
    return el.value || el.getAttribute("placeholder") || "";
  };
  const ownText = (el) => {
    const text = (rawText(el) || fieldText(el)).replace(/\s+/g, " ").trim();
    return text.length ? text : null;
  };
  const styleOf = (el, cs) => {
    const style = {};
    const set = (key, value) => {
      if (value !== null && value !== undefined) style[key] = value;
    };
    set("background", toHex(cs.backgroundColor));
    set("color", toHex(cs.color));
    const borderWidth = px(cs.borderTopWidth);
    if (borderWidth) {
      set("borderWidth", borderWidth);
      set("borderColor", toHex(cs.borderTopColor));
    }
    set("fontSize", px(cs.fontSize));
    set("lineHeight", px(cs.lineHeight));
    set("radius", px(cs.borderTopLeftRadius));
    set("opacity", px(cs.opacity));
    const weight = parseInt(cs.fontWeight, 10);
    if (!Number.isNaN(weight)) set("fontWeight", weight);
    set("fontFamily", firstFamily(cs.fontFamily));
    const padding = [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map(px);
    if (padding.every((n) => n !== null)) set("padding", padding);
    const gap = px(cs.columnGap) ?? px(cs.rowGap);
    if (gap !== null) set("gap", gap);
    set("shadow", cs.boxShadow !== "none" && cs.boxShadow !== "");
    return style;
  };
  const walk = (el, ancestorHidden) => {
    const cs = getComputedStyle(el);
    const id = el.getAttribute(idAttr);
    const rect = el.getBoundingClientRect();
    const inheritedHidden =
      ancestorHidden ||
      cs.display === "none" ||
      cs.visibility === "hidden" ||
      parseFloat(cs.opacity) === 0;
    const hidden = inheritedHidden;
    const empty = rect.width === 0 || rect.height === 0;
    const children = [];
    for (const child of el.children) {
      if (!inheritedHidden && absorbable(child)) continue;
      for (const node of walk(child, inheritedHidden)) children.push(node);
    }
    const text = ownText(el);
    const interactive = el.matches(interactiveSelector);
    const media = el.matches(mediaSelector);
    const keep = id !== null || (!hidden && !empty && (text !== null || interactive || media));
    if (!keep) return children;
    return [
      {
        id: id,
        nativeType: el.getAttribute("data-native-type") || el.tagName.toLowerCase(),
        role: roleOf(el),
        bounds: [rect.x, rect.y, rect.width, rect.height],
        text: text,
        style: styleOf(el, cs),
        styleSource: "exact",
        visible: !hidden,
        children: children,
      },
    ];
  };
  const root = document.body;
  const out = [];
  for (const child of root.children) {
    for (const node of walk(child, false)) out.push(node);
  }
  return JSON.stringify(out);
}
