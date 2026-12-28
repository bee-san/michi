// Draws the covers of the invented titles in examples/story/, and the plain ones in
// examples/covers/, with the browser that the checks use:
//
//     node scripts/covers.mjs FONTS [--sheet sheet.png]
//
// FONTS is a folder with four files from https://github.com/google/fonts (SIL Open Font License):
// DelaGothicOne-Regular.ttf, KaiseiDecol-Bold.ttf, YujiSyuku-Regular.ttf and MPLUSRounded1c-Black.ttf.
// Everything on them was drawn for Michi. No title, person or place is a real one.

import { readFileSync, writeFileSync } from "node:fs";
import { browser, wait } from "./browser.mjs";

const examples = new URL("../examples/", import.meta.url).pathname;
const [fonts] = process.argv.slice(2);
if (!fonts) throw Error("Say where the fonts are: node scripts/covers.mjs FONTS");
const FACES = { dela: "DelaGothicOne-Regular", kaisei: "KaiseiDecol-Bold", yuji: "YujiSyuku-Regular", round: "MPLUSRounded1c-Black" };
const faces = Object.entries(FACES)
  .map(([name, file]) => `@font-face{font-family:${name};src:url(data:font/ttf;base64,${readFileSync(`${fonts}/${file}.ttf`).toString("base64")})}`).join("");

/** The same numbers each time. */
let seed = 1;
const roll = (low, high) => {
  seed = (seed * 48271) % 2147483647;
  return low + (seed / 2147483647) * (high - low);
};
const many = (count, draw) => Array.from({ length: count }, (_, i) => draw(i)).join("");
let grounds = 0;
/** A ground that goes from one colour to the next, from the top down. */
const fade = (stops, x = 0, y = 0, w = 600, h = 900) => {
  const id = `g${++grounds}`;
  return `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1">${stops.map((colour, i) => `<stop offset="${i / (stops.length - 1)}" stop-color="${colour}"/>`).join("")}</linearGradient><rect x="${x}" y="${y}" width="${w}" height="${h}" fill="url(#${id})"/>`;
};
const glow = (x, y, r, colour, strength = 0.8) => {
  const id = `g${++grounds}`;
  return `<radialGradient id="${id}"><stop offset="0" stop-color="${colour}" stop-opacity="${strength}"/><stop offset="1" stop-color="${colour}" stop-opacity="0"/></radialGradient><circle cx="${x}" cy="${y}" r="${r}" fill="url(#${id})"/>`;
};
const path = (d, fill, more = "") => `<path d="${d}" fill="${fill}" ${more}/>`;
const line = (d, stroke, width, more = "") => `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" ${more}/>`;
const box = (x, y, w, h, fill, r = 0) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}"/>`;
const dot = (x, y, r, fill, more = "") => `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" ${more}/>`;
const stars = (count, bottom, colour = "#fff") => many(count, () => dot(roll(0, 600), roll(0, bottom), roll(0.8, 2.6), colour, `opacity="${roll(0.4, 1).toFixed(2)}"`));
/** Hills from one side to the other. */
const hills = (y, height, width, colour, shift = 0) => {
  let d = `M-60 900 L-60 ${y}`;
  for (let x = -60 + shift; x < 700; x += width) d += ` Q${x + width / 2} ${y - height * roll(0.5, 1.2)} ${x + width} ${y + roll(-10, 12)}`;
  return path(`${d} L700 900 Z`, colour);
};
const cloud = (x, y, size, colour) => `<g fill="${colour}">${dot(x, y, size * 0.5)}${dot(x + size * 0.55, y - size * 0.22, size * 0.62)}${dot(x + size * 1.2, y - size * 0.02, size * 0.5)}<rect x="${x - size * 0.45}" y="${y}" width="${size * 2.1}" height="${size * 0.5}" rx="${size * 0.25}"/></g>`;

/** Words across, or down with `down`. Each line is [text, x, y, size, colour]. */
const words = (face, lines, { down = false, edge = "", apart = 0 } = {}) => lines
  .map(([text, x, y, size, colour]) => `<text x="${x}" y="${y}" font-family="${face}" font-size="${size}" fill="${colour}" ${down ? `style="writing-mode:vertical-rl;letter-spacing:${apart}px"` : `text-anchor="middle" letter-spacing="${apart}"`} ${edge ? `stroke="${edge}" stroke-width="${size / 7}" stroke-linejoin="round" paint-order="stroke"` : ""}>${text}</text>`).join("");

