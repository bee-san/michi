// What bench.mjs times: every page, every button, every call and every tool. `of` names the
// places in the code, the way bench-code.mjs finds them. One that is in none of these lists
// and not in LEFT_OUT stops the benchmark.

/* ---------- Pages ---------- */

/** `path` can use what is in the log. `from` and `link` are the page before it and what leads
 * from there to it. Without a link, only its address does. Wrapped goes out of the address when it is
 * closed, so there is no way back to it. */
export const PAGES = [
  { name: "Today", of: ["/"], path: () => "/", from: "/history", link: "nav a[href='/']" },
  { name: "Shelf", of: ["/shelf"], path: () => "/shelf", from: "/", link: "nav a[href='/shelf']" },
  { name: "A title", path: (log) => `/shelf?title=${log.title}`, from: "/shelf", link: (log) => `#book-${log.title}` },
  { name: "Goals", of: ["/goals"], path: () => "/goals", from: "/", link: "nav a[href='/goals']" },
  { name: "Achievements", of: ["/achievements"], path: () => "/achievements", from: "/goals", link: "#all-achievements" },
  { name: "Wrapped, a year", path: (log) => `/goals?wrapped=${log.today.slice(0, 4)}`, done: "document.querySelector('dialog.wrapped .art svg')", back: false },
  { name: "History", of: ["/history"], path: () => "/history", from: "/", link: "nav a[href='/history']" },
  { name: "Charts, a month", of: ["/charts", "show=study", "range=month"], path: () => "/charts", from: "/", link: "nav a[href='/charts']" },
  { name: "Charts, a day", of: ["range=day"], path: (log) => `/charts?range=day&day=${log.day}` },
  { name: "Charts, a week", of: ["range=week"], path: () => "/charts?range=week" },
  { name: "Charts, a year", of: ["range=year"], path: () => "/charts?range=year" },
  { name: "Charts, all", of: ["range=all"], path: () => "/charts?range=all" },
  { name: "Charts, Anki, a month", of: ["show=anki"], path: () => "/charts?show=anki" },
  { name: "Charts, Anki, all", path: () => "/charts?show=anki&range=all" },
  { name: "Charts, Words, a month", of: ["show=words"], path: () => "/charts?show=words" },
  { name: "Charts, Words, all", path: () => "/charts?show=words&range=all" },
  { name: "Charts, Kanji", of: ["show=kanji"], path: () => "/charts?show=kanji" },
  { name: "Settings", of: ["/settings"], path: () => "/settings", from: "/", link: { pc: "nav a[href='/settings']", phone: "#to-settings" } },
  { name: "No such page", path: () => "/nothing-here" },
];

/* ---------- Buttons and everything else to press ---------- */

const OPEN = "document.querySelector('dialog[open]')";
const SHUT = "!document.querySelector('dialog[open]')";
const NOTE = "document.querySelector('#note .note:not(.waits)')";
/** One that isn't chosen yet, of a row of choices. */
const another = (name) => `label:has(input[name='${name}']:not(:checked))`;
const pick = (name, value) => `label:has(#${name}-${value})`;
const has = (text) => `location.search.includes('${text}')`;

const titled = (log) => `/shelf?title=${log.title}`;
const day = (log) => `/history?day=${log.day}`;
const month = (log) => `/charts?range=month&day=${log.day}`;
const always = (path) => () => path;

/** Presses that only show something. `at` is the page, `before` what is pressed first, `press`
 * what is timed, `done` when it is there, `leads` that it leads to another page. */
