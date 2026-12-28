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
  fuji: "M2.500 19 9 6h6l6.500 13zM6.250 11.500l2.900 2 2.850-2 2.850 2 2.900-2",
  tower: "M12 2v4.500M10.700 6.500 8.500 20.500M13.300 6.500l2.200 14M8.500 9.500h7M8 14h8M5.500 20.500h13",
  map: "M4 6.500 9 4l6 2.500L20 4v13.500L15 20l-6-2.500L4 20zM9 4v13.500M15 6.500V20",
  bridge: "M2 19.500c4-9.500 16-9.500 20 0M5 14.500V6.500M12 12V4M19 14.500V6.500M5 9.500c4-3.200 10-3.200 14 0",
  pagoda: "M12 2v2.500M6 9l6-4.500L18 9zM9 9v3.500M15 9v3.500M4.500 16 9 12.500h6l4.500 3.500zM8 16v4.500M16 16v4.500M4 20.500h16",
  crane: "M9 12c3.500-3.500 9-2 12.500 1.500-4 2.500-11 3-12.500-1.500zM9 12C6 9 10.500 6.500 8.500 4 7.500 2.700 5.500 3.300 5.500 5L2.500 6.500M14 15.500v6M17 15.300v3h-3",
  leaf: "M5 19C3.500 10 9 4 20 4c0 11-6 16.500-15 15zM3.500 20.500 14 10M9.500 14.500V10M9.500 14.500H14",
  cat: "M4.500 3.500 9 7h6l4.500-3.500V13a7.500 7.500 0 0 1-15 0zM9 11v.100M15 11v.100M9.500 14.700c.300 1.700 2.500 1.700 2.500 0 0 1.700 2.200 1.700 2.500 0",
  stars: "M8 2.500q.900 5.100 6 6-5.100.900-6 6-.900-5.100-6-6 5.100-.900 6-6zM17.500 12.500q.700 3.800 4.500 4.500-3.800.700-4.500 4.500-.700-3.800-4.500-4.500 3.800-.700 4.500-4.500z",
  noodles: "M3 12h18c0 4-2 6.500-5 8H8c-3-1.500-5-4-5-8zM7 3.500V8.500M10.300 3.500V8.500M13.700 3.500V8.500M17 3.500V8.500",
  frog: "M4.300 11.200a3.400 3.400 0 1 1 5.900-3h3.600a3.400 3.400 0 1 1 5.900 3c3 5.300-1.700 8.800-7.700 8.800s-10.700-3.500-7.700-8.800zM7.500 14c2.500 2.500 6.500 2.500 9 0M7.200 7.500v.100M16.800 7.500v.100",
  lunch: "M12 3.500c1.500 0 2.400.800 3.200 2.100l5 9c1.400 2.700 0 5.400-2.700 5.400h-11c-2.700 0-4.100-2.700-2.700-5.400l5-9c.800-1.300 1.700-2.100 3.200-2.100zM8.500 20v-5.500h7V20",
  ship: "M3 14.500h18l-3 6H6zM11 14.500V3M11 4c5.500.500 8 3.500 8 7.500h-8M7.500 6.500 5 11.500h6",
  snail: "M2.500 19.500h14c3 0 4.500-2 4.500-5V11M21 11l1-3.500M21 11l-3-3M15.500 14a5.500 5.500 0 1 0-11 0 5 5 0 0 0 5 5.500M13 14a2.500 2.500 0 1 0-2.500 2.500",
  magnet: "M5 4v8a7 7 0 0 0 14 0V4h-4.500v8a2.500 2.500 0 0 1-5 0V4zM5 8.500h4.500M14.500 8.500H19",
  covers: "M7 3.500h11v17H7a2.500 2.500 0 0 1-2.500-2.500V6A2.500 2.500 0 0 1 7 3.500M18 15.500H7A2.500 2.500 0 0 0 4.500 18M9.500 8h5",
  moon: "M19.500 14.500A8 8 0 1 1 9.500 4.500a6.500 6.500 0 0 0 10 10zM17 3.500v5M14.500 6h5",
  four: "M4 4h6.500v6.500H4zM13.500 4H20v6.500h-6.500zM4 13.500h6.500V20H4zM13.500 13.500H20V20h-6.500z",
  target: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M12 7.700a4.300 4.300 0 1 0 0 8.600 4.300 4.300 0 0 0 0-8.600M12 12v.100",
  dice: "M7 4h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3M8 8v.100M12 12v.100M16 16v.100",
  signpost: "M12 2.500v19M12 4.500h6L20.500 7 18 9.500h-6M12 11.500H6L3.500 14 6 16.500h6M8.500 21.500h7",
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
  six: (inset) => corners(6, 47 - inset, 0),
  flower: (inset) => {
    const r = 42.500 - inset;
    const at = (i) => [Math.sin((i * Math.PI) / 5) * r, -Math.cos((i * Math.PI) / 5) * r].map((n) => (48 + n).toFixed(1)).join(" ");
    const bump = (2 * r * Math.sin(Math.PI / 10) * 0.56).toFixed(1);
    return { d: `M${at(0)}${Array.from({ length: 10 }, (_, i) => `A${bump} ${bump} 0 0 1 ${at(i + 1)}`).join("")}z` };
  },
};
const corners = (n, r, turn) => ({ d: `M${Array.from({ length: n }, (_, i) => [Math.sin((i * 2 * Math.PI) / n + turn) * r, Math.cos((i * 2 * Math.PI) / n + turn) * r].map((at) => (48 + at).toFixed(1)).join(" ")).join("L")}z` });

const EDGE_OF = { road: "round", characters: "eight", words: "eight", kanji: "eight", streak: "round", days: "round", year: "round", finished: "eight", hourglass: "eight", clock: "flower", sunrise: "flower", blossom: "flower", home: "flower", heart: "flower", torii: "flower",
  fuji: "six", tower: "six", map: "six", bridge: "six", pagoda: "six", crane: "six", ship: "six",
  leaf: "round", cat: "round", stars: "round", noodles: "round", frog: "round",
  lunch: "flower", snail: "flower", magnet: "flower", covers: "flower", moon: "flower", four: "flower", target: "flower", dice: "flower", signpost: "flower" };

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
