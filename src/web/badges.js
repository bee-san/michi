// The badges of achievements: stamps, as in a stamp book of a railway line. One
// that is earned is printed in full, and the place of any other is a dashed line.

import { ICONS, svg } from "./kit.js";

/** One for each `badge` in src/achievements.rs, on a field of 24 × 24. Those of
 * activities are their signs in kit.js. */
const DRAWINGS = {
  road: "M5 21 10.500 9M19 21 13.500 9M12 20v-1.500M12 15.500V14M12 11.500v-.500M3 9h18M8 9a4 4 0 0 1 8 0",
  games: "M7.500 7h9a5 5 0 0 1 4.800 6.300l-.700 2.600a2.300 2.300 0 0 1-4 .800L15 14.500H9l-1.600 2.200a2.300 2.300 0 0 1-4-.800l-.700-2.600A5 5 0 0 1 7.500 7M8 9.200v3M6.500 10.700h3M15.300 10.700h.100M17.800 10.700h.100",
  characters: "M18.500 4v16M14 4v11M9.500 4v16M5 4v8",
  words: "M4 4.500h16v11.500h-8L7.500 20v-4H4zM8 8.500h8M8 12h5",
  kanji: "M4 4h16v16H4zM12 7v10M8 10h8M12 10.200 8.500 14.500M12 10.200l3.500 4.300",
  cards: "M4 8h11v12H4zM8.500 8V4h11v12H15",
  known: "M5 4h14v16H5zM8.500 12l2.500 2.500 4.500-5",
  streak: ICONS.flame,
  days: ICONS.today,
  year: ICONS.history,
  finished: "M6 4h12v16H6zM14.500 4v8L12 10.200 9.500 12V4",
  hourglass: "M6 4h12M6 20h12M7.500 4c0 4 4.500 5 4.500 8s-4.500 4-4.500 8M16.500 4c0 4-4.500 5-4.500 8s4.500 4 4.500 8",
  clock: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 8v4l3 2",
  sunrise: "M3 18h18M7 18a5 5 0 0 1 10 0M12 5.500v4M4.800 10.300l2 2M19.200 10.300l-2 2",
  blossom: "M9 6.800a3 3 0 1 0 6 0 3 3 0 1 0-6 0M13.900 10.400a3 3 0 1 0 6 0 3 3 0 1 0-6 0M12.100 16.200a3 3 0 1 0 6 0 3 3 0 1 0-6 0M5.900 16.200a3 3 0 1 0 6 0 3 3 0 1 0-6 0M4.100 10.400a3 3 0 1 0 6 0 3 3 0 1 0-6 0M12 12v.100",
  home: "M4 11.500 12 4l8 7.500M6 10v10h12V10M10 20v-5h4v5",
  heart: "M12 20C5 15 3.500 11.500 3.500 9A4.300 4.300 0 0 1 12 7.500 4.300 4.300 0 0 1 20.500 9c0 2.500-1.500 6-8.500 11z",
  torii: "M3 5c6 1.500 12 1.500 18 0M5 10.500h14M7.500 6.200V20M16.500 6.200V20M12 6.200v4.300",
};

/** The edge of a stamp, `inset` further in. */
const EDGES = {
  round: (inset) => ({ d: `M${2 + inset} 48a${46 - inset} ${46 - inset} 0 1 0 ${92 - 2 * inset} 0a${46 - inset} ${46 - inset} 0 1 0 ${2 * inset - 92} 0` }),
  square: (inset) => {
    const [side, r] = [84 - 2 * inset, 18 - inset / 2];
    const line = side - 2 * r;
    return { d: `M${6 + inset + r} ${6 + inset}h${line}a${r} ${r} 0 0 1 ${r} ${r}v${line}a${r} ${r} 0 0 1 ${-r} ${r}h${-line}a${r} ${r} 0 0 1 ${-r} ${-r}v${-line}a${r} ${r} 0 0 1 ${r} ${-r}z` };
  },
  eight: (inset) => corners(8, 47 - inset, Math.PI / 8),
  flower: (inset) => {
    const r = 42.500 - inset;
    const at = (i) => [Math.sin((i * Math.PI) / 5) * r, -Math.cos((i * Math.PI) / 5) * r].map((n) => (48 + n).toFixed(1)).join(" ");
    const bump = (2 * r * Math.sin(Math.PI / 10) * 0.56).toFixed(1);
    return { d: `M${at(0)}${Array.from({ length: 10 }, (_, i) => `A${bump} ${bump} 0 0 1 ${at(i + 1)}`).join("")}z` };
  },
};
const corners = (n, r, turn) => ({ d: `M${Array.from({ length: n }, (_, i) => [Math.sin((i * 2 * Math.PI) / n + turn) * r, Math.cos((i * 2 * Math.PI) / n + turn) * r].map((at) => (48 + at).toFixed(1)).join(" ")).join("L")}z` });

const EDGE_OF = { road: "round", characters: "eight", words: "eight", kanji: "eight", streak: "round", days: "round", year: "round", finished: "eight", hourglass: "eight", clock: "flower", sunrise: "flower", blossom: "flower", home: "flower", heart: "flower", torii: "flower" };

/** The higher a step of its kind, the richer the edge. */
const rings = (step) => [[["ring", 4.500]], [["ring", 3], ["ring", 5.500]], [["beads", 5]], [["beads", 4.500], ["ring", 8]]][Math.min(step, 4) - 1];

/** The badge of an achievement. The name always stands next to it. */
export function badge({ badge, label: said, step, day }, size = 96) {
  // Smaller than this nobody can read it, and the name says it anyway.
  const label = size >= 96 && said;
  const edge = EDGES[EDGE_OF[badge] ?? "square"];
  // Without a label the drawing has the whole field.
  const place = label ? "translate(29.500 12.500) scale(1.540)" : "translate(23 23) scale(2.080)";
  return svg("svg", { class: `badge ${day ? "earned" : "open"}`, width: size, height: size, viewBox: "0 0 96 96", "aria-hidden": "true" },
    svg("path", { class: "edge", ...edge(0) }), day && rings(step).map(([kind, inset]) => svg("path", { class: kind, ...edge(inset) })),
    svg("path", { class: "drawn", d: DRAWINGS[badge] ?? ICONS[badge] ?? ICONS.star, transform: place }),
    label && svg("text", { class: label.length > 5 && "long", x: 48, y: 69, "text-anchor": "middle" }, label));
}