const SHOWS = [
  // The frame
  { name: "Michi, the name at the top", of: ["index.html: a brand"], at: always("/shelf"), press: "a.brand", leads: true },
  { name: "Settings on a phone", of: ["index.html: a icbtn"], at: always("/"), press: "#to-settings", leads: true, only: "phone" },
  { name: "Start Timer", of: ["app: iconButton Start timer", "app: button Start Timer"], at: always("/"), press: "#timer", done: OPEN },
  { name: "Add Time", of: ["app: button Add Time"], at: always("/"), press: "#add", done: OPEN },

  // Dialogs
  { name: "Add Time: Cancel", of: ["dialogs: button btn"], at: always("/"), before: ["#add"], press: "dialog .ends .btn:first-child", done: SHUT },
  { name: "Add Time: 45 min", of: ["dialogs: button btn (2)"], at: always("/"), before: ["#add"], press: ".presets .btn:nth-child(3)" },
  { name: "Add Time: another activity", of: ["dialogs: select activity"], at: always("/"), before: ["#add"], press: { next: "#activity" } },
  { name: "Add Time: a letter of the title", of: ["dialogs: input title"], at: always("/"), before: ["#add"], press: { type: "a", on: "#title" } },
  { name: "Add Time: a digit of the minutes", of: ["dialogs: number minutes", "dialogs: input id"], at: always("/"), before: ["#add"], press: { type: "5", on: "#minutes" } },
  { name: "Add Time: More Options", of: ["dialogs: summary More Options"], at: always("/"), before: ["#add"], press: "dialog summary" },
  { name: "Add Time: a digit of the start", of: ["dialogs: input start"], at: day, before: ["#add-here"], press: { type: "2", on: "#start" } },
  { name: "Add Time: a digit of the characters", of: ["dialogs: number characters"], at: day, before: ["#add-here"], press: { type: "5", on: "#characters" } },
  { name: "Edit an entry", of: ["parts: iconButton `Edit ${name}`"], at: day, press: "[id^='edit-']", done: OPEN },
  { name: "Edit an entry: a digit of the start", of: ["dialogs: input start (2)"], at: day, before: ["[id^='edit-']"], press: { type: "2", on: "#start" } },
  { name: "Edit an entry: a digit of the minutes", of: ["dialogs: number minutes (2)"], at: day, before: ["[id^='edit-']"], press: { type: "1", on: "#minutes" } },
  { name: "Edit an entry: a digit of the characters", of: ["dialogs: number characters (2)"], at: day, before: ["[id^='edit-']"], press: { type: "1", on: "#characters" } },

  // Today
  { name: "Today: next title", of: ["now: arrow Next title"], at: always("/"), press: "#title-after", may: "this log has one title for today" },
  { name: "Today: previous title", of: ["now: arrow Previous title"], at: always("/"), press: "#title-before", may: "this log has one title for today" },
  { name: "Today: the name of the title", of: ["now: a now-title"], at: always("/"), press: "#now-title", leads: true },
  { name: "Today: Description and Sources", of: ["now: summary more-now-head"], at: always("/"), press: "#more-now-head", only: "phone" },
  { name: "Today: Read More", of: ["covers: button Read More"], at: always("/"), before: [{ unfold: "#more-now" }], press: "#description-more" },
  { name: "Today: point at a square", of: ["squares: slider id"], at: always("/"), press: { point: "#days" } },
  { name: "Today: previous day of the squares", of: ["squares: arrow before"], at: always("/"), press: "#day-before" },
  { name: "Today: next day of the squares", of: ["squares: arrow after"], at: always("/"), before: ["#day-before"], press: "#day-after" },
  { name: "Today: Open Day", of: ["squares: a ids.open"], at: always("/"), press: "#open-day", leads: true },
  { name: "Today: earlier months", of: ["year: arrow Earlier months"], at: always("/"), press: "#earlier", done: has("until=") },
  { name: "Today: later months", of: ["year: arrow Later months"], at: (log) => `/?until=${log.day.slice(0, 4) - 1}-12-31`, press: "#later" },
  { name: "Today: Close the note about milestones", of: ["parts: iconButton `Close new ${more.toLowerCase()}`"], at: always("/"), press: "#earned-close, #news-close", fresh: true, may: "nothing new was reached in this log" },
  { name: "Today: the new achievements", of: ["parts: a see-achievements"], at: always("/"), press: "#see-achievements", leads: true, fresh: true, may: "nothing new was earned in this log" },

  // Shelf
  { name: "Shelf: a cover", of: ["shelf: a `book-${title.id}`"], at: always("/shelf"), press: "a.book", leads: true },
  { name: "Shelf: a title without a cover of its own", of: ["shelf: a `book-${title.id}` (2)"], at: always("/shelf"), press: "a.other", leads: true, may: "every title of this log is a work of its own" },
  { name: "Shelf: a letter of the search", of: ["shelf: input shelf-search"], at: always("/shelf"), before: [{ unfold: "#finder" }], press: { type: "a", on: "#shelf-search" }, done: "document.querySelector('#shelf-search').value === 'a'" },
  { name: "Shelf: clear the search", of: ["shelf: input shelf-search"], at: always("/shelf"), before: [{ unfold: "#finder" }, { type: "a", on: "#shelf-search" }], press: { key: "Backspace", on: "#shelf-search" } },
  { name: "Shelf: another type", of: ["shelf: select `shelf-${name}`"], at: always("/shelf"), before: [{ unfold: "#finder" }], press: { next: "#shelf-type" }, done: has("type=") },
  { name: "Shelf: another order", of: ["shelf: select `shelf-${name}`"], at: always("/shelf"), before: [{ unfold: "#finder" }], press: { next: "#shelf-sort" }, done: has("sort=") },
  { name: "Shelf: Finished", of: ["shelf: choices status"], at: always("/shelf"), press: pick("status", "finished"), done: has("status=finished") },
  { name: "Shelf: Search, Type, and Order", of: ["shelf: summary finder-head"], at: always("/shelf"), press: "#finder-head", only: "phone" },
  { name: "Empty shelf: Add First Title", of: ["shelf: button Add First Title"], at: always("/shelf"), press: "#first-title", done: OPEN, empty: true },
  { name: "Empty shelf: Open Settings", of: ["shelf: a to-files"], at: always("/shelf"), press: "#to-files", leads: true, empty: true },

  // A title
  { name: "Title: All Titles", of: ["titles: a all-titles"], at: titled, press: "#all-titles", leads: true },
  { name: "Title: Set Status", of: ["titles: button Set Status"], at: titled, press: "#set-status", done: OPEN },
  { name: "Title: Set Status, another one", of: ["dialogs: select status"], at: titled, before: ["#set-status"], press: { next: "#status" } },
  { name: "Title: Set Status, a digit of the day", of: ["dialogs: input status-day"], at: titled, before: ["#set-status"], press: { type: "1", on: "#status-day" } },
  { name: "Title: Set Finish Date", of: ["titles: button Set Finish Date"], at: titled, press: "#set-finish", done: OPEN },
  { name: "Title: Set Length", of: ["titles: button Set Length"], at: titled, press: "#set-length", done: OPEN },
  { name: "Title: Set Length, a digit", of: ["dialogs: number length"], at: titled, before: ["#set-length"], press: { type: "5", on: "#length" } },
  { name: "Title: point at a sitting", of: ["road: slider sittings"], at: titled, press: { point: "#sittings .mile" } },
  { name: "Title: previous sitting", of: ["road: arrow Previous sitting"], at: titled, press: "#sitting-before" },
  { name: "Title: next sitting", of: ["road: arrow Next sitting"], at: titled, before: ["#sitting-before"], press: "#sitting-after" },
  { name: "Title: the road as a table", of: ["road: button asTable ? \"Show Road\" : \"Show Table\""], at: titled, press: "#road-flip" },
  { name: "Title: Read More", of: ["covers: button Read More"], at: titled, press: "#description-more", may: "the title that is timed has no long description in this log" },
  { name: "Title: Choose Cover", of: ["covers: button Choose Cover"], at: titled, press: "#choose-cover", done: OPEN },
  { name: "Title: Choose Cover, a letter of the search", of: ["covers: input cover-search"], at: titled, before: ["#choose-cover"], press: { type: "a", on: "#cover-search" } },
  { name: "Title: Choose Cover, another site", of: ["covers: select cover-site"], at: titled, before: ["#choose-cover"], press: { next: "#cover-site" } },
  { name: "Title: Choose Cover, Search", of: ["dialogs: button dialog-ok"], at: titled, before: ["#choose-cover"], press: "#dialog-ok", done: "!['', 'Searching…'].includes(document.querySelector('#found-tally').textContent)", fresh: true },
  { name: "Title: Fix Facts", of: ["covers: button Fix Facts"], at: titled, press: "#fix-facts", done: OPEN },
  { name: "Title: Fix Facts, a letter of the author", of: ["covers: tag name === \"description\" ? \"textarea\" : \"input\" `fact-${name}`"], at: titled, before: ["#fix-facts"], press: { type: "a", on: "#fact-author" } },
  { name: "Title: zoom in by dragging", of: ["chart: slider `${id}-plot`"], at: titled, press: { drag: "#title-time-plot" }, done: has("from=") },
  { name: "Title: Zoom Out", of: ["titles: button Zoom Out"], at: (log) => `${titled(log)}&from=${log.week}&to=${log.today}`, press: "#zoom-out" },
  { name: "Title: more sessions", of: ["titles: button Show More"], at: titled, press: "#more-sessions", done: has("sessions=") },
  { name: "Title: Names", of: ["titles: summary others.length ? `Names (${num(title.names.length)})` : \"Names\""], at: titled, press: "#names > summary" },
  { name: "Title: Join", of: ["titles: button Join"], at: titled, before: [{ unfold: "#names" }], press: "#join", done: OPEN },
  { name: "Title: Join, another title", of: ["dialogs: select other"], at: titled, before: [{ unfold: "#names" }, "#join"], press: { next: "#other" } },

  // Goals
  { name: "Goals: See All Achievements", of: ["achievements: a all-achievements"], at: always("/goals"), press: "#all-achievements", leads: true },
  { name: "Goals: Edit", of: ["goals: button Edit"], at: always("/goals"), press: "[id^='goal-daily_minutes']", done: OPEN },
  { name: "Goals: Edit, a digit of the hours", of: ["dialogs: number hours"], at: always("/goals"), before: ["[id^='goal-daily_minutes']"], press: { type: "1", on: "#hours" } },
  { name: "Goals: Edit, a digit of the minutes", of: ["dialogs: number minutes (3)"], at: always("/goals"), before: ["[id^='goal-daily_minutes']"], press: { type: "1", on: "#minutes" } },
  { name: "Goals: Add Goal", of: ["goals: button Add Goal"], at: always("/goals"), press: "#add-goal", done: OPEN },
  { name: "Goals: Add Goal, another kind", of: ["dialogs: select goal-kind"], at: always("/goals"), before: ["#add-goal"], press: { next: "#goal-kind" } },
  { name: "Goals: Add Goal, for another activity", of: ["dialogs: select goal-activity"], at: always("/goals"), before: ["#add-goal"], press: { next: "#goal-activity" } },
  { name: "Goals: Add Goal, a digit of the cards", of: ["dialogs: number target"], at: always("/goals"), before: ["#add-goal", { set: "#goal-kind", to: "daily_cards" }], press: { type: "1", on: "#target" } },
  { name: "Goals: Earlier Goals", of: ["goals: summary Earlier Goals"], at: always("/goals"), press: "#earlier > summary", may: "no goal of this log has changed" },
  { name: "Goals: point at a day", of: ["chart: slider `${id}-plot`"], at: always("/goals"), press: { point: "#lately-plot" } },
  { name: "Goals: the title of a goal", of: ["plans: a `/shelf?title=${plan.title_id}`"], at: always("/goals"), press: "#plans .plan-name a", leads: true, may: "no goal of this log is about a title" },
  { name: "Goals: Edit a goal with an end", of: ["plans: button over ? \"Choose New Date\" : \"Edit\""], at: always("/goals"), press: "#plans [id^='plan-']", done: OPEN, may: "this log has no goal with an end" },
  { name: "Goals: Edit a goal with an end, a digit of the target", of: ["plans: number target (2)"], at: always("/goals"), before: [{ click: "#plans [id^='plan-']", last: true }], press: { type: "1", on: "#target" }, may: "this log has no goal with a number and an end" },
  { name: "Goals: Edit a goal with an end, a digit of the first day", of: ["plans: dateField from (2)"], at: always("/goals"), before: [{ click: "#plans [id^='plan-']", last: true }], press: { type: "1", on: "#from" }, may: "this log has no goal with a number and an end" },
  { name: "Goals: Edit a goal with an end, a digit of the last day", of: ["plans: dateField to (2)"], at: always("/goals"), before: ["#plans [id^='plan-']"], press: { type: "1", on: "#to" }, may: "this log has no goal with an end" },
  { name: "Goals: Add Goal With an End", of: ["plans: button Add Goal With an End"], at: always("/goals"), press: "#add-plan", done: OPEN },
  { name: "Goals: … another kind", of: ["plans: select plan-kind"], at: always("/goals"), before: ["#add-plan"], press: { next: "#plan-kind" } },
  { name: "Goals: … a letter of the title", of: ["plans: input plan-title"], at: always("/goals"), before: ["#add-plan"], press: { type: "a", on: "#plan-title" } },
  { name: "Goals: … a title of the list", of: ["plans: radiogroup Titles", "plans: input `pick-${value}`"], at: always("/goals"), before: ["#add-plan"], press: "label.option:has(input:enabled)" },
  { name: "Goals: … what a new title is", of: ["plans: select new-activity"], at: always("/goals"), before: ["#add-plan", { type: "zzzz", on: "#plan-title" }], press: { next: "#new-activity" } },
  { name: "Goals: … the unit of its length", of: ["plans: select length-unit"], at: always("/goals"), before: ["#add-plan", { type: "zzzz", on: "#plan-title" }], press: { next: "#length-unit" } },
  { name: "Goals: … a digit of its length", of: ["plans: number length"], at: always("/goals"), before: ["#add-plan", { type: "zzzz", on: "#plan-title" }], press: { type: "5", on: "#length" } },
  { name: "Goals: … a digit of the target", of: ["plans: number target"], at: always("/goals"), before: ["#add-plan", { set: "#plan-kind", to: "cards" }], press: { type: "5", on: "#target" } },
  { name: "Goals: … a digit of the first day", of: ["plans: dateField from", "plans: input id"], at: always("/goals"), before: ["#add-plan", { set: "#plan-kind", to: "cards" }], press: { type: "1", on: "#from" } },
  { name: "Goals: … a digit of the last day", of: ["plans: dateField to"], at: always("/goals"), before: ["#add-plan"], press: { type: "1", on: "#to" } },
  { name: "Goals: … Started Under Another Name", of: ["plans: summary Started Under Another Name"], at: always("/goals"), setup: (api, log) => api("POST", "/plans", { kind: "title", title: "zzzz", activity: "Reading", unit: "characters", length: 100000, to: log.later }), before: [{ click: "#plans li:has(h3 > span:not(.thumb):not(.sub)) [id^='plan-']", named: "zzzz" }], press: "#elsewhere > summary" },
  { name: "Goals: Add Rest Days", of: ["plans: button Add Rest Days"], at: always("/goals"), press: "#add-rest", done: OPEN },
  { name: "Goals: Add Rest Days, a digit of the first day", of: ["plans: input from"], at: always("/goals"), before: ["#add-rest"], press: { type: "1", on: "#from" } },
  { name: "Goals: Add Rest Days, a digit of the last day", of: ["plans: input to"], at: always("/goals"), before: ["#add-rest"], press: { type: "1", on: "#to" } },
  { name: "Goals: Add Rest Days, a letter of what for", of: ["plans: input rest-note"], at: always("/goals"), before: ["#add-rest"], press: { type: "a", on: "#rest-note" } },
  { name: "Goals: Earlier Rest Days", of: ["plans: summary Earlier Rest Days"], at: always("/goals"), setup: async (api, log) => { for (const n of [2, 4, 6, 8, 10]) await api("PUT", "/rest-days", { from: log.ago(n), to: log.ago(n) }); }, press: "#more-rest > summary" },
  { name: "Goals: Earlier Weeks", of: ["recaps: summary Earlier Weeks"], at: always("/goals"), press: "#recaps > summary" },
  { name: "Goals: an earlier week", of: ["recaps: summary h(\"span\", { class: \"sub\" }, recap.quiet ? \"a quiet week\" : length(rec…"], at: always("/goals"), before: [{ unfold: "#recaps" }], press: "#recaps details > summary" },
  { name: "Goals: Show More Weeks", of: ["recaps: button Show More Weeks"], at: always("/goals"), before: [{ unfold: "#recaps" }], press: "#more-weeks", done: "document.querySelectorAll('#recaps details').length > 8", may: "this log has too few weeks" },

  // Wrapped
  { name: "Wrapped: this year", of: ["wrapped: button `wrapped-${i}`"], at: always("/goals"), press: "#wrapped-0", done: "document.querySelector('dialog.wrapped .art svg')" },
  { name: "Wrapped: Choose Another Time", of: ["wrapped: button Choose Another Time"], at: always("/goals"), press: "#wrapped-other", done: OPEN },
  { name: "Wrapped: another time", of: ["wrapped: select wrapped-time"], at: always("/goals"), before: ["#wrapped-other"], press: { next: "#wrapped-time" } },
  { name: "Wrapped: a digit of the first day", of: ["wrapped: input from"], at: always("/goals"), before: ["#wrapped-other", { set: "#wrapped-time", to: "days" }], press: { type: "1", on: "#from" } },
  { name: "Wrapped: a digit of the last day", of: ["wrapped: input to"], at: always("/goals"), before: ["#wrapped-other", { set: "#wrapped-time", to: "days" }], press: { type: "1", on: "#to" } },
  { name: "Wrapped: open everything so far", of: ["dialogs: button dialog-ok"], at: always("/goals"), before: ["#wrapped-other", { set: "#wrapped-time", to: "all" }], press: "#dialog-ok", done: "document.querySelector('dialog.wrapped .art svg')" },
  { name: "Wrapped: next card", of: ["wrapped: arrow Next Card"], at: always("/goals"), before: ["#wrapped-0"], press: "#wrapped-after" },
  { name: "Wrapped: previous card", of: ["wrapped: arrow Previous Card"], at: always("/goals"), before: ["#wrapped-0", "#wrapped-after", { wait: 800 }], press: "#wrapped-before" },
  { name: "Wrapped: Close", of: ["wrapped: iconButton Close"], at: always("/goals"), before: ["#wrapped-0"], press: "#wrapped-close", done: SHUT },
  { name: "Wrapped: Save Picture", of: ["wrapped: button Save Picture"], at: always("/goals"), before: ["#wrapped-0"], press: "#wrapped-save", done: "document.querySelector('#to-save')?.width > 300" },
  { name: "Wrapped: Show titles and covers", of: ["wrapped: input show-titles"], at: always("/goals"), before: ["#wrapped-0", { until: "#wrapped-save", after: "#wrapped-after", has: "#show-titles", close: "#dialog-close" }], press: "label:has(#show-titles)", may: "no card of this log has a title" },
  { name: "Wrapped: Save", of: ["wrapped: button Save", "wrapped: a address"], at: always("/goals"), before: ["#wrapped-0", "#wrapped-save"], press: "#save-picture", done: "window.bench.saved" },
  { name: "Wrapped: Close the picture", of: ["dialogs: iconButton Close"], at: always("/goals"), before: ["#wrapped-0", "#wrapped-save"], press: "#dialog-close", done: "!document.querySelector('#to-save')" },

  // Achievements
  { name: "Achievements: Goals", of: ["achievements: a to-goals"], at: always("/achievements"), press: "#to-goals", leads: true },
  { name: "Achievements: the title that earned one", of: ["achievements: a `by-${key}`"], at: always("/achievements"), press: "a.earned-by", leads: true },
  { name: "Achievements: more to earn", of: ["achievements: summary `${num(later.length)} More to Earn`"], at: always("/achievements"), press: "[id^='later-'] > summary" },

  // History
  { name: "History: another day", of: ["history: button `day-${day}`"], at: day, press: ".cal button[aria-pressed='false']", done: "!!location.search" },
  { name: "History: day before", of: ["history: arrow Day before"], at: day, press: "#day-before" },
  { name: "History: day after", of: ["history: arrow Day after"], at: day, press: "#day-after" },
  { name: "History: earlier month", of: ["history: arrow Earlier month"], at: always("/history"), press: "#earlier-months", done: has("month=") },
  { name: "History: later month", of: ["history: arrow Later month"], at: (log) => `/history?month=${log.month}`, press: "#later-months" },
  { name: "History: This Month", of: ["history: button This Month"], at: (log) => `/history?month=${log.month}`, press: "#this-month" },
  { name: "History: Add", of: ["history: button Add"], at: day, press: "#add-here", done: OPEN },
  { name: "History: a title below", of: ["parts: a `/shelf?title=${title.id}`"], at: always("/history"), press: "#went a.book", leads: true },

  // Charts
  ...["anki", "words", "kanji"].map((show) => ({ name: `Charts: ${show[0].toUpperCase()}${show.slice(1)}`, of: ["charts: choices show"], at: always("/charts"), press: pick("show", show), done: has(`show=${show}`) })),
  ...["day", "week", "year", "all"].map((range) => ({ name: `Charts: ${range === "all" ? "All" : `a ${range}`}`, of: ["charts: choices range"], at: always("/charts"), press: pick("range", range), done: has(`range=${range}`) })),
  { name: "Charts: earlier month", of: ["charts: iconButton `Earlier ${range}`"], at: always("/charts"), press: "#earlier", done: has("day=") },
  { name: "Charts: later month", of: ["charts: iconButton `Later ${range}`"], at: (log) => `/charts?day=${log.month}-15`, press: "#later" },
  { name: "Charts: by titles or activities", of: ["charts: choices of"], at: month, press: another("of"), done: has("of=") },
  { name: "Charts: a title of the time", of: ["charts: a href"], at: (log) => `${month(log)}&of=titles`, press: "#time a.share", leads: true },
  { name: "Charts: More Titles", of: ["charts: summary `${count(titles_in_all - COLOURED, \"More Title\", \"More Titles\")}`"], at: always("/charts?range=all&of=titles"), press: "#more-titles > summary" },
  { name: "Charts: All Titles on the Shelf", of: ["charts: a /shelf?sort=time"], at: always("/charts?range=all&of=titles"), before: [{ unfold: "#more-titles" }], press: "#more-titles a.out", leads: true, may: "this log has fewer than 13 titles" },
  { name: "Charts: point at a bar", of: ["chart: slider `${id}-plot`"], at: always("/charts"), press: { point: "#time-plot" } },
  { name: "Charts: an arrow key on a bar", of: ["chart: slider `${id}-plot`"], at: always("/charts"), press: { key: "ArrowLeft", on: "#time-plot" } },
  { name: "Charts, all: point at a bar", of: ["chart: slider `${id}-plot`"], at: always("/charts?range=all"), press: { point: "#time-plot" } },
  { name: "Charts: zoom in by dragging", of: ["chart: slider `${id}-plot`"], at: always("/charts?range=year"), press: { drag: "#time-plot" }, done: has("from=") },
  { name: "Charts: Zoom Out", of: ["charts: button Zoom Out"], at: (log) => `/charts?from=${log.week}&to=${log.today}`, press: "#zoom-out" },
  { name: "Charts: a chart as a table", of: ["chart: button table ? \"Show Chart\" : \"Show Table\""], at: always("/charts"), press: "#time-flip" },
  { name: "Charts, all: a chart as a table", of: ["chart: button table ? \"Show Chart\" : \"Show Table\""], at: always("/charts?range=all"), press: "#time-flip" },
  { name: "Charts, all: every day as a table", of: ["chart: button table ? \"Show Chart\" : \"Show Table\""], at: always("/charts?range=all"), press: "#year-flip" },
  { name: "Charts: the days by characters", of: ["habits: choices count"], at: always("/charts?range=year"), press: another("count"), done: has("count=") },
  { name: "Charts: earlier year", of: ["habits: arrow Earlier year"], at: always("/charts?range=all"), press: "#year-before", done: has("year="), may: "this log is in one year" },
  { name: "Charts: later year", of: ["habits: arrow Later year"], at: (log) => `/charts?range=all&year=${log.today.slice(0, 4) - 1}`, press: "#year-after", may: "this log is in one year" },
  { name: "Charts: point at a day of the year", of: ["squares: slider id"], at: always("/charts?range=year"), press: { point: "#year-days" } },
  { name: "Charts: one of the bests", of: ["habits: a href"], at: always("/charts?range=year"), press: "#bests a", leads: true },
  { name: "Charts: another kind of reading", of: ["speed: select speed-kind"], at: always("/charts?range=year"), press: { next: "#speed-kind" }, done: has("kind="), may: "this log has one kind of reading" },
  { name: "Charts: the speed of a title", of: ["speed: a `/shelf?title=${title_id}`"], at: always("/charts?range=year"), press: "#speed-titles a", leads: true },
  { name: "Charts: more titles by speed", of: ["speed: summary `${num(more.length)} More`"], at: always("/charts?range=all"), press: "#speed-more > summary", may: "this log has fewer than 7 titles with a speed" },

  // Charts, Anki
  { name: "Anki: all cards", of: ["anki: choices cards"], at: always("/charts?show=anki"), press: another("cards"), done: has("cards=all") },
  { name: "Anki: a title on the cards", of: ["anki: a `/shelf?title=${origin.title_id}`"], at: always("/charts?show=anki"), press: "#card-titles a", leads: true },
  { name: "Anki: more titles or decks", of: ["anki: summary `${num(all.length - FEW)} More`"], at: always("/charts?show=anki"), press: "#card-titles-more > summary, #card-decks-more > summary", may: "this log has fewer than 7 of either" },

  // Charts, Words
  { name: "Words: a title", of: ["words: a `/shelf?title=${title.title_id}`"], at: always("/charts?show=words&range=all"), press: "#word-titles a", leads: true, may: "no title of this log has words" },
  { name: "Words: more titles", of: ["words: summary `${num(titles.length - FEW_TITLES)} More`"], at: always("/charts?show=words&range=all"), press: "#word-titles-more > summary", may: "this log has words from fewer than 7 titles" },
  { name: "Words: more words", of: ["words: summary `${num(more.length)} More`"], at: always("/charts?show=words"), press: "#to-learn-more > summary", may: "this log has too few words worth a card" },
  { name: "Words: Change That in Settings", of: ["words: a /settings#lines"], at: always("/charts?show=words"), press: "#words-past a.out", leads: true },
  { name: "Words: the lines of a word", of: ["lines: button `word-${id}`"], at: always("/charts?show=words"), press: "#to-learn [id^='word-']", done: OPEN, may: "no line of this log is kept" },
  { name: "Words: more lines of a word", of: ["lines: button Show More"], at: always("/charts?show=words"), before: [{ until: "#to-learn [id^='word-']", has: "#word-lines-more", close: "#dialog-close" }], press: "#word-lines-more", done: "document.querySelectorAll('#word-lines li').length > 20", may: "no word of this log has more than 20 lines" },
  { name: "Words: a letter of the search", of: ["lines: input line-search"], at: always("/charts?show=words"), press: { type: "a", on: "#line-search" }, may: "no line of this log is kept" },
  { name: "Words: Search", of: ["lines: button line-search-go"], at: always("/charts?show=words"), before: [{ type: "の", on: "#line-search" }], press: "#line-search-go", done: "document.querySelector('#lines-found').hasChildNodes()", may: "no line of this log is kept" },
  { name: "Words: the title of a line", of: ["lines: a `/shelf?title=${found.title_id}`"], at: always("/charts?show=words"), before: [{ type: "の", on: "#line-search" }, "#line-search-go"], press: "#found-lines a", leads: true, may: "no line of this log is kept" },

  // Charts, Kanji
  { name: "Kanji: by how common", of: ["kanji: choices by"], at: always("/charts?show=kanji"), press: pick("by", "common"), done: has("by=common") },
  { name: "Kanji: by JLPT", of: ["kanji: choices by"], at: always("/charts?show=kanji"), press: pick("by", "jlpt"), done: has("by=jlpt") },
  { name: "Kanji: one of them", of: ["kanji: listbox id"], at: always("/charts?show=kanji"), before: [{ unfold: ".kanji-group" }], press: ".wall-of .kan", done: OPEN },
  { name: "Kanji: an arrow key", of: ["kanji: listbox id"], at: always("/charts?show=kanji"), before: [{ unfold: ".kanji-group" }], press: { key: "ArrowRight", on: ".wall-of" } },
  { name: "Kanji: more words with it", of: ["kanji: summary `${num(more.length)} More`"], at: always("/charts?show=kanji"), before: [{ unfold: ".kanji-group" }, { until: ".wall-of .kan", most: 40, has: "dialog details", close: "#dialog-close" }], press: "dialog details > summary", may: "none of the first 40 kanji is in more than 12 words" },
  { name: "Kanji: fold or open a group", of: ["kanji: summary `${id}-name`"], at: always("/charts?show=kanji"), press: ".kanji-group:last-of-type > summary" },
  { name: "Kanji: one that isn’t in Anki", of: ["kanji: button `met-${kanji}`"], at: always("/charts?show=kanji"), press: "[id^='met-']", done: OPEN, may: "every kanji of this log is on a card" },
  { name: "Kanji: more that aren’t in Anki", of: ["kanji: summary `${num(more.length)} More` (2)"], at: always("/charts?show=kanji"), press: "#kanji-read-more > summary", may: "fewer than 19 kanji of this log are on no card" },

  // Settings
  { name: "Settings: another look", of: ["settings: choices look"], at: always("/settings"), press: pick("look", "dark"), done: "document.documentElement.dataset.theme === 'dark'" },
  { name: "Settings: Time zone", of: ["timezone: button time-zone"], at: always("/settings"), press: "#time-zone", done: OPEN },
  { name: "Settings: Time zone, a letter", of: ["timezone: input place", "timezone: combobox place"], at: always("/settings"), before: ["#time-zone"], press: { type: "a", on: "#place" } },
  { name: "Settings: Time zone, a place", of: ["timezone: listbox places"], at: always("/settings"), before: ["#time-zone"], press: "#places-first ~ .place:last-child" },
  { name: "Settings: Use This Time Zone", of: ["settings: button `Use ${place(here)} From Now`"], at: always("/settings"), zone: "Asia/Tokyo", press: "#use-zone", done: OPEN },
  { name: "Settings: Add Activity", of: ["settings: button Add Activity"], at: always("/settings"), press: "#add-activity", done: OPEN },
  { name: "Settings: Add Activity, a letter", of: ["dialogs: input name"], at: always("/settings"), before: ["#add-activity"], press: { type: "a", on: "#name" } },
  { name: "Settings: Add Activity, another colour", of: ["dialogs: input colour"], at: always("/settings"), before: ["#add-activity"], press: another("colour") },
  { name: "Settings: Edit an activity", of: ["settings: iconButton `Edit ${activity.name}`"], at: always("/settings"), press: "[id^='activity-']", done: OPEN },
  { name: "Settings: Archived Activities", of: ["settings: summary `Archived Activities (${old.length})`"], at: always("/settings"), setup: (api, log) => api("PATCH", `/activities/${log.activity}`, { archived: true }), press: "#archived > summary" },
  { name: "Settings: Anki Decks", of: ["settings: summary `${count(all.length, \"Deck\", \"Decks\")}${out ? ` (${out} Left Out)` : …"], at: always("/settings"), press: "#decks > summary" },
  { name: "Settings: Note Types", of: ["settings: summary count(all.length, \"Note Type\", \"Note Types\")"], at: always("/settings"), press: "#note-types > summary" },
  { name: "Settings: Delete the Text", of: ["settings: button Delete the Text"], at: always("/settings"), press: "#delete-lines", done: OPEN, may: "no line of this log is kept" },
  { name: "Settings: Revoke", of: ["settings: button Revoke"], at: always("/settings"), press: "[id^='revoke-']", done: OPEN },
  { name: "Settings: Revoked Tokens", of: ["settings: summary `Revoked Tokens (${gone.length})`"], at: always("/settings"), setup: async (api) => { const { devices } = await api("GET", "/devices"); await api("POST", `/devices/${devices.find((one) => !one.revoked_at).id}/revoke`); }, press: "#revoked > summary" },
];

