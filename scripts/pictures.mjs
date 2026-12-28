// Takes the pictures of the README from the demo with invented titles:
//
//     cargo build --example demo
//     node scripts/pictures.mjs [FOLDER]
//
// They go into docs/pictures/ if no folder is given.

import { browser, demo, wait } from "./browser.mjs";

const folder = process.argv[2] ?? new URL("../docs/pictures", import.meta.url).pathname;
/** Name, page, how high the window is, and what is at the top of the picture. */
const PAGES = [
  ["today", "/", 900],
  ["charts", "/charts?range=month", 900],
  ["shelf", "/shelf", 900],
  ["kanji", "/charts?show=kanji&range=all&by=jlpt", 760, "#kanji"],
];

const { url } = await demo("--story", "--step", "4");
const b = await browser();
for (const dark of [false, true]) {
  for (const [name, page, height, top] of PAGES) {
    await b.view(1280, height, { dark });
    await b.open(url + page);
    if (top) {
      await b.until(`!!document.querySelector("${top}")`, top);
      await b.js(`scrollTo(0, document.querySelector("${top}").getBoundingClientRect().top + scrollY - 80)`);
      await wait(300);
    }
    await b.until("[...document.images].every((image) => image.complete || image.getBoundingClientRect().top > innerHeight)", "the covers");
    await b.picture(`${folder}/${name}-${dark ? "dark" : "light"}.png`);
  }
}
if (b.logs.length) throw Error(`The pages had errors: ${JSON.stringify(b.logs)}`);
console.log(`${PAGES.length * 2} pictures in ${folder}`);
process.exit(0);
