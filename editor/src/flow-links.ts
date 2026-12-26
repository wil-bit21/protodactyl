import type { Op } from "./api";
import type { Plan } from "./ops";

export function newLinkPlan(link: Op, label: string): Plan {
  return (view) => {
    if (view.file("flows.json")?.start) return { batch: [link], label };
    return { batch: [link, { op: "flow.start", screen: String(link.from).split("/")[0] }], label };
  };
}