/** Presses that change the log. Each begins with a server of its own, from the same copy.
 * `changes` is what has to say something else afterwards. */
const SAVES = [
  { name: "Save: Start Timer", of: ["dialogs: button dialog-ok"], at: always("/"), before: ["#timer"], press: "#dialog-ok", done: `${SHUT} && document.querySelector('#elapsed')` },
  { name: "Save: Stop Timer", of: ["app: button timer"], at: always("/"), setup: (api) => api("POST", "/timer/start", { activity: "Reading" }), press: "#timer", done: `${NOTE} && !document.querySelector('#elapsed')` },
  { name: "Save: Add Time", of: ["dialogs: button dialog-ok"], at: always("/"), before: ["#add"], press: "#dialog-ok", done: SHUT, changes: "#day .figure" },
  { name: "Save: Add Time on another day", of: ["dialogs: button dialog-ok"], at: day, before: ["#add-here"], press: "#dialog-ok", done: SHUT, changes: "#one-day .entries" },
  { name: "Save: Edit an entry", of: ["dialogs: button dialog-ok"], at: day, before: ["[id^='edit-']", { type: "1", on: "#characters" }], press: "#dialog-ok", done: SHUT, changes: "#one-day" },
  { name: "Save: Delete an entry", of: ["parts: iconButton `Delete ${name}`"], at: day, press: { pc: "[id^='delete-']", phone: null }, done: NOTE, changes: "#one-day .entries", only: "wide" },
  { name: "Save: Delete an entry in its dialog", of: ["dialogs: button Delete"], at: day, before: ["[id^='edit-']"], press: "dialog .btn.bad", done: `${SHUT} && ${NOTE}`, changes: "#one-day .entries" },
  { name: "Save: Undo", of: ["parts: button action.label"], at: day, before: ["[id^='edit-']", "dialog .btn.bad"], press: "#note-action", done: `!${NOTE}`, changes: "#one-day .entries" },
  { name: "A note: Close", of: ["parts: iconButton Close"], at: day, before: ["[id^='edit-']", "dialog .btn.bad"], press: "#note .icbtn", done: `!${NOTE}` },

  { name: "Save: Set Daily Goal", of: ["today: button Set Daily Goal"], at: always("/"), setup: (api) => api("PUT", "/goals", { goals: [{ kind: "daily_minutes", target: null }] }), press: "#set-goal", done: OPEN },
  { name: "Save: Edit Goal", of: ["dialogs: button dialog-ok"], at: always("/goals"), before: ["[id^='goal-daily_minutes']", { type: "1", on: "#minutes" }], press: "#dialog-ok", done: SHUT, changes: "#daily" },
  { name: "Save: End Goal", of: ["dialogs: button End Goal"], at: always("/goals"), before: ["[id^='goal-daily_minutes']"], press: "dialog .btn.push", done: `${SHUT} && ${NOTE} && !document.querySelector('#daily')` },
  { name: "Save: Add Goal", of: ["dialogs: button dialog-ok"], at: always("/goals"), before: ["#add-goal"], press: "#dialog-ok", done: SHUT, changes: "#main" },
  { name: "Save: Add Goal With an End", of: ["dialogs: button dialog-ok"], at: always("/goals"), before: ["#add-plan", { set: "#plan-kind", to: "cards" }], press: "#dialog-ok", done: SHUT, changes: "#plans" },
  { name: "Save: Edit a goal with an end", of: ["dialogs: button dialog-ok"], at: always("/goals"), setup: (api, log) => api("POST", "/plans", { kind: "cards", target: 7777, from: log.today, to: log.later }), before: [{ click: "#plans [id^='plan-']", named: "7,777" }, { type: "1", on: "#target" }], press: "#dialog-ok", done: SHUT, changes: "#plans" },
  { name: "Save: Delete a goal with an end", of: ["plans: button Delete"], at: always("/goals"), setup: (api, log) => api("POST", "/plans", { kind: "cards", target: 7777, from: log.today, to: log.later }), before: [{ click: "#plans [id^='plan-']", named: "7,777" }], press: "dialog .btn.bad", done: `${SHUT} && ${NOTE}`, changes: "#plans" },
  { name: "Save: Mark as Finished", of: ["plans: button Mark as Finished"], at: always("/goals"), setup: async (api, log) => { const { plans } = await api("GET", "/goals"); if (!plans.some((plan) => plan.title_id === log.title)) await api("POST", "/plans", { kind: "title", title_id: log.title, unit: "minutes", length: 60000, to: log.later }); }, press: "#plans [id^='finish-']", done: NOTE, changes: "#plans" },
  { name: "Save: Add Rest Days", of: ["dialogs: button dialog-ok"], at: always("/goals"), before: ["#add-rest"], press: "#dialog-ok", done: SHUT, changes: "#rest" },
  { name: "Save: Remove Rest Days", of: ["plans: iconButton `Remove rest days: ${days}`"], at: always("/goals"), setup: (api, log) => api("PUT", "/rest-days", { from: log.ago(3), to: log.ago(3) }), press: "#rest [id^='rest-']", done: NOTE, changes: "#rest" },

  { name: "Save: Set Status", of: ["dialogs: button dialog-ok"], at: titled, before: ["#set-status", { set: "#status", to: "paused" }], press: "#dialog-ok", done: SHUT, changes: "#standing" },
  { name: "Save: Set Length", of: ["dialogs: button dialog-ok"], at: titled, before: ["#set-length", { clear: "#length" }, { type: "7654321", on: "#length" }], press: "#dialog-ok", done: SHUT, changes: "#main" },
  { name: "Save: Remove the length", of: ["dialogs: button Remove"], at: titled, setup: (api, log) => api("PATCH", `/titles/${log.title}`, { length: 7654321 }), before: ["#set-length"], press: "dialog .btn.push", done: SHUT, changes: "#main" },
  { name: "Save: Set Finish Date", of: ["dialogs: button dialog-ok"], at: titled, setup: async (api, log) => { await api("PATCH", `/titles/${log.title}`, { length: 7654321 }); const { plans } = await api("GET", "/goals"); for (const plan of plans) if (plan.title_id === log.title) await api("DELETE", `/plans/${plan.id}`); }, before: ["#set-finish"], press: "#dialog-ok", done: `${SHUT} && ${NOTE}` },
  { name: "Save: Fix Facts", of: ["dialogs: button dialog-ok"], at: titled, before: ["#fix-facts", { type: "zz", on: "#fact-author" }], press: "#dialog-ok", done: `${SHUT} && ${NOTE}`, changes: ".about" },
  { name: "Save: take the fixed facts back", of: ["covers: button known.source ? `Use Those of ${known.source.name}` : \"Remove All\""], at: titled, setup: (api, log) => api("PATCH", `/titles/${log.title}/facts`, { author: "zz" }), before: ["#fix-facts"], press: "#facts-reset", done: `${SHUT} && ${NOTE}`, changes: ".about" },
  { name: "Save: choose a cover", of: ["covers: button `take-${id}`"], at: titled, before: ["#choose-cover", { clear: "#cover-search" }, { type: "Hitsuji Toge", on: "#cover-search" }, "#dialog-ok"], press: "[id^='take-']", done: `${SHUT} && ${NOTE}` },
  { name: "Save: Upload Picture", of: ["covers: input cover-file", "covers: button Upload Picture"], at: titled, before: ["#choose-cover"], press: { file: "cover", on: "#cover-file" }, done: `${SHUT} && ${NOTE}` },
  { name: "Save: No Cover", of: ["covers: button No Cover"], at: titled, before: ["#choose-cover"], press: "#cover-none", done: `${SHUT} && ${NOTE}` },
  { name: "Save: None of These", of: ["covers: button None of These"], at: titled, before: ["#choose-cover"], press: "#facts-none", done: `${SHUT} && ${NOTE}`, may: "the title that is timed has neither facts nor suggestions in this log" },
  { name: "Save: Join", of: ["dialogs: button dialog-ok"], at: titled, before: [{ unfold: "#names" }, "#join", { next: "#other" }], press: "#dialog-ok", done: `${SHUT} && ${NOTE}`, changes: "#names" },
  { name: "Save: Split Off", of: ["titles: button Split Off"], at: titled, setup: (api, log) => api("POST", `/titles/${log.title}/join`, { title: log.other }), before: [{ unfold: "#names" }], press: "[id^='split-']", done: NOTE, changes: "#names" },
  { name: "Save: Show Achievements", of: ["achievements: button Show Achievements"], at: always("/achievements"), setup: (api) => api("PATCH", "/settings", { achievements: false }), press: "#show-achievements", done: "document.querySelector('#latest')" },

  { name: "Save: when a day starts", of: ["settings: select rollover"], at: always("/settings"), press: { next: "#rollover" } },
  { name: "Save: Choose Time Zone", of: ["dialogs: button dialog-ok"], at: always("/settings"), before: ["#time-zone", { type: "Tokyo", on: "#place" }, "#places .place"], press: "#dialog-ok", done: SHUT, changes: "#time-zone" },
  { name: "Save: look up new titles", of: ["settings: input look-up"], at: always("/settings"), press: "label:has(#look-up)" },
  { name: "Save: include explicit covers", of: ["settings: input explicit-covers"], at: always("/settings"), setup: (api) => api("PATCH", "/settings", { look_up: true }), press: "label:has(#explicit-covers)" },
  { name: "Save: keep the text of lines", of: ["settings: input keep-lines"], at: always("/settings"), press: "label:has(#keep-lines)" },
  { name: "Save: show achievements", of: ["settings: input show-earned"], at: always("/settings"), press: "label:has(#show-earned)" },
  { name: "Save: Count Words Again", of: ["settings: button Count Words Again"], at: always("/settings"), press: "#recount", done: `${NOTE} && !document.querySelector('#note').textContent.includes('Counting')`, may: "no line of this log is kept" },
  { name: "Save: delete the text of all lines", of: ["dialogs: button dialog-ok"], at: always("/settings"), before: ["#delete-lines"], press: "#dialog-ok", done: `${SHUT} && ${NOTE} && !document.querySelector('#delete-lines')`, may: "no line of this log is kept" },
  { name: "Save: Add Activity", of: ["dialogs: button dialog-ok"], at: always("/settings"), before: ["#add-activity", { type: "zz", on: "#name" }], press: "#dialog-ok", done: SHUT, changes: "#activities" },
  { name: "Save: Edit an activity", of: ["dialogs: button dialog-ok"], at: always("/settings"), before: ["[id^='activity-']", { type: "z", on: "#name" }], press: "#dialog-ok", done: SHUT, changes: "#activities" },
  { name: "Save: Archive an activity", of: ["settings: iconButton `Archive ${activity.name}`"], at: always("/settings"), press: "[id^='archive-']", changes: "#activities" },
  { name: "Save: Bring Back an activity", of: ["settings: button Bring Back"], at: always("/settings"), setup: (api, log) => api("PATCH", `/activities/${log.activity}`, { archived: true }), before: [{ unfold: "#archived" }], press: "#archived [id^='archive-']", done: "!document.querySelector('#archived [id^=archive-]') || true", changes: "#activities" },
  { name: "Save: Read Now, without Anki", of: ["settings: button Read Now"], at: always("/settings"), press: "#read-anki", done: `${NOTE} && !document.querySelector('#note').textContent.includes('Reading')` },
  { name: "Save: upload the file of an app", of: ["settings: input vh", "settings: button Upload File"], at: always("/settings"), press: { file: "gsm", on: "li:has(#upload-gsm) input[type=file]" }, done: `${NOTE} && !document.querySelector('#note').textContent.includes('Reading')` },
  { name: "Save: a deck that doesn’t count", of: ["settings: input `deck-${deck.id}`"], at: always("/settings"), before: [{ unfold: "#decks" }], press: "label:has([id^='deck-'])" },
  { name: "Save: the field of a note type", of: ["settings: select id"], at: always("/settings"), before: [{ unfold: "#note-types" }], press: { next: "#note-types select" } },
  { name: "Save: revoke a token", of: ["dialogs: button dialog-ok"], at: always("/settings"), before: ["[id^='revoke-']"], press: "#dialog-ok", done: SHUT, changes: "#devices" },
  { name: "Save: count the words of a file", of: ["words: input words-file", "words: button Choose File"], at: always("/charts?show=words"), press: { file: "gsm", on: "#words-file" }, done: `${NOTE} && !document.querySelector('#note').textContent.includes('Counting')` },
];

