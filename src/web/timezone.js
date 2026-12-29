// The time zone in Settings: its field, and the dialog that finds one by city
// or country. Which zones there are is in zones.js.

import { change, h, icon, now, soon } from "./kit.js";
import { field, open } from "./dialogs.js";
import { COUNTRIES, OLD_NAMES } from "./zones.js";

/** So many are in the list when it opens. */
const FIRST_ROWS = 30;
/** Where people live or fly to that gives its name to no time zone. */
const CITIES = {
  "Africa/Cairo": "Alexandria", "Africa/Casablanca": "Marrakesh, Rabat", "Africa/Johannesburg": "Cape Town, Durban, Pretoria", "Africa/Lagos": "Abuja",
  "America/Chicago": "Austin, Dallas, Houston, Memphis, Milwaukee, Minneapolis, Nashville, New Orleans, San Antonio", "America/Denver": "Albuquerque, Colorado Springs, Salt Lake City",
  "America/Edmonton": "Calgary", "America/Los_Angeles": "Las Vegas, Oakland, Portland, Sacramento, San Diego, San Francisco, San Jose, Seattle", "America/Mexico_City": "Guadalajara, Puebla",
  "America/New_York": "Atlanta, Baltimore, Boston, Charlotte, Cleveland, Miami, Orlando, Philadelphia, Pittsburgh, Tampa, Washington", "America/Phoenix": "Tucson",
  "America/Sao_Paulo": "Belo Horizonte, Brasilia, Curitiba, Porto Alegre, Rio de Janeiro", "America/Toronto": "Montreal, Ottawa, Quebec", "America/Vancouver": "Victoria, Whistler",
  "Asia/Almaty": "Astana", "Asia/Dubai": "Abu Dhabi", "Asia/Ho_Chi_Minh": "Da Nang, Hanoi, Saigon", "Asia/Jerusalem": "Haifa, Tel Aviv", "Asia/Karachi": "Islamabad, Lahore",
  "Asia/Kolkata": "Ahmedabad, Bangalore, Bengaluru, Chennai, Delhi, Goa, Hyderabad, Mumbai, New Delhi, Pune", "Asia/Bangkok": "Chiang Mai, Phuket", "Asia/Kuala_Lumpur": "Penang",
  "Asia/Makassar": "Bali, Denpasar", "Asia/Manila": "Cebu, Quezon City", "Asia/Riyadh": "Jeddah, Mecca", "Asia/Seoul": "Busan, Daegu, Incheon, Jeju",
  "Asia/Shanghai": "Beijing, Chengdu, Chongqing, Guangzhou, Hangzhou, Nanjing, Shenzhen, Tianjin, Wuhan, Xi’an", "Asia/Taipei": "Kaohsiung, Taichung, Tainan",
  "Asia/Tokyo": "Fukuoka, Hakodate, Hiroshima, Kagoshima, Kamakura, Kanazawa, Kobe, Kumamoto, Kyoto, Matsuyama, Nagasaki, Nagoya, Naha, Nara, Narita, Nikko, Okayama, Okinawa, Osaka, Sapporo, Sendai, Yokohama",
  "Australia/Brisbane": "Cairns, Gold Coast", "Australia/Sydney": "Canberra, Newcastle", "Europe/Amsterdam": "Eindhoven, Rotterdam, The Hague, Utrecht", "Europe/Athens": "Crete, Thessaloniki",
  "Europe/Berlin": "Bonn, Cologne, Dresden, Dusseldorf, Frankfurt, Hamburg, Leipzig, Munich, Nuremberg, Stuttgart", "Europe/Brussels": "Antwerp, Bruges, Ghent", "Europe/Dublin": "Cork, Galway",
  "Europe/Istanbul": "Ankara, Antalya, Izmir", "Europe/Kyiv": "Kharkiv, Lviv, Odesa", "Europe/Lisbon": "Faro, Porto",
  "Europe/London": "Aberdeen, Belfast, Birmingham, Brighton, Bristol, Cambridge, Cardiff, Edinburgh, Glasgow, Leeds, Liverpool, Manchester, Newcastle, Nottingham, Oxford, Sheffield, York",
  "Europe/Madrid": "Barcelona, Bilbao, Granada, Malaga, Seville, Valencia", "Europe/Moscow": "Saint Petersburg", "Europe/Oslo": "Bergen, Trondheim, Tromso", "Europe/Paris": "Bordeaux, Lille, Lyon, Marseille, Nice, Strasbourg, Toulouse",
  "Europe/Prague": "Brno", "Europe/Rome": "Bologna, Florence, Milan, Naples, Turin, Venice, Verona", "Europe/Stockholm": "Gothenburg, Malmo", "Europe/Vienna": "Graz, Innsbruck, Salzburg", "Europe/Warsaw": "Gdansk, Krakow, Wroclaw",
  "Europe/Zurich": "Basel, Bern, Geneva, Lausanne, Lucerne", "Pacific/Auckland": "Christchurch, Queenstown, Wellington", "Pacific/Honolulu": "Hawaii, Maui",
};
const ALSO_CALLED = { AE: "UAE", CD: "Democratic Republic of the Congo", GB: "UK, Britain, England, Scotland, Wales, Northern Ireland", NL: "Holland", US: "USA, America", CZ: "Czech Republic", TR: "Turkey" };
/** Shorter or plainer than what a browser calls them. */
const SHORT = { CD: "DR Congo", CG: "Republic of the Congo", HK: "Hong Kong", MO: "Macao" };
const SPELLED = { "Antarctica/DumontDUrville": "Dumont d’Urville" };
const UTC = "UTC";