/** File, the drawing, and its words. */
const COVERS = {
  lighthouse: [() => fade(["#16365c", "#33688a", "#f0a07c", "#ffd9a0"], 0, 0, 600, 620) + stars(40, 220)
    + glow(425, 268, 330, "#fff3c4", 0.55) + path("M425 262 L-40 120 L-40 330 Z", "#fff6d2", 'opacity=".34"') + path("M425 262 L640 210 L640 330 Z", "#fff6d2", 'opacity=".3"')
    + cloud(60, 470, 70, "#f7b795") + cloud(230, 520, 50, "#fbc9a4")
    + fade(["#2f7186", "#17475f", "#0d2c44"], 0, 610, 600, 290)
    + many(46, () => line(`M${roll(-20, 560)} ${roll(630, 880)} h${roll(20, 90)}`, "#ffd9a0", 2.5, `opacity="${roll(0.15, 0.6).toFixed(2)}"`))
    + path("M290 700 Q340 600 430 590 Q540 585 620 640 L620 760 Q440 720 290 700Z", "#122a3a") + path("M330 655 Q390 596 450 594 Q560 592 620 640 L620 660 Q470 610 330 655Z", "#3c6b52")
    + path("M392 602 L404 300 L446 300 L458 602Z", "#fbf4e6") + path("M397 480 L401 400 L449 400 L453 480Z", "#d5483f") + path("M393 580 L396 520 L454 520 L457 580Z", "#d5483f")
    + box(392, 288, 66, 14, "#26394a", 4) + box(404, 240, 42, 50, "#fff0b0") + box(402, 240, 5, 50, "#26394a") + box(422, 240, 5, 50, "#26394a") + box(443, 240, 5, 50, "#26394a") + path("M394 242 L425 206 L456 242Z", "#d5483f")
    + path("M120 742 L230 742 L212 774 L138 774Z", "#f4ead6") + path("M172 736 L172 660 L222 730Z", "#fff") + path("M166 736 L166 676 L132 730Z", "#f0a07c"),
  () => words("kaisei", [["潮風の", 200, 150, 92, "#fff"], ["灯台守", 230, 258, 104, "#fff"]], { edge: "#16365c" }) + words("kaisei", [["The Keeper of Shiokaze Light", 300, 850, 28, "#fff3dc"]], { apart: 1, edge: "#0d2c44" })],

  thaw: [() => fade(["#a9c8dd", "#d9e8ef", "#fbf3ec"], 0, 0, 600, 640) + path("M-20 470 L110 300 L210 420 L330 250 L470 430 L560 350 L640 460 L640 640 L-20 640Z", "#8fb1c9") + path("M110 300 L160 362 L128 352 L104 372 L74 348Z M330 250 L392 330 L350 316 L324 344 L280 320Z", "#fff")
    + hills(600, 40, 260, "#e9f1f5") + box(-10, 640, 620, 270, "#f7fafb")
    + path("M-10 720 L610 668 L610 900 L-10 900Z", "#c4d5de") + path("M-10 736 L610 684 L610 700 L-10 756Z", "#f2c14e")
    + line("M-10 610 L610 610", "#6d7f8c", 5) + many(16, (i) => box(i * 40 - 6, 606, 18, 12, "#6d7f8c"))
    + box(300, 486, 330, 120, "#c4473d", 18) + box(300, 548, 330, 14, "#f6e7cf") + many(5, (i) => box(326 + i * 60, 506, 42, 34, "#ffe9ad", 5)) + dot(350, 606, 15, "#3a4752") + dot(420, 606, 15, "#3a4752") + dot(540, 606, 15, "#3a4752")
    + box(96, 470, 8, 260, "#3f5566") + path("M62 474 L138 474 L118 448 L82 448Z", "#3f5566") + glow(100, 492, 90, "#ffe49a", 0.9)
    + box(150, 560, 150, 80, "#5d7c91", 6) + path("M134 562 L316 562 L290 532 L160 532Z", "#2f4a5c") + path("M134 562 L316 562 L290 536 L160 536Z", "#fff", 'opacity=".75"')
    + line("M520 900 Q500 800 540 740 Q560 700 530 640 M540 740 Q590 700 600 650 M528 800 Q470 760 452 700", "#5a4038", 12) + many(46, () => dot(roll(430, 610), roll(620, 780), roll(4, 9), roll(0, 1) > 0.5 ? "#e88fa5" : "#f7bccb"))
    + many(50, () => dot(roll(0, 600), roll(0, 640), roll(1.5, 4), "#fff", 'opacity=".85"')),
  () => words("kaisei", [["雪どけ駅の", 300, 128, 84, "#234056"], ["十七分", 300, 232, 96, "#c4473d"]], { edge: "#f4fafc" }) + words("kaisei", [["Seventeen Minutes at Thaw Station", 262, 862, 24, "#234056"]], { edge: "#f7fafb" })],

  bookboat: [() => fade(["#0b1036", "#1c2461", "#4a3f8f"], 0, 0, 600, 560) + stars(110, 520) + glow(430, 210, 210, "#fdf0c0", 0.5) + dot(430, 210, 74, "#fdf3cf") + dot(404, 194, 12, "#efdca6") + dot(452, 236, 17, "#efdca6") + dot(446, 180, 8, "#efdca6")
    + path("M-10 560 L-10 470 L40 470 L40 440 L90 440 L90 490 L150 490 L150 456 L186 430 L222 456 L222 500 L300 500 L300 470 L360 470 L360 510 L430 510 L430 462 L500 462 L500 494 L560 494 L560 450 L620 450 L620 560Z", "#141842")
    + many(18, () => box(roll(0, 590), roll(500, 540), 7, 9, "#ffcf6b"))
    + fade(["#2c2d74", "#131644", "#090b28"], 0, 556, 600, 344) + many(26, (i) => box(430 - roll(20, 80), 580 + i * 11, roll(40, 130), 4, "#fdf0c0", 2)).replaceAll("/>", ' opacity=".4"/>')
    + glow(270, 600, 220, "#ffb84d", 0.55)
    + path("M70 650 Q290 720 500 640 Q470 760 380 770 L190 770 Q100 750 70 650Z", "#7c3b2a") + path("M70 650 Q290 720 500 640 L494 664 Q290 742 78 676Z", "#a9553a")
    + many(4, (i) => box(170 + (i % 2) * 8, 652 - i * 24, 96, 22, ["#d7604f", "#4f8f8b", "#e3b04b", "#7f6bb8"][i], 3) + box(176 + (i % 2) * 8, 657 - i * 24, 84, 4, "#fdf3dc"))
    + many(5, (i) => box(290 - (i % 2) * 6, 658 - i * 24, 88, 22, ["#5b7fc0", "#e3b04b", "#c65a78", "#4f8f8b", "#d7604f"][i], 3) + box(296 - (i % 2) * 6, 663 - i * 24, 76, 4, "#fdf3dc"))
    + line("M424 668 L424 470 Q424 450 404 450", "#3a1f1a", 8) + box(386, 454, 36, 46, "#ffd57a", 12) + box(384, 450, 40, 8, "#3a1f1a", 3) + box(384, 498, 40, 8, "#3a1f1a", 3),
  () => words("yuji", [["夜ふけの", 150, 66, 82, "#fdf3cf"], ["貸本船", 54, 126, 88, "#fff"]], { down: true, apart: 6 }) + words("kaisei", [["The Midnight Lending Boat", 300, 856, 28, "#e4dfff"]], { edge: "#090b28" })],

  bathhouse: [() => box(0, 0, 600, 900, "#fbe7c6") + many(24, (i) => path(`M300 470 L${300 + 900 * Math.cos((i * Math.PI) / 12)} ${470 + 900 * Math.sin((i * Math.PI) / 12)} L${300 + 900 * Math.cos((i * Math.PI) / 12 + 0.13)} ${470 + 900 * Math.sin((i * Math.PI) / 12 + 0.13)}Z`, "#f7c65b"))
    + many(9, (i) => dot(300 + (i - 4) * 44, 690 + Math.abs(i - 4) * -8, 58, "#fff")) + many(7, (i) => dot(300 + (i - 3) * 56, 640 - Math.abs(i - 3) * 6, 36, "#ffe4d2"))
    + path("M262 620 L300 760 L338 620Z", "#ff8a2b") + path("M278 620 L300 710 L322 620Z", "#ffe07a")
    + path("M250 620 L250 330 Q256 240 300 190 Q344 240 350 330 L350 620Z", "#e2473c") + path("M250 330 Q256 240 300 190 Q344 240 350 330Z", "#fdf6ea") + box(250, 430, 100, 26, "#fdf6ea") + box(250, 560, 100, 26, "#fdf6ea")
    + path("M250 500 L190 640 L250 610Z M350 500 L410 640 L350 610Z", "#2b5c7e") + dot(300, 376, 34, "#2b5c7e") + dot(300, 376, 25, "#bfe5ee") + `<text x="300" y="548" text-anchor="middle" font-family="dela" font-size="80" fill="#fff">ゆ</text>`
    + path("M-10 900 L-10 800 L70 800 L110 760 L240 760 L280 800 L610 800 L610 900Z", "#3b2a35") + path("M40 806 Q170 700 310 806Z", "#57404e") + box(118, 822, 116, 80, "#2b5c7e") + many(4, (i) => box(120 + i * 29, 822, 25, 38, "#4a86a8"))
    + many(6, (i) => box(330 + i * 44, 826, 26, 26, "#ffd57a", 3)),
  () => words("dela", [["銭湯", 300, 116, 104, "#e2473c"], ["ロケット部", 300, 184, 62, "#2b5c7e"]], { edge: "#fff" }) + words("dela", [["SENTO ROCKET CLUB", 440, 882, 19, "#fbe7c6"]])],

  foxpost: [() => fade(["#f8d9a0", "#f6b26b", "#e8804f"], 0, 0, 600, 600) + dot(440, 300, 82, "#fff1cf") + hills(470, 90, 240, "#c9603f") + hills(560, 80, 300, "#a8452f", -80) + hills(660, 70, 380, "#7d3024", -160)
    + many(60, () => { const x = roll(0, 600), y = roll(500, 660), s = roll(10, 22); return path(`M${x} ${y - s * 1.6} L${x + s * 0.8} ${y} L${x - s * 0.8} ${y}Z`, ["#d9792f", "#b8452a", "#e9a23a"][Math.floor(roll(0, 3))]); })
    + path("M-10 900 L-10 800 Q200 720 330 760 Q470 800 610 720 L610 900Z", "#51211d") + line("M20 900 Q230 780 360 800 Q500 820 640 690", "#e9b980", 26)
    + path("M330 742 Q420 700 500 742 Q590 690 560 600 Q600 760 500 800 L340 800Z", "#e9782d") + path("M560 600 Q600 640 582 700 Q570 650 548 640Z", "#fff6e8")
    + path("M330 800 Q300 700 340 640 L320 570 L360 602 L404 602 L444 570 L424 640 Q452 700 430 800Z", "#e9782d") + path("M350 660 Q382 706 414 660 Q420 730 402 800 L362 800 Q344 730 350 660Z", "#fff6e8") + dot(362, 636, 5, "#331512") + dot(402, 636, 5, "#331512") + dot(382, 656, 6, "#331512")
    + path("M330 596 L436 596 L424 566 L342 566Z", "#23436b") + box(322, 594, 122, 10, "#16304f", 5) + dot(383, 581, 8, "#f8d37a") + line("M346 690 L440 770", "#16304f", 9) + box(410, 744, 78, 56, "#c22f2b", 8) + path("M410 750 L449 780 L488 750", "none", 'stroke="#fff" stroke-width="5"')
    + many(16, () => box(roll(0, 580), roll(60, 480), 26, 17, "#fffaf0", 2).replace("/>", ` transform="rotate(${roll(-40, 40).toFixed(0)} 300 300)" opacity=".92"/>`)),
  () => words("round", [["きつね坂の", 300, 122, 78, "#7d3024"], ["郵便屋さん", 300, 216, 88, "#c22f2b"]], { edge: "#fff6e4" }) + words("round", [["The Postman of Fox Slope", 300, 872, 29, "#fff6e4"]], { edge: "#51211d" })],

  ramen: [() => fade(["#1a0b36", "#4b1a6b", "#a02f78"]) + stars(170, 900) + glow(300, 500, 420, "#ff7ab0", 0.45) + glow(120, 200, 200, "#5ad1e6", 0.35)
    + `<g transform="rotate(-14 300 520)">` + many(5, (i) => `<ellipse cx="300" cy="520" rx="${318 - i * 16}" ry="${78 - i * 7}" fill="none" stroke="${i % 2 ? "#ffcf5c" : "#ffe7a3"}" stroke-width="8"/>`)
    + path("M130 480 L470 480 Q470 690 340 700 L260 700 Q130 690 130 480Z", "#d8342f") + path("M130 480 L470 480 L467 524 L133 524Z", "#fff3dc") + many(9, (i) => line(`M${146 + i * 37} 492 h16 v18 h-10 v-9`, "#d8342f", 4))
    + `<ellipse cx="300" cy="480" rx="170" ry="46" fill="#fff3dc"/><ellipse cx="300" cy="482" rx="152" ry="37" fill="#e59a3c"/>` + many(8, (i) => line(`M${180 + i * 26} ${488 + (i % 3) * 5} q14 -14 28 0 t28 0`, "#ffe39b", 7))
    + dot(236, 468, 30, "#fff") + line("M236 468 m-4 0 a5 5 0 0 1 11 2 a11 11 0 0 1 -21 0 a16 16 0 0 1 27 -9", "#ff6f9d", 6) + dot(356, 466, 27, "#fff8ea") + dot(356, 466, 15, "#ffb52e") + box(290, 420, 44, 60, "#1d3b2c", 3) + path("M130 490 Q170 850 470 560 A170 46 0 0 1 130 490Z", "none") + "</g>"
    + many(6, (i) => line(`M${200 + i * 40} 400 q-16 -26 0 -50 t0 -50`, "#fff", 6, 'opacity=".4"'))
    + dot(500, 250, 34, "#5ad1e6") + `<ellipse cx="500" cy="250" rx="58" ry="12" fill="none" stroke="#c6f5ff" stroke-width="5" transform="rotate(20 500 250)"/>` + dot(90, 720, 22, "#ffcf5c") + dot(500, 770, 14, "#ff7ab0"),
  () => words("dela", [["ラーメン", 300, 128, 98, "#ffe7a3"], ["銀河食堂", 300, 226, 84, "#fff"]], { edge: "#2a0f4d" }) + words("dela", [["COSMIC NOODLE STOP", 300, 852, 30, "#ffcf5c"]])],

  mine: [() => box(0, 0, 600, 900, "#120d12") + glow(300, 520, 460, "#ff9d2e", 0.85) + glow(300, 520, 230, "#ffe08a", 0.8)
    + path("M-10 -10 L610 -10 L610 910 L470 910 Q560 640 480 470 Q420 330 300 330 Q180 330 120 470 Q40 640 130 910 L-10 910Z", "#1d1420") + path("M-10 -10 L610 -10 L610 910 L540 910 Q640 600 540 400 Q450 250 300 250 Q150 250 60 400 Q-40 600 60 910 L-10 910Z", "#2c1d2b")
    + many(14, (i) => { const left = i % 2, x = left ? roll(10, 100) : roll(500, 590), y = roll(280, 860), h = roll(40, 100), c = ["#49d6c8", "#7b6cf0", "#e858a6"][i % 3]; return path(`M${x} ${y} l${roll(8, 16)} ${-h} l${roll(10, 18)} ${h}Z`, c) + path(`M${x + 8} ${y} l6 ${-h * 0.8} l3 ${h * 0.8}Z`, "#fff", 'opacity=".35"'); })
    + line("M250 910 L286 560 M350 910 L314 560", "#3b2a26", 10) + many(8, (i) => box(300 - (30 + i * 9), 590 + i * i * 6 + i * 4, 60 + i * 18, 6 + i, "#4a332b", 2))
    + path("M264 700 L336 700 L348 610 Q300 590 252 610Z", "#3c5a78") + dot(300, 570, 27, "#f1c39a") + path("M270 566 Q300 520 330 566Z", "#f2b632") + dot(300, 545, 8, "#fff") + line("M340 624 L382 600", "#3c5a78", 16)
    + line("M382 600 L382 632", "#2a1c18", 4) + box(364, 632, 36, 46, "#fff0b5", 8) + box(362, 628, 40, 8, "#2a1c18", 3) + box(362, 674, 40, 8, "#2a1c18", 3) + glow(382, 654, 110, "#fff0b5", 0.8) + box(272, 696, 22, 34, "#241820", 5) + box(306, 696, 22, 34, "#241820", 5),
  () => words("dela", [["カンテラと", 300, 124, 74, "#ffe08a"], ["深い穴", 300, 226, 104, "#ff9d2e"]], { edge: "#120d12" }) + words("dela", [["LANTERN BELOW", 300, 866, 34, "#ffe08a"]], { edge: "#120d12" })],

  moss: [() => fade(["#d8efc4", "#9fd3a0", "#5fae86"]) + dot(150, 330, 60, "#fbffe6") + hills(560, 120, 280, "#7cc08a") + hills(650, 90, 260, "#4f9c6b", -90)
    + path("M180 640 L180 430 L160 430 L160 390 L184 390 L184 408 L206 408 L206 390 L230 390 L230 408 L250 408 L250 390 L274 390 L274 430 L256 430 L256 500 L330 500 L330 360 L306 360 L306 316 L332 316 L332 336 L358 336 L358 316 L384 316 L384 336 L410 336 L410 316 L436 316 L436 360 L414 360 L414 640Z", "#8b9a8d")
    + path("M330 640 L330 580 Q372 540 414 580 L414 640Z", "#4d5a55") + box(196, 470, 22, 40, "#4d5a55", 11) + box(360, 410, 24, 44, "#4d5a55", 12)
    + many(80, () => dot(roll(160, 436), roll(0, 1) > 0.45 ? roll(590, 650) : roll(400, 440), roll(8, 20), ["#3f8f4f", "#66b35a", "#2f7a45"][Math.floor(roll(0, 3))])) + many(24, () => dot(roll(306, 436), roll(316, 336), roll(5, 13), "#66b35a"))
    + path("M371 316 L371 250", "none", 'stroke="#54483c" stroke-width="6"') + path("M374 252 L436 270 L374 292Z", "#e7603f")
    + hills(760, 60, 240, "#2f7a45") + hills(830, 40, 200, "#1f5c37", -60)
    + many(9, (i) => { const x = 40 + i * 66 + roll(-14, 14), y = roll(780, 860); return box(x - 7, y, 14, 34, "#f6ecd6", 6) + path(`M${x - 28} ${y + 6} Q${x} ${y - 44} ${x + 28} ${y + 6}Z`, i % 3 ? "#d9503f" : "#e9a23a") + dot(x - 9, y - 8, 4, "#fff") + dot(x + 9, y - 6, 3.5, "#fff"); })
    + path("M250 800 Q250 724 300 724 Q350 724 350 800 Q300 818 250 800Z", "#bdf0a0") + dot(283, 766, 6, "#1f3d2a") + dot(317, 766, 6, "#1f3d2a") + line("M290 782 q10 9 20 0", "#1f3d2a", 4) + line("M300 726 q-4 -24 14 -34", "#3f8f4f", 6) + dot(318, 690, 9, "#66b35a"),
  () => words("round", [["苔むし王国", 300, 132, 94, "#1f5c37"], ["ものがたり", 300, 224, 70, "#fff"]], { edge: "#eaf7d8" }).replace('fill="#fff"', 'fill="#e7603f"') + words("round", [["A Tale of Moss", 300, 884, 32, "#fff"]], { edge: "#1f5c37" })],

  lastbus: [() => fade(["#07231f", "#0f4a44", "#1b6b5c"]) + many(7, (i) => { const y = 300 + i * 62, x = i % 2 ? 330 : -40; return path(`M${x} ${y} l150 -56 l150 56 l-150 56Z`, "#2f8f7a") + path(`M${x} ${y} l150 56 l0 40 l-150 -56Z`, "#17594e") + path(`M${x + 300} ${y} l-150 56 l0 40 l150 -56Z`, "#0d3f38") + many(4, (k) => box(x + 112 + k * 18, y + 30 - k * 10, 34, 7, "#8fe0c4", 1)); })
    + box(0, 640, 600, 260, "#07231f") + path("M190 900 L250 640 L350 640 L410 900Z", "#123a35") + many(4, (i) => path(`M${297 - i * 2} ${660 + i * 60} h${6 + i * 4} l3 34 h${-12 - i * 4}Z`, "#f3e36b"))
    + path("M230 760 L-60 900 L200 900Z M370 760 L660 900 L400 900Z", "#fff6b8", 'opacity=".45"')
    + box(180, 470, 240, 300, "#f3efe0", 26) + box(180, 640, 240, 60, "#e2503f") + box(200, 530, 200, 96, "#12302d", 10) + path("M210 534 L300 534 L250 622 L210 622Z", "#fff", 'opacity=".12"') + box(216, 486, 168, 34, "#12302d", 5) + `<text x="300" y="511" text-anchor="middle" font-family="dela" font-size="22" fill="#ffb52e">終点・迷宮</text>`
    + dot(216, 718, 20, "#fff9cf") + dot(384, 718, 20, "#fff9cf") + glow(216, 718, 80, "#fff9cf", 0.9) + glow(384, 718, 80, "#fff9cf", 0.9) + box(196, 764, 44, 26, "#0a1a18", 6) + box(360, 764, 44, 26, "#0a1a18", 6) + box(252, 726, 96, 20, "#cfc9b4", 3) + box(160, 540, 16, 40, "#12302d", 5) + box(424, 540, 16, 40, "#12302d", 5),
  () => words("dela", [["最終バスは", 300, 122, 76, "#f3efe0"], ["迷宮ゆき", 300, 226, 98, "#f3e36b"]], { edge: "#07231f" }) + words("dela", [["LAST BUS TO THE LABYRINTH", 300, 868, 27, "#fff"]], { edge: "#07231f" })],

  tofucat: [() => box(0, 0, 600, 900, "#f2c14e") + many(12, (i) => box(0, i * 80, 600, 40, "#efb83c")) + dot(300, 520, 250, "#fdf3dc")
    + box(120, 650, 360, 130, "#fffdf6", 12) + path("M120 662 Q120 650 132 650 L468 650 Q480 650 480 662 L480 690 L120 690Z", "#fff") + box(120, 752, 360, 28, "#e8dfca", 10) + box(70, 776, 460, 26, "#8a5a36", 6) + box(100, 802, 26, 98, "#6f4629") + box(474, 802, 26, 98, "#6f4629")
    + path("M210 652 Q196 520 250 470 L236 380 L286 420 L330 420 L380 380 L366 470 Q420 530 398 652Z", "#fff") + path("M236 380 L286 420 L262 462 L248 462Z", "#33261f") + path("M380 380 L330 420 L352 464 L367 462Z", "#e2873a") + path("M210 652 Q200 560 232 510 Q284 560 262 652Z", "#e2873a") + path("M398 652 Q408 590 386 536 Q340 570 352 652Z", "#33261f")
    + dot(284, 466, 6, "#33261f") + dot(334, 466, 6, "#33261f") + path("M302 482 h14 l-7 8Z", "#e07a86") + line("M309 490 q-9 12 -18 3 M309 490 q9 12 18 3", "#33261f", 3.5) + line("M262 480 l-40 -6 M262 490 l-38 8 M356 480 l40 -6 M356 490 l38 8", "#33261f", 2.5)
    + line("M396 640 Q470 644 474 596", "#fff", 26) + line("M474 600 Q474 570 462 552", "#33261f", 26) + line("M262 520 Q309 548 356 520", "#c4473d", 13) + dot(309, 542, 12, "#f2c14e")
    + path("M150 822 h120 v60 h-120Z", "#23507a") + many(3, (i) => box(152 + i * 40, 822, 36, 60, "#2f6699")),
  () => words("yuji", [["豆腐屋の三毛", 502, 44, 68, "#33261f"]], { down: true, apart: 2 }) + words("yuji", [["小春 うた子", 66, 80, 40, "#8a3b2a"]], { down: true, apart: 4 })],

  greenhouse: [() => fade(["#5e7f8c", "#8fb0b3", "#c3d6cf"]) + cloud(40, 330, 90, "#7c9aa3") + cloud(360, 300, 110, "#7c9aa3")
    + path("M90 820 L90 520 L300 380 L510 520 L510 820Z", "#e4f3ea", 'opacity=".9"') + glow(300, 640, 240, "#ffe9a3", 0.8)
    + many(26, () => { const x = roll(120, 480), y = roll(740, 815), h = roll(70, 210), c = ["#2f7d5b", "#4ea06c", "#1f5f4c"][Math.floor(roll(0, 3))]; return line(`M${x} ${y} q${roll(-20, 20)} ${-h / 2} 0 ${-h}`, c, 5) + many(4, (k) => `<ellipse cx="${x + (k % 2 ? 15 : -15)}" cy="${y - h * (0.35 + k * 0.18)}" rx="19" ry="8" fill="${c}" transform="rotate(${k % 2 ? -28 : 28} ${x} ${y - h * (0.35 + k * 0.18)})"/>`); })
    + many(9, () => dot(roll(130, 470), roll(560, 740), roll(9, 15), ["#f2789f", "#f9c74f", "#fff"][Math.floor(roll(0, 3))]))
    + line("M90 820 L90 520 L300 380 L510 520 L510 820 M90 520 L510 520 M195 450 L195 820 M300 380 L300 820 M405 450 L405 820 M90 670 L510 670", "#2d4a50", 7) + box(60, 812, 480, 26, "#6b5648", 4) + path("M-10 836 L610 836 L610 900 L-10 900Z", "#3f5a52")
    + many(130, () => { const x = roll(-20, 620), y = roll(-20, 880); return line(`M${x} ${y} l-7 ${roll(18, 36)}`, "#f2fbff", 2, `opacity="${roll(0.25, 0.7).toFixed(2)}"`); })
    + many(9, () => `<ellipse cx="${roll(20, 580)}" cy="${roll(850, 892)}" rx="${roll(14, 30)}" ry="5" fill="none" stroke="#c3d6cf" stroke-width="2.5"/>`),
  () => words("kaisei", [["雨やどりの", 300, 130, 82, "#fff"], ["温室", 300, 244, 112, "#fff"]], { edge: "#35555f" }) + words("kaisei", [["水無瀬 しずく", 300, 312, 32, "#fff"]], { edge: "#35555f" })],

  clock: [() => box(0, 0, 600, 900, "#5c1f35") + many(9, (i) => box(i * 70, 0, 4, 900, "#6d2942")) + glow(300, 540, 380, "#f59b7c", 0.7)
    + many(5, (i) => { const [x, y, r, c] = [[96, 350, 60, "#c98b3b"], [520, 390, 78, "#a86f2b"], [90, 780, 86, "#a86f2b"], [520, 790, 62, "#c98b3b"], [560, 580, 40, "#e3b25c"]][i]; return many(12, (k) => box(x - 8, y - r - 12, 16, 24, c, 3).replace("/>", ` transform="rotate(${k * 30} ${x} ${y})"/>`)) + dot(x, y, r, c) + dot(x, y, r * 0.55, "#5c1f35") + dot(x, y, r * 0.2, c); })
    + dot(300, 560, 196, "#e3b25c") + dot(300, 560, 176, "#fff4dd") + many(12, (i) => box(296, 402, 8, i % 3 ? 16 : 30, "#5c1f35", 3).replace("/>", ` transform="rotate(${i * 30} 300 560)"/>`))
    + line("M300 560 L236 644", "#5c1f35", 13) + line("M300 560 L352 428", "#5c1f35", 8) + line("M300 560 L300 700", "#c4473d", 3.5) + dot(300, 560, 13, "#c4473d")
    + path("M190 726 Q250 690 300 714 Q350 690 410 726 L410 770 Q350 740 300 762 Q250 740 190 770Z", "#fff") + line("M300 714 L300 762", "#c9b9a0", 4) + many(3, (i) => line(`M212 ${734 + i * 9} q40 -16 74 -4 M314 ${730 + i * 9} q40 -12 74 4`, "#c9b9a0", 2.5)),
  () => words("yuji", [["日暮堂の", 300, 124, 82, "#ffd9b0"], ["止まり時計", 300, 226, 86, "#fff4dd"]]) + words("yuji", [["朝倉 小夜", 300, 294, 32, "#f5b48c"], ["第三巻", 300, 868, 32, "#ffd9b0"]], { apart: 6 })],
};