export const PRESSES = [...SHOWS, ...SAVES.map((item) => ({ ...item, saves: true, fresh: true }))].map((item) => (item.setup ? { ...item, fresh: true } : item));

/* ---------- The API and the tools for bots, asked without a browser ---------- */

/** Calls that only read, with what the pages ask for. */
export const READS = [
  ["GET /today", () => "/today"],
  ["GET /days/{day}", (log) => `/days/${log.day}`],
  ["GET /history", (log) => `/history?from=${log.week}&to=${log.today}`],
  ["GET /stats/summary", (log) => `/stats/summary?range=week&anchor=${log.today}`, "a week"],
  ["GET /stats/summary", (log) => `/stats/summary?range=month&anchor=${log.today}`, "a month"],
  ["GET /stats/summary", (log) => `/stats/summary?range=all&anchor=${log.today}`, "all"],
  ["GET /stats/series", (log) => `/stats/series?by=day&from=${log.ago(364)}&to=${log.today}`, "a year of days"],
  ["GET /stats/series", (log) => `/stats/series?by=day&from=${log.ago(30)}&to=${log.today}&titles=50`, "a month with 50 titles"],
  ["GET /stats/series", (log) => `/stats/series?by=week&from=${log.ago(364)}&to=${log.today}&titles=12`, "a year with 12 titles"],
  ["GET /stats/series", (log) => `/stats/series?by=month&from=${log.first}&to=${log.today}&titles=12`, "all with 12 titles"],
  ["GET /stats/speed", (log) => `/stats/speed?by=day&from=${log.ago(30)}&to=${log.today}`, "a month"],
  ["GET /stats/speed", (log) => `/stats/speed?by=month&from=${log.first}&to=${log.today}`, "all"],
  ["GET /stats/anki", (log) => `/stats/anki?by=day&from=${log.ago(30)}&to=${log.today}`, "a month"],
  ["GET /stats/anki", (log) => `/stats/anki?by=month&from=${log.first}&to=${log.today}`, "all"],
  ["GET /stats/habits", (log) => `/stats/habits?from=${log.ago(30)}&to=${log.today}`, "a month"],
  ["GET /stats/habits", (log) => `/stats/habits?year=${log.today.slice(0, 4)}`, "all"],
  ["GET /stats/words", (log) => `/stats/words?by=day&from=${log.ago(30)}&to=${log.today}`, "a month"],
  ["GET /stats/words", (log) => `/stats/words?by=month&from=${log.first}&to=${log.today}`, "all"],
  ["GET /stats/kanji", (log) => `/stats/kanji?by=month&from=${log.first}&to=${log.today}`, "all"],
  ["GET /words/{id}/lines", (log) => log.word && `/words/${log.word}/lines?most=20`],
  ["GET /lines", () => "/lines"],
  ["GET /kanji", () => "/kanji?by=grade"],
  ["GET /kanji/{kanji}", () => `/kanji/${encodeURIComponent("日")}`],
  ["GET /titles", () => "/titles"],
  ["GET /titles/{id}", (log) => `/titles/${log.title}`],
  ["GET /titles/{id}/sessions", (log) => `/titles/${log.title}/sessions?most=1000`],
  ["GET /titles/{id}/cover", (log) => log.cover, "medium"],
  ["GET /titles/{id}/suggestions", (log) => `/titles/${log.title}/suggestions`],
  ["GET /goals", () => "/goals"],
  ["GET /milestones", () => "/milestones"],
  ["GET /recaps", () => "/recaps?most=9", "9 weeks"],
  ["GET /recaps", () => "/recaps?most=60", "60 weeks"],
  ["GET /wrapped", (log) => `/wrapped?range=year&anchor=${log.today}`, "a year"],
  ["GET /wrapped", () => "/wrapped?range=all", "all"],
  ["GET /achievements", () => "/achievements"],
  ["GET /activities", () => "/activities"],
  ["GET /settings", () => "/settings"],
  ["GET /devices", () => "/devices"],
  ["GET /anki/cards", () => "/anki/cards"],
  ["GET /anki/coming", () => "/anki/coming"],
  ["GET /anki/decks", () => "/anki/decks"],
  ["GET /anki/note-types", () => "/anki/note-types"],
  ["GET /ingest/status", () => "/ingest/status"],
  ["GET /health", () => "/health"],
];

