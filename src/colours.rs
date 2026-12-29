//! The colours a page wears, taken from a cover (docs/UI.md, “Colours”).
//!
//! The hues are the cover's. How light each colour is, is Michi's: it moves
//! until the contrast is right, so no cover can make a page unreadable. The
//! sums are done in OKLCH, where the same step looks the same in every hue.

use image::RgbImage;
use serde::{Deserialize, Serialize};

type Rgb = [u8; 3];

/// Lightness from 0 to 1, chroma, and the hue in degrees.
#[derive(Debug, Clone, Copy)]
struct Lch(f64, f64, f64);

/// One look. Each colour has one meaning, and is sent as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// The page.
    pub ground: String,
    /// What isn't filled yet, and lines.
    pub track: String,
    /// Text and the main button: 10:1 on the ground.
    pub ink: String,
    /// Quiet text: 7:1 on the ground.
    pub quiet: String,
    /// Time that was spent, and how far something is: 3:1 on ground and track.
    pub fill: String,
    /// Today, and nothing else.
    pub spark: String,
    pub on_spark: String,
    /// The side with the cover, where the cover isn't.
    pub wall: String,
    pub on_wall: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colours {
    pub light: Look,
    pub dark: Look,
}

/* ---------- OKLCH ---------- */

fn linear(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn to_lch([r, g, b]: Rgb) -> Lch {
    let [r, g, b] = [r, g, b].map(linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let light = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    Lch(light, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0))
}

/// With less chroma until a screen can show it, so that what is measured here
/// is what is seen.
fn to_rgb(Lch(light, chroma, hue): Lch) -> Rgb {
    let (sin, cos) = hue.to_radians().sin_cos();
    let mut chroma = chroma;
    loop {
        let (a, b) = (chroma * cos, chroma * sin);
        let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (light - 0.0894841775 * a - 1.291485548 * b).powi(3);
        let rgb = [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
        ];
        if chroma <= 0.0 || rgb.iter().all(|value| (-0.0005..=1.0005).contains(value)) {
            return rgb.map(|value| {
                let value = value.clamp(0.0, 1.0);
                let value =
                    if value <= 0.0031308 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
                (value * 255.0).round() as u8
            });
        }
        chroma = (chroma - 0.004).max(0.0);
    }
}

fn luminance(rgb: Rgb) -> f64 {
    let [r, g, b] = rgb.map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// From 1 to 21, as WCAG counts it.
fn contrast(one: Rgb, other: Rgb) -> f64 {
    let (one, other) = (luminance(one) + 0.05, luminance(other) + 0.05);
    one.max(other) / one.min(other)
}

/// A colour of this hue that is far enough from each of `on`: its lightness
/// goes up or down until it is.
fn readable(Lch(light, chroma, hue): Lch, on: &[(Rgb, f64)], step: f64) -> Rgb {
    let mut light = light;
    while (0.0..=1.0).contains(&light) {
        let rgb = to_rgb(Lch(light, chroma, hue));
        if on.iter().all(|(other, least)| contrast(rgb, *other) >= *least) {
            return rgb;
        }
        light += step;
    }
    if step > 0.0 { [255; 3] } else { [0; 3] }
}

/* ---------- What is on a picture ---------- */

/// A hue and how strong it is there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hue {
    hue: f64,
    chroma: f64,
    light: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Found {
    /// The hue that covers most of it. `None` for a picture without colours,
    /// or with all of them.
    ground: Option<Hue>,
    /// The strongest one that is clearly another.
    spark: Option<Hue>,
    /// How light all of it is.
    tone: f64,
}

/// So many degrees are one part of the circle.
const PART: usize = 15;
const PARTS: usize = 360 / PART;

#[derive(Debug, Clone, Copy, Default)]
struct Bin {
    /// How much of the picture, from 0 to 1.
    area: f64,
    /// The same, times the chroma.
    weight: f64,
    x: f64,
    y: f64,
    light: f64,
    /// How much it strikes: a few strong sunflowers more than a large quiet meadow.
    striking: f64,
}

fn look_at(picture: &RgbImage) -> Found {
    let small = image::imageops::thumbnail(picture, 48, 72);
    let one = 1.0 / f64::from(small.width() * small.height());
    let mut bins = [Bin::default(); PARTS];
    let (mut tone, mut coloured) = (0.0, 0.0);
    for pixel in small.pixels() {
        let Lch(light, chroma, hue) = to_lch(pixel.0);
        tone += light * one;
        if chroma < 0.03 || light < 0.12 {
            continue;
        }
        coloured += one;
        // Skin is on most covers and is the colour of few of them. A page in
        // it looks like old paper.
        let skin = (25.0..80.0).contains(&hue) && chroma < 0.1 && light > 0.6;
        let share = if skin { 0.3 * one } else { one };
        let bin = &mut bins[(hue as usize / PART).min(PARTS - 1)];
        bin.area += share;
        bin.weight += share * chroma;
        bin.x += share * chroma * hue.to_radians().cos();
        bin.y += share * chroma * hue.to_radians().sin();
        bin.light += share * chroma * light;
        bin.striking += share * chroma.powi(8);
    }
    if coloured < 0.06 {
        return Found { ground: None, spark: None, tone };
    }
    // A hue rarely ends where a bin does, so each is seen with its neighbours.
    let around: Vec<Bin> = (0..PARTS)
        .map(|i| {
            [i + PARTS - 1, i, i + 1].into_iter().map(|i| bins[i % PARTS]).fold(Bin::default(), |sum, bin| {
                Bin {
                    area: sum.area + bin.area,
                    weight: sum.weight + bin.weight,
                    x: sum.x + bin.x,
                    y: sum.y + bin.y,
                    light: sum.light + bin.light,
                    striking: sum.striking + bin.striking,
                }
            })
        })
        .collect();
    let strength = |bin: &Bin| if bin.area > 0.0 { bin.weight / bin.area } else { 0.0 };
    let hue = |i: usize| Hue {
        hue: around[i].y.atan2(around[i].x).to_degrees().rem_euclid(360.0),
        chroma: strength(&around[i]),
        light: around[i].light / around[i].weight,
    };
    let best = |score: &dyn Fn(usize) -> f64| {
        (0..PARTS).max_by(|a, b| score(*a).total_cmp(&score(*b))).filter(|i| score(*i) > 0.0)
    };
    // Little of a colour says little: it has to be somewhere to be seen.
    let striking = |i: usize| if around[i].area > 0.004 { around[i].striking.sqrt() } else { 0.0 };
    let Some(main) = best(&|i| around[i].weight) else {
        return Found { ground: None, spark: None, tone };
    };
    // With every colour at once, none of them can be the page.
    let all: f64 = bins.iter().map(|bin| bin.area).sum();
    if around[main].area < all * 0.3 {
        return Found { ground: None, spark: best(&striking).map(hue), tone };
    }
    let away = |i: usize| (i + PARTS - main).rem_euclid(PARTS).min((main + PARTS - i) % PARTS) >= 60 / PART;
    // Of two, the one across the circle stands out more: gold on blue, not green.
    let across = |i: usize| (1.0 - (hue(i).hue - hue(main).hue).to_radians().cos()) / 2.0;
    let other = best(&|i| if away(i) { striking(i) * across(i).powi(2) } else { 0.0 });
    // Nothing striking about it: not the cover's spark.
    let spark = other.map(hue).filter(|other| other.chroma >= 0.07);
    Found { ground: Some(hue(main)), spark, tone }
}

/* ---------- The colours ---------- */

/// 山吹, the yellow of the Japanese rose, for covers with one hue only.
const GOLD: Hue = Hue { hue: 85.0, chroma: 0.155, light: 0.82 };
/// What stands out where the page is a yellow one itself.
const BLUE: Hue = Hue { hue: 250.0, chroma: 0.14, light: 0.74 };

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn look(found: &Found, dark: bool) -> Look {
    let (hue, strength) = found.ground.map_or((250.0, 0.0), |ground| (ground.hue, ground.chroma));
    let chroma = (strength * 0.72).min(if dark { 0.055 } else { 0.07 });
    // A pale yellow turns to mud sooner than a pale blue, so it is lighter.
    // Without a colour, the page is as light as the picture lets it be.
    let page = match (found.ground.is_some(), dark) {
        (true, true) => 0.255,
        (true, false) if (55.0..118.0).contains(&hue) => 0.935,
        (true, false) => 0.905,
        (false, true) => 0.215 + found.tone * 0.06,
        (false, false) => 0.86 + found.tone * 0.085,
    };
    let away = if dark { 0.01 } else { -0.01 };
    let ground = to_rgb(Lch(page, chroma, hue));
    let track = to_rgb(Lch(page + away * if dark { 11.0 } else { 8.5 }, chroma * 1.1, hue));

    let ink = Lch(if dark { 0.95 } else { 0.27 }, chroma.min(if dark { 0.025 } else { 0.07 }), hue);
    let quiet = Lch(if dark { 0.82 } else { 0.42 }, chroma.min(0.055), hue);
    let fill = Lch(if dark { 0.75 } else { 0.48 }, chroma.max(strength.min(0.13)), hue);

    let wall =
        Lch(if dark { 0.35 } else { 0.42 }, (strength * 0.9).min(if dark { 0.09 } else { 0.115 }), hue);
    let on_wall = to_rgb(Lch(0.965, chroma.min(0.025), hue));

    let near = |other: Hue| (other.hue - hue + 540.0).rem_euclid(360.0) - 180.0;
    let plain = if found.ground.is_some() && near(GOLD).abs() < 50.0 { BLUE } else { GOLD };
    let spark = found.spark.unwrap_or(plain);
    let light = spark.light.clamp(if dark { 0.76 } else { 0.72 }, 0.88);
    let bright = to_rgb(Lch(light, spark.chroma.clamp(0.12, 0.19), spark.hue));

    Look {
        ground: hex(ground),
        track: hex(track),
        ink: hex(readable(ink, &[(ground, 10.0), (track, 7.0)], away)),
        quiet: hex(readable(quiet, &[(ground, 7.0), (track, 5.0)], away)),
        fill: hex(readable(fill, &[(ground, 3.2), (track, 3.05)], away)),
        spark: hex(bright),
        on_spark: hex(readable(Lch(0.25, 0.05, spark.hue), &[(bright, 6.0)], -0.01)),
        wall: hex(readable(wall, &[(on_wall, 7.0)], -0.01)),
        on_wall: hex(on_wall),
    }
}

fn both(found: &Found) -> Colours {
    Colours { light: look(found, false), dark: look(found, true) }
}

/// The colours of a cover.
pub fn of_picture(picture: &RgbImage) -> Colours {
    both(&look_at(picture))
}

/// The hue of each colour an activity can have (docs/API.md). The last one is
/// a grey.
const SLOTS: [f64; 7] = [245.0, 45.0, 205.0, 85.0, 355.0, 150.0, 295.0];

fn of_hue(hue: Option<f64>) -> Colours {
    let ground = hue.map(|hue| Hue { hue, chroma: 0.085, light: 0.6 });
    both(&Found { ground, spark: None, tone: 0.5 })
}

/// The colours of a title without a cover.
pub fn of_activity(colour: i64) -> Colours {
    of_hue(usize::try_from(colour).ok().and_then(|slot| SLOTS.get(slot)).copied())
}

/// Michi's own, for every page but that of a title: grey ground, and blue for their time. app.css
/// begins with them.
pub fn own() -> Colours {
    Colours {
        light: Look {
            ground: "#e6eaef".into(),
            track: "#cbd3dc".into(),
            ink: "#13181e".into(),
            quiet: "#3d4753".into(),
            fill: "#095fb6".into(),
            spark: "#095fb6".into(),
            on_spark: "#ffffff".into(),
            wall: "#cfe0f3".into(),
            on_wall: "#0d2238".into(),
        },
        dark: Look {
            ground: "#121418".into(),
            track: "#363d47".into(),
            ink: "#f4f6f8".into(),
            quiet: "#b4bcc7".into(),
            fill: "#52b4ff".into(),
            spark: "#52b4ff".into(),
            on_spark: "#06243c".into(),
            wall: "#1f3a57".into(),
            on_wall: "#f1f6fb".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb as Pixel;

    fn read(colour: &str) -> Rgb {
        let part = |at: usize| u8::from_str_radix(&colour[at..at + 2], 16).unwrap();
        [part(1), part(3), part(5)]
    }

    /// What every cover has to keep, whatever is on it.
    fn keeps_its_word(name: &str, colours: &Colours) {
        for (dark, look) in [(false, &colours.light), (true, &colours.dark)] {
            for (what, one, other, least) in [
                ("ink on the ground", &look.ink, &look.ground, 10.0),
                ("ink on the track", &look.ink, &look.track, 7.0),
                ("quiet text", &look.quiet, &look.ground, 7.0),
                ("quiet text on the track", &look.quiet, &look.track, 5.0),
                ("what is filled", &look.fill, &look.ground, 3.2),
                ("what is filled on the track", &look.fill, &look.track, 3.0),
                ("text on the spark", &look.on_spark, &look.spark, 6.0),
                ("text on the wall", &look.on_wall, &look.wall, 7.0),
                ("today on the wall", &look.spark, &look.wall, 3.0),
            ] {
                let ratio = contrast(read(one), read(other));
                assert!(ratio >= least, "{name}, dark {dark}: {what} is {ratio:.2}:1 ({one} on {other})");
            }
            let light = to_lch(read(&look.ground)).0;
            assert!(if dark { light < 0.32 } else { light > 0.82 }, "{name}: the ground is {light:.2}");
        }
    }

    /// Stripes, each as wide as its number.
    fn stripes(all: &[(Rgb, u32)]) -> RgbImage {
        let width = all.iter().map(|stripe| stripe.1).sum();
        RgbImage::from_fn(width, 90, |x, _| {
            let mut end = 0;
            let stripe = all.iter().find(|stripe| {
                end += stripe.1;
                x < end
            });
            Pixel(stripe.unwrap().0)
        })
    }

    fn hue_of(colour: &str) -> f64 {
        to_lch(read(colour)).2
    }

    #[test]
    fn a_colour_comes_back_as_it_was() {
        for rgb in [[0, 0, 0], [255, 255, 255], [200, 30, 40], [12, 130, 250], [240, 220, 30]] {
            assert_eq!(to_rgb(to_lch(rgb)), rgb);
        }
        assert_eq!(contrast([0; 3], [255; 3]).round(), 21.0);
    }

    /// What someone sees of a colour: everything, or without one of the three
    /// kinds of cones (Machado, Oliveira and Fernandes, 2009).
    const SIGHT: [(&str, [[f64; 3]; 3]); 4] = [
        ("every colour", [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        (
            "no red",
            [
                [0.152286, 1.052583, -0.204868],
                [0.114503, 0.786281, 0.099216],
                [-0.003882, -0.048116, 1.051998],
            ],
        ),
        (
            "no green",
            [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.01182, 0.04294, 0.968881]],
        ),
        (
            "no blue",
            [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.3039]],
        ),
    ];

    fn seen(rgb: Rgb, eyes: &[[f64; 3]; 3]) -> [f64; 3] {
        let linear = rgb.map(|part| {
            let part = f64::from(part) / 255.0;
            if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        });
        let dull = eyes
            .map(|row| row.iter().zip(linear).map(|(share, part)| share * part).sum::<f64>().clamp(0.0, 1.0));
        let Lch(light, chroma, hue) = to_lch(dull.map(|part| {
            let part = if part <= 0.0031308 { part * 12.92 } else { 1.055 * part.powf(1.0 / 2.4) - 0.055 };
            (part * 255.0).round() as u8
        }));
        [light, chroma * hue.to_radians().cos(), chroma * hue.to_radians().sin()]
    }

    #[test]
    fn the_colours_of_charts_stay_apart_for_every_eye() {
        let css = include_str!("web/app.css");
        let of = |slot: usize| {
            let (_, rest) = css.split_once(&format!("--c{slot}: light-dark(")).unwrap();
            let (light, dark) = rest.split_once(')').unwrap().0.split_once(", ").unwrap();
            [read(light), read(dark)]
        };
        let all: Vec<_> = (0..8).map(of).collect();
        let Colours { light, dark } = own();
        // The second of each is a panel.
        for (look, grounds) in [[&light.ground, "#ffffff"], [&dark.ground, "#1e2228"]].into_iter().enumerate()
        {
            for one in 0..8 {
                for ground in grounds {
                    let ratio = contrast(all[one][look], read(ground));
                    assert!(ratio >= 3.0, "colour {one} in look {look} is {ratio:.2}:1 on {ground}");
                }
                for other in 0..one {
                    for (sight, eyes) in &SIGHT {
                        let [a, b] = [one, other].map(|slot| seen(all[slot][look], eyes));
                        let apart = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
                        assert!(
                            apart >= 0.085,
                            "colours {other} and {one} in look {look}, {sight}: {apart:.3} apart"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_cover_can_be_read_on() {
        let covers = [
            ("black", stripes(&[([0; 3], 60)])),
            ("white", stripes(&[([255; 3], 60)])),
            ("grey", stripes(&[([90; 3], 30), ([150; 3], 30)])),
            ("pale", stripes(&[([250, 240, 245], 50), ([240, 225, 235], 10)])),
            ("red", stripes(&[([200, 10, 20], 50), ([250, 250, 250], 10)])),
            ("yellow", stripes(&[([250, 220, 20], 60)])),
            ("green on black", stripes(&[([3, 5, 4], 50), ([20, 250, 60], 10)])),
            ("skin", stripes(&[([244, 210, 190], 40), ([120, 70, 50], 20)])),
            (
                "all at once",
                stripes(&[
                    ([230, 30, 30], 10),
                    ([240, 200, 20], 10),
                    ([30, 190, 60], 10),
                    ([20, 90, 230], 10),
                    ([190, 40, 210], 10),
                ]),
            ),
        ];
        for (name, cover) in covers {
            keeps_its_word(name, &of_picture(&cover));
        }
        // Each hue, strong and weak, light and dark.
        for hue in (0..360).step_by(10) {
            for (light, chroma) in [(0.3, 0.1), (0.6, 0.2), (0.6, 0.04), (0.85, 0.12)] {
                let rgb = to_rgb(Lch(light, chroma, f64::from(hue)));
                keeps_its_word(&format!("{light} {chroma} {hue}"), &of_picture(&stripes(&[(rgb, 60)])));
            }
        }
        for slot in 0..8 {
            keeps_its_word(&format!("activity {slot}"), &of_activity(slot));
        }
        keeps_its_word("Michi", &own());
    }

    #[test]
    fn the_page_is_the_sea_and_today_the_sunflowers() {
        let (sea, sunflowers) = ([20, 120, 200], [250, 190, 10]);
        let colours = of_picture(&stripes(&[(sea, 50), (sunflowers, 5), ([250; 3], 20)]));
        let near = |one: f64, other: f64| (one - other).abs() < 25.0;
        assert!(near(hue_of(&colours.light.ground), to_lch(sea).2), "{colours:?}");
        assert!(near(hue_of(&colours.dark.ground), to_lch(sea).2), "{colours:?}");
        assert!(near(hue_of(&colours.light.spark), to_lch(sunflowers).2), "{colours:?}");
    }

    #[test]
    fn skin_isnt_the_colour_of_a_page() {
        // More of the figure than of the sky behind it.
        let colours = of_picture(&stripes(&[([244, 210, 190], 34), ([70, 130, 220], 20), ([250; 3], 6)]));
        assert!((200.0..290.0).contains(&hue_of(&colours.light.ground)), "{colours:?}");
    }

    #[test]
    fn a_cover_without_colours_makes_a_grey_page() {
        for cover in [stripes(&[([0; 3], 50), ([200; 3], 10)]), stripes(&[([255; 3], 60)])] {
            let colours = of_picture(&cover);
            assert!(to_lch(read(&colours.light.ground)).1 < 0.01, "{colours:?}");
            assert!(
                (60.0..110.0).contains(&hue_of(&colours.light.spark)),
                "today is still gold: {colours:?}"
            );
        }
    }

    /// The page wears them until it knows better.
    #[test]
    fn the_style_sheet_begins_with_the_colours_of_michi() {
        let Colours { light, dark } = own();
        let style = include_str!("web/app.css");
        let grounds = format!("OWN = {{ light: \"{}\", dark: \"{}\" }}", light.ground, dark.ground);
        assert!(include_str!("web/theme.js").contains(&grounds), "theme.js needs {grounds}");
        let missing: Vec<String> = [
            ("ground", light.ground, dark.ground),
            ("track", light.track, dark.track),
            ("ink", light.ink, dark.ink),
            ("quiet", light.quiet, dark.quiet),
            ("fill", light.fill, dark.fill),
            ("spark", light.spark, dark.spark),
            ("on-spark", light.on_spark, dark.on_spark),
            ("wall", light.wall, dark.wall),
            ("on-wall", light.on_wall, dark.on_wall),
        ]
        .into_iter()
        .map(|(name, light, dark)| format!("  --{name}: light-dark({light}, {dark});"))
        .filter(|line| !style.contains(line))
        .collect();
        assert!(missing.is_empty(), "app.css has other colours than these:\n{}", missing.join("\n"));
    }
}