const current = new Map(Object.entries(OLD_NAMES).flatMap(([zone, names]) => names.split(" ").map((name) => [name, zone])));
for (const name of ["Etc/UTC", "Etc/GMT", "Etc/UCT", "Etc/Zulu", "GMT", "UCT", "Zulu"]) current.set(name, UTC);
/** The name a time zone has now. Browsers still use some of the old ones. */
const today = (zone) => current.get(zone) ?? zone;

/** “Tokyo” for “Asia/Tokyo”. */
export const place = (zone) => SPELLED[today(zone)] ?? today(zone).split("/").at(-1).replaceAll("_", " ");

/** For comparing: without accents, capitals and signs. */
const plain = (text) => text.normalize("NFD").replace(/\p{M}|[’'.]/gu, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
const list = (text) => text?.split(", ") ?? [];

/** Every time zone by the name of its place. Made once it is needed. */
let known;
function places() {
  if (known) return known;
  const names = new Intl.DisplayNames("en-GB", { type: "region" });
  known = Object.entries(COUNTRIES).flatMap(([code, zones]) => {
    const country = SHORT[code] ?? names.of(code);
    return zones.split(" ").map((zone) => {
      // Between the two there is a state, or once more the country.
      const state = zone.split("/").slice(1, -1).join("").replace("_", " ");
      const old = (OLD_NAMES[zone] ?? "").split(" ").filter((name) => /^[^-]+\/[^-]+$/.test(name)).map((name) => name.split("/").at(-1).replaceAll("_", " "));
      const name = place(zone);
      return { zone, name, where: state && state !== country ? `${state}, ${country}` : country === name ? "" : country, country: [country, ...list(ALSO_CALLED[code])], others: [...list(CITIES[zone]), ...old] };
    });
  });
  known.push({ zone: UTC, name: UTC, where: "Coordinated Universal Time", country: ["GMT"], others: [] });
  return known.sort((a, b) => a.name.localeCompare(b.name, "en"));
}
const find = (zone) => places().find((one) => one.zone === today(zone)) ?? { zone, name: place(zone), where: "", country: [], others: [] };

/** The places that fit what was typed, the best first. Each word has to begin
 * a word of the city, the country, or another city with the same time. */
function search(typed) {
  const wanted = plain(typed);
  const fits = (text) => ` ${plain(text)}`.includes(` ${wanted}`);
  const found = [];
  for (const one of places()) {
    const other = one.others.find(fits);
    const country = one.country.some((name) => plain(name) === wanted);
    const rank = plain(one.name).startsWith(wanted) ? 0 : country ? 1 : fits(one.name) ? 2 : other ? 3 : one.country.some(fits) ? 4 : fits(one.where) ? 5 : null;
    if (rank !== null) found.push({ ...one, rank, note: rank === 3 && other });
    else {
      const all = ` ${plain([one.name, one.where, ...one.country, ...one.others].join(" "))}`;
      if (wanted.split(" ").every((word) => all.includes(` ${word}`))) found.push({ ...one, rank: 6, note: one.others.find((name) => wanted.startsWith(plain(name))) });
    }
  }
  return found.sort((a, b) => a.rank - b.rank);
}

/** The clock there, and how many minutes it is ahead of UTC. Nothing for a
 * place that this browser doesn't know yet. */
function clockIn(zone) {
  try {
    const format = new Intl.DateTimeFormat("en-GB", { timeZone: zone, weekday: "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23", timeZoneName: "longOffset" });
    const { weekday, hour, minute, timeZoneName } = Object.fromEntries(format.formatToParts(now()).map(({ type, value }) => [type, value]));
    const [, sign, hours, minutes] = timeZoneName.match(/([+-])(\d+):(\d+)/) ?? [null, "+", 0, 0];
    return { weekday, time: `${hour}:${minute}`, ahead: (sign === "-" ? -1 : 1) * (hours * 60 + Number(minutes)) };
  } catch {
    return null;
  }
}

/** What moving does to the days. */
function effect(from, to) {
  const [here, there] = [clockIn(from), clockIn(to)];
  if (!here || !there) return "Today can get shorter or longer. Earlier days stay as they are.";
  if (here.ahead === there.ahead) return "Today and earlier days stay as they are.";
  return `Today gets ${there.ahead > here.ahead ? "shorter" : "longer"}. Earlier days stay as they are.`;
}

const use = (zone) => `Use ${place(zone)} From Now`;
const move = async (zone, reload) => {
  await change("PATCH", "/settings", { time_zone: today(zone) });
  await reload();
};

/** Asks before days start by the clock of a place. */
export const askToMove = (from, to, reload) => open({
  title: "Change Time Zone",
  confirm: use(to),
  fields: h("p", {}, effect(from, to)),
  send: () => move(to, reload),
});

/** The field in Settings. It looks like a list, and opens one with a search. */
export function zoneField(zone, reload) {
  const { name, where } = find(zone);
  return h("div", { class: "field" },
    h("label", { for: "time-zone", id: "time-zone-label" }, "Time zone"),
    h("button", { type: "button", class: "pick", id: "time-zone", "aria-haspopup": "dialog", "aria-labelledby": "time-zone-label time-zone", "aria-describedby": "time-zone-hint", onclick: () => chooseZone(zone, reload) },
      h("span", {}, where ? `${name}, ${where}` : name), icon("right", 18)),
    h("p", { class: "sub", id: "time-zone-hint" }, "A change applies from then on."));
}

function chooseZone(from, reload) {
  const device = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const here = clockIn(from);
  const notes = (zone) => [zone === today(from) && "In use", device && zone === today(device) && "This device"];
  /** What can be chosen now, in the order it is shown, and which one is. */
  let rows = [];
  let chosen = null;

  const says = h("p", { class: "sub", id: "zone-effect", role: "status" });
  const none = h("p", { class: "sub none", role: "status", hidden: true });
  const box = h("div", { class: "places", id: "places", role: "listbox", tabindex: 0, "aria-label": "Time zones", onkeydown: (event) => keys(event) });
  const typed = h("input", {
    id: "place", type: "search", autocomplete: "off", spellcheck: "false", role: "combobox", "aria-expanded": "true", "aria-controls": "places", "aria-autocomplete": "list",
    oninput: () => draw(), onkeydown: (event) => keys(event),
  });
  // A clock takes a moment to make, and there are hundreds: one that is out of
  // sight waits until it is near.
  const clocks = new Map();
  const near = new IntersectionObserver((seen) => {
    for (const { isIntersecting, target } of seen) {
      if (!isIntersecting) continue;
      near.unobserve(target);
      const { zone } = rows[Number(target.id.slice("place-".length))] ?? {};
      if (!zone || !target.isConnected) continue;
      if (!clocks.has(zone)) clocks.set(zone, clockIn(zone));
      const clock = clocks.get(zone);
      if (clock) target.lastChild.textContent = clock.weekday === here?.weekday ? clock.time : `${clock.weekday} ${clock.time}`;
    }
  }, { root: box, rootMargin: "200px" });
  // A finger would get the keyboard over the list before it has seen it.
  (matchMedia("(pointer: coarse)").matches ? box : typed).setAttribute("autofocus", "");

  const row = (one) => {
    const at = rows.push(one) - 1;
    // A dot stays with the word after it.
    const about = [one.where, ...[one.note, ...notes(one.zone)].filter(Boolean).map((note) => note.replaceAll(" ", "\u00a0"))].filter(Boolean).join(" ·\u00a0");
    const element = h("div", { class: "place", role: "option", id: `place-${at}`, "aria-selected": "false", onclick: () => {
      choose(at);
      box.focus({ preventScroll: true });
    } },
    h("span", { class: "what" }, h("b", {}, one.name), about && h("span", { class: "sub" }, about)),
    h("span", { class: "sub clock" }));
    near.observe(element);
    return element;
  };
  const group = (id, name, some) => h("div", { role: "group", "aria-labelledby": id }, h("p", { class: "head", id }, name), some.map(row));
  /** Makes the rows that aren't there yet. The first ones are enough to open with. */
  let fill = () => {};

  function choose(at) {
    document.getElementById(`place-${chosen}`)?.setAttribute("aria-selected", "false");
    chosen = at;
    const element = document.getElementById(`place-${at}`);
    element?.setAttribute("aria-selected", "true");
    element?.scrollIntoView({ block: "nearest" });
    for (const control of [typed, box]) {
      if (element) control.setAttribute("aria-activedescendant", element.id);
      else control.removeAttribute("aria-activedescendant");
    }
    const zone = rows[at]?.zone;
    const same = zone === today(from);
    says.textContent = !zone ? "" : same ? `Your days are on ${place(zone)} time.` : effect(from, zone);
    dialog.offer(zone ? use(zone) : "Use Time Zone", Boolean(zone) && !same);
  }

  function draw() {
    const before = rows[chosen]?.zone;
    rows = [];
    fill = () => {};
    near.disconnect();
    const text = typed.value.trim();
    if (plain(text)) {
      box.replaceChildren(...search(text).map(row));
    } else {
      const first = [...new Set([from, device, "Asia/Tokyo"].filter(Boolean).map(today))].map(find);
      const all = places();
      // Their numbers go on from one group to the next.
      const suggested = group("places-first", "Suggested", first);
      const list = group("places-all", "All Time Zones", all.slice(0, FIRST_ROWS));
      box.replaceChildren(suggested, list);
      const mine = (fill = () => {
        fill = () => {};
        list.append(...all.slice(FIRST_ROWS).map(row));
      });
      // Not if they type meanwhile.
      soon(() => fill === mine && box.isConnected && fill());
    }
    box.scrollTop = 0;
    box.hidden = !rows.length;
    none.hidden = rows.length > 0;
    none.textContent = rows.length ? "" : `Nothing fits “${text}”. Try the country, or a larger city nearby.`;
    if (before && !rows.some((one) => one.zone === before)) fill();
    const at = rows.findIndex((one) => one.zone === before);
    choose(at < 0 ? null : at);
  }

  function keys(event) {
    if (event.key.length > 1) fill();
    const last = rows.length - 1;
    const steps = { ArrowDown: () => (chosen === null ? 0 : Math.min(chosen + 1, last)), ArrowUp: () => (chosen === null ? last : Math.max(chosen - 1, 0)) };
    // In the field, these two move between the letters.
    if (event.currentTarget === box) Object.assign(steps, { Home: () => 0, End: () => last });
    if (event.isComposing || last < 0) return;
    if (steps[event.key]) choose(steps[event.key]());
    // The first Enter chooses and shows what that does, the second one does it.
    else if (event.key === "Enter" && chosen === null) choose(0);
    else if (event.key === "Enter" && event.currentTarget === box) event.currentTarget.closest("form").requestSubmit();
    else return;
    event.preventDefault();
  }

  const dialog = open({
    title: "Choose Time Zone",
    confirm: "Use Time Zone",
    fields: [field("City or country", typed), h("div", { class: "found" }, box, none), says],
    send: () => move(rows[chosen].zone, reload),
  });
  chosen = 0;
  rows = [find(from)];
  draw();
}