/** Calls that change something, in an order that leaves the log as it was. `call` times the
 * one it is given: `call("POST /entries", "/entries", body)`. */
export async function writes(call, log, { cover }) {
  const { id: entry } = await call("POST /entries", "/entries", { activity: "Reading", title: "zz", minutes: 1 });
  await call("PATCH /entries/{id}", `/entries/${entry}`, { minutes: 2 });
  await call("DELETE /entries/{id}", `/entries/${entry}`);
  await call("POST /entries/{id}/restore", `/entries/${entry}/restore`);
  await call("DELETE /entries/{id}", `/entries/${entry}`);
  await call("POST /timer/start", "/timer/start", { activity: "Reading" });
  const { id: timed } = await call("POST /timer/stop", "/timer/stop");
  await call("DELETE /entries/{id}", `/entries/${timed}`);
  await call("PUT /goals", "/goals", { goals: [{ kind: "daily_cards", target: 100 }] });
  const { id: plan } = await call("POST /plans", "/plans", { kind: "cards", target: 5000, from: log.today, to: log.later });
  await call("PATCH /plans/{id}", `/plans/${plan}`, { target: 6000 });
  await call("DELETE /plans/{id}", `/plans/${plan}`);
  const rest = { from: log.ago(3), to: log.ago(3) };
  await call("PUT /rest-days", "/rest-days", rest);
  await call("PUT /rest-days", "/rest-days", { ...rest, rest: false });
  await call("PATCH /titles/{id}", `/titles/${log.title}`, { length: 7654321 });
  await call("POST /titles/{id}/join", `/titles/${log.title}/join`, { title: log.other });
  await call("POST /titles/{id}/split", `/titles/${log.other}/split`);
  const { suggestions } = await call("POST /titles/{id}/suggestions", `/titles/${log.title}/suggestions`, { search: "Hitsuji Toge", source: "jiten" });
  const [{ source, id }] = suggestions;
  const picture = suggestions.find((one) => one.picture)?.picture;
  if (picture) await call("GET /titles/{id}/suggestions/{place}/picture", picture.replace("/api/v1", ""));
  await call("PUT /titles/{id}/facts", `/titles/${log.title}/facts`, { source, id });
  await call("PATCH /titles/{id}/facts", `/titles/${log.title}/facts`, { author: "zz" });
  await call("POST /titles/{id}/facts/undo", `/titles/${log.title}/facts/undo`);
  await call("PUT /titles/{id}/cover", `/titles/${log.title}/cover`, cover);
  await call("DELETE /titles/{id}/cover", `/titles/${log.title}/cover`);
  await call("POST /milestones/seen", "/milestones/seen", { keys: ["hours:10"] });
  await call("POST /achievements/seen", "/achievements/seen", { keys: ["first:visual_novels"] });
  await call("PATCH /activities/{id}", `/activities/${log.activity}`, { colour: 3 });
  await call("PATCH /settings", "/settings", { rollover_hour: 4 });
  if (log.lines) await call("POST /lines/search", "/lines/search", { search: "の", most: 20 });
  if (log.deck) await call("PATCH /anki/decks/{id}", `/anki/decks/${log.deck}`, { counts: true });
  if (log.noteType) await call("PATCH /anki/note-types/{id}", `/anki/note-types/${log.noteType.id}`, { field: log.noteType.fields[0] });
}

