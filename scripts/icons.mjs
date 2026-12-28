// Draws the pictures in src/web/icons/ from src/web/icon.svg, with the browser
// that the checks use:
//
//     node scripts/icons.mjs
//
// The shape is in icon.svg, white on blue. A phone cuts its own outline, so the
// pictures for it have blue up to the edge. At 16 pixels the strokes of 道 would
// run into each other, so that one is drawn on the pixels themselves.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { browser, wait } from "./browser.mjs";

const web = new URL("../src/web/", import.meta.url).pathname;
const source = readFileSync(`${web}icon.svg`, "utf8");
const [, blue] = source.match(/<rect [^>]*fill="(#\w+)"/);
const [sign] = source.match(/<path .*\/>/);

const SMALL = `
.#..#....#....
..#..#..#.....
...###########
.......#......
.....#######..
###..#.....#..
..#..#######..
..#..#.....#..
..#..#######..
..#..#.....#..
..#..#######..
..#...........
.#.##.........
#....#########`.trim().split("\n");

/** `share` is how much of the width 道 takes, and `round` the corners in 64ths. */
const drawn = ({ share, round, ground = blue }) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">${ground ? `<rect width="64" height="64" rx="${round}" fill="${ground}"/>` : ""}
   <g transform="translate(32 32) scale(${share / 0.6875}) translate(-32 -32)">${sign}</g></svg>`;
const small = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" rx="3" fill="${blue}"/>
  ${SMALL.map((line, y) => [...line].map((c, x) => (c === "#" ? `<rect x="${x + 1}" y="${y + 1}" width="1" height="1" fill="#fff"/>` : "")).join("")).join("")}</svg>`;

const PICTURES = {
  "tab-16": [16, small],
  "tab-32": [32, drawn({ share: 0.86, round: 8 })],
  "tab-48": [48, drawn({ share: 0.8, round: 10 })],
  "home-180": [180, drawn({ share: 0.66, round: 0 })],
  "home-192": [192, drawn({ share: 0.6875, round: 14 })],
  "home-512": [512, drawn({ share: 0.6875, round: 14 })],
  // Android cuts up to a tenth off each side, and a round one the corners.
  "mask-512": [512, drawn({ share: 0.54, round: 0 })],
  // Only the shape counts here: the phone colours it.
  "mono-512": [512, drawn({ share: 0.54, round: 0, ground: null })],
};

const b = await browser();
await b.cdp("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
mkdirSync(`${web}icons`, { recursive: true });
for (const [name, [size, svg]] of Object.entries(PICTURES)) {
  await b.view(Math.max(size, 100), Math.max(size, 100));
  const { frameTree } = await b.cdp("Page.getFrameTree");
  await b.cdp("Page.setDocumentContent", { frameId: frameTree.frame.id, html: `<!doctype html><style>*{margin:0;padding:0}svg{display:block;width:${size}px;height:${size}px}</style>${svg}` });
  await wait(100);
  const { data } = await b.cdp("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: size, height: size, scale: 1 } });
  writeFileSync(`${web}icons/${name}.png`, Buffer.from(data, "base64"));
  console.log(name, Buffer.from(data, "base64").length);
}
await b.close();
process.exit(0);