/** The covers of the demo with real titles have no words, and nobody who is in those. */
const PLAIN = { island: "lighthouse", sky: "thaw", camp: "moss", journey: "foxpost", book: "clock" };

const b = await browser();
const draw = async (body) => {
  await b.cdp("Page.navigate", { url: "about:blank" });
  await wait(100);
  await b.js(`(async () => {
    document.documentElement.innerHTML = ${JSON.stringify(`<head><style>${faces}body{margin:0}svg{display:block}</style></head><body><svg xmlns="http://www.w3.org/2000/svg" width="600" height="900" viewBox="0 0 600 900">${body}</svg></body>`)};
    await Promise.all(${JSON.stringify(Object.keys(FACES))}.map((face) => document.fonts.load("40px " + face, "あ漢A")));
  })()`);
  await wait(150);
};
const shoot = async (file, scale = 1) => {
  const { data } = await b.cdp("Page.captureScreenshot", { format: "jpeg", quality: 86, clip: { x: 0, y: 0, width: 600, height: 900, scale } });
  writeFileSync(file, Buffer.from(data, "base64"));
  return data;
};
await b.cdp("Emulation.setDeviceMetricsOverride", { width: 600, height: 900, deviceScaleFactor: 1, mobile: false });
const all = [];
for (const [name, [scene, title]] of Object.entries(COVERS)) {
  seed = name.length * 7919 + name.charCodeAt(0);
  await draw(scene() + title());
  all.push(await shoot(`${examples}story/covers/${name}.jpg`));
}
for (const [name, from] of Object.entries(PLAIN)) {
  seed = from.length * 7919 + from.charCodeAt(0);
  await draw(COVERS[from][0]());
  await shoot(`${examples}covers/${name}.jpg`, 2 / 3);
}
const sheet = process.argv.indexOf("--sheet");
if (sheet > 0) {
  await b.cdp("Emulation.setDeviceMetricsOverride", { width: 1800, height: 1350, deviceScaleFactor: 1, mobile: false });
  await b.js(`document.body.innerHTML = ${JSON.stringify(all.map((data) => `<img style="width:300px;height:450px;float:left" src="data:image/jpeg;base64,${data}">`).join(""))}`);
  await wait(500);
  const { data } = await b.cdp("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 1800, height: 900, scale: 1 } });
  writeFileSync(process.argv[sheet + 1], Buffer.from(data, "base64"));
}
console.log(`${all.length} covers in examples/story/covers, ${Object.keys(PLAIN).length} in examples/covers`);
process.exit(0);