/** Those that can be done once. Each time they have a new server. */
export async function once(call, log, { gsm }) {
  await call("POST /activities", "/activities", { name: "zz" });
  // The first of them counts the words, and the other finds them counted.
  await call("POST /words", "/words", gsm());
  await call("POST /ingest/{source}", "/ingest/gsm", gsm());
  await call("POST /lines/recount", "/lines/recount");
  await call("DELETE /lines", "/lines");
  if (log.device) await call("POST /devices/{id}/revoke", `/devices/${log.device}/revoke`);
}

/** Every tool, the same way. `tool` gives its answer. */
export async function tools(tool, log) {
  await tool("today");
  await tool("summary", { span: "this month" });
  await tool("summary", { span: "all" }, "all");
  await tool("entries", { day: log.day });
  await tool("goals");
  await tool("achievements");
  await tool("data_sources");
  const { entry } = await tool("log_time", { kind: "Reading", title: "zz", minutes: 1, again: true });
  await tool("change_entry", { id: entry.id, minutes: 2 });
  await tool("remove_entry", { id: entry.id });
  await tool("restore_entry", { id: entry.id });
  await tool("remove_entry", { id: entry.id });
  await tool("start_timer", { kind: "Reading" });
  const stopped = await tool("stop_timer");
  if (stopped.entry?.id) await tool("remove_entry", { id: stopped.entry.id });
  await tool("set_goal", { goal: "daily_cards", target: 100 });
  await tool("end_goal", { goal: "daily_cards" });
}

