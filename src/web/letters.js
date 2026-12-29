// The Japanese part of the font, a few signs to a file. The browser is told of a file once
// one of its signs is on a page: all 496 of them made each page slower to lay out, whether
// it had any Japanese or not. It still fetches a file only for text in bold.

import { SIGNS } from "./signs.js";

let files;
/** Where the file after each one begins in SIGNS. */
const nexts = [];
const told = new Set();
/** What is in none of these files: the letters of app.css, and signs between words. */
const LATIN = /^[\0-\u00ff\u2000-\u206f]*$/;

/** Tells the browser of the files that a text needs. */
export function letters(text) {
  if (LATIN.test(text)) return;
  if (!files) {
    files = SIGNS.split(" ");
    let at = 0;
    for (const signs of files) nexts.push((at += signs.length + 1));
  }
  for (const sign of new Set(text)) {
    if (told.has(sign)) continue;
    told.add(sign);
    const at = sign === " " ? -1 : SIGNS.indexOf(sign);
    if (at < 0) continue;
    const n = nexts.findIndex((next) => at < next);
    const signs = [...files[n]];
    for (const one of signs) told.add(one);
    const unicodeRange = signs.map((one) => `U+${one.codePointAt(0).toString(16)}`).join();
    document.fonts.add(new FontFace("Seed", `url(/assets/fonts/seed2-800-${n}.woff2)`, { weight: "800", display: "swap", unicodeRange }));
  }
}
