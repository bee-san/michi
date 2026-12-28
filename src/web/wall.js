// What stands next to the page of a title: its cover, or without one its name as
// a poster.

import { h } from "./kit.js";
import { inJapanese } from "./parts.js";

// The title is a heading on the page as well, so here it is only a picture.
// Japanese stands upright, as on the back of a book.
const poster = (title) => {
  const { lang } = inJapanese(title);
  const size = title.length > 24 ? "long" : title.length > 9 ? "mid" : "";
  return h("div", { class: `wall made ${lang ? "upright" : ""}`, "aria-hidden": "true" }, h("p", { class: size, lang }, title));
};

const cover = ({ title, cover: { large, width, height } }) =>
  h("div", { class: "wall", "data-shape": (width / height).toFixed(3) },
    h("img", { src: large, width, height, alt: `Cover of ${title}`, fetchpriority: "high", decoding: "async",
      onerror: (event) => event.target.parentElement.replaceWith(poster(title)) }));

export const wall = (title) => (title.cover ? cover(title) : poster(title.title));

/** Its place, before anything is known. */
export const emptyWall = () => h("div", { class: "wall" });