/* ---------- What isn't timed, and why ---------- */

const MAKER = "makes the buttons of the others, which are timed where they are used";
const OUTSIDE = "leads to another site: Michi has no part in how long that takes";
const HEADING = "is a cell or a heading, and nothing to press";
const STATE = "is only there while the log is empty in that part, and leads to a page that is timed";

export const LEFT_OUT = {
  "index.html: a skip": "moves the focus without a script",
  "app: a entry.path": "is the menu: each page is timed with it, as “from another page”",
  "app: button stale ? \"Reload Page\" : \"Try Again\"": "comes after an error, and opens the page like a later visit",
  "chart: tag k ? \"td\" : \"th\" of(rows[i], rows[i - 1])": HEADING,
  "plans: tag tag plan-name": HEADING,
  "covers: a url": OUTSIDE,
  "dialogs: a jiten": OUTSIDE,
  "kanji: a url": OUTSIDE,
  "now: a `link-${i}`": OUTSIDE,
  "settings: a url": OUTSIDE,
  "kit: button `btn ${props.class ?? \"\"}`": MAKER,
  "kit: button label": MAKER,
  "kit: input `${name}-${value}`": MAKER,
  "parts: iconButton before[0]": MAKER,
  "parts: iconButton after[0]": MAKER,
  "kanji: a /charts?show=words": STATE,
  "kanji: a /settings": STATE,
  "settings: a /charts?show=words": STATE,
  "now: button Choose Cover": "is the same dialog as on the page of a title, and only there for a title without facts",
  "wrapped: button Share": "opens the list of apps of a phone, which Chromium without a window doesn't have",
  "GET /api/v1/health": "is the same as GET /health",
};
