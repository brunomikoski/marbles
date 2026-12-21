use crate::draw::Rgba;

const LIGHT_BAR: f32 = 0.6;
const LIGHT_RAISE: f32 = 0.04;
const LIGHTEST: f32 = 0.985;
const SINK_FLOOR: f32 = 0.3;
const SINK: f32 = 0.13;
const RAISE: f32 = 0.075;
const KEEP_CHROMA: f32 = 0.9;

pub fn marble(bar: Rgba) -> Rgba {
    let (l, a, b) = oklab(bar);
    let chroma = a.hypot(b) * KEEP_CHROMA;
    let hue = b.atan2(a);
    srgb_within(lightness(l), chroma, hue)
}

fn lightness(bar: f32) -> f32 {
    if bar > LIGHT_BAR {
        return (bar + LIGHT_RAISE).min(LIGHTEST);
    }
    if bar < SINK_FLOOR {
        return bar + RAISE;
    }
    bar - SINK
}

fn srgb_within(l: f32, chroma: f32, hue: f32) -> Rgba {
    let mut chroma = chroma;
    for _ in 0..64 {
        let [r, g, b] = linear_from_oklab(l, chroma * hue.cos(), chroma * hue.sin());
        if [r, g, b].iter().all(|c| (0.0..=1.0).contains(c)) {
            return Rgba(encode(r), encode(g), encode(b), 1.0);
        }
        chroma *= 0.92;
    }
    let [r, g, b] = linear_from_oklab(l, 0.0, 0.0);
    Rgba(encode(r.clamp(0.0, 1.0)), encode(g.clamp(0.0, 1.0)), encode(b.clamp(0.0, 1.0)), 1.0)
}

fn oklab(c: Rgba) -> (f32, f32, f32) {
    let (r, g, b) = (decode(c.0), decode(c.1), decode(c.2));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    (
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    )
}

fn linear_from_oklab(l: f32, a: f32, b: f32) -> [f32; 3] {
    let lp = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let mp = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let sp = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * lp - 3.307_711_6 * mp + 0.230_969_94 * sp,
        -1.268_438 * lp + 2.609_757_4 * mp - 0.341_319_38 * sp,
        -0.004_196_086_3 * lp - 0.703_418_6 * mp + 1.707_614_7 * sp,
    ]
}

fn decode(c: f32) -> f32 {
    if c <= 0.040_45 {
        return c / 12.92;
    }
    ((c + 0.055) / 1.055).powf(2.4)
}

fn encode(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        return c * 12.92;
    }
    1.055 * c.powf(1.0 / 2.4) - 0.055
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 1.0);
    const BLACK: Rgba = Rgba(0.0, 0.0, 0.0, 1.0);

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let luminance = |c: Rgba| 0.2126 * decode(c.0) + 0.7152 * decode(c.1) + 0.0722 * decode(c.2);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn hex(rgb: u32) -> Rgba {
        let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
        Rgba(channel(16), channel(8), channel(0), 1.0)
    }

    fn hue(c: Rgba) -> f32 {
        let (_, a, b) = oklab(c);
        b.atan2(a)
    }

    const ACCENT_BARS: [u32; 6] = [0x003e92, 0x8e0000, 0x005e2e, 0x6b2b8a, 0x7a4100, 0x3a3a3a];

    #[test]
    fn oklab_comes_back_to_the_same_colour() {
        for rgb in [0x003e92, 0xeeeeee, 0x202020, 0xff9f0a] {
            let colour = hex(rgb);
            let (l, a, b) = oklab(colour);
            let [r, g, bl] = linear_from_oklab(l, a, b);
            let back = Rgba(encode(r), encode(g), encode(bl), 1.0);
            for (x, y) in [(colour.0, back.0), (colour.1, back.1), (colour.2, back.2)] {
                assert!((x - y).abs() < 1e-3, "{rgb:06x}: {colour:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn an_accent_taskbar_gets_a_deeper_shade_of_its_own_colour() {
        for rgb in ACCENT_BARS {
            let bar = hex(rgb);
            let marble = marble(bar);
            assert!((oklab(bar).0 - oklab(marble).0 - SINK).abs() < 0.01, "{rgb:06x} sinks by {SINK}: {marble:?}");
            if oklab(bar).1.hypot(oklab(bar).2) > 0.03 {
                assert!((hue(bar) - hue(marble)).abs() < 0.08, "{rgb:06x} keeps its hue: {marble:?}");
            }
        }
    }

    #[test]
    fn a_plain_dark_taskbar_gets_a_lighter_grey_marble() {
        let bar = hex(0x202020);
        let marble = marble(bar);
        assert!(oklab(marble).0 > oklab(bar).0 + 0.07, "{marble:?}");
        assert!((marble.0 - marble.2).abs() < 0.01, "it stays grey: {marble:?}");
    }

    #[test]
    fn a_light_taskbar_gets_a_marble_a_step_whiter() {
        let bar = hex(0xeeeeee);
        let marble = marble(bar);
        assert!(oklab(marble).0 > oklab(bar).0, "{marble:?}");
        assert!(marble.0 <= 1.0, "{marble:?}");
    }

    #[test]
    fn text_reads_on_every_marble() {
        use crate::island::{INK2, INK3, LIGHT_INK2, LIGHT_INK3};
        let check = |paper: Rgba, ink: Rgba| {
            let blend = |bg: f32, fg: f32| bg + (fg - bg) * ink.3;
            let letter = Rgba(blend(paper.0, ink.0), blend(paper.1, ink.1), blend(paper.2, ink.2), 1.0);
            assert!(contrast(letter, paper) >= 4.5, "{ink:?} on {paper:?}: {}", contrast(letter, paper));
        };
        check(hex(0xdadada), crate::weather_art::sky_accent(crate::status::Sky::Rain, true));
        check(hex(0x3e3e3e), crate::weather_art::sky_accent(crate::status::Sky::Rain, false));
        for ink in [INK2, INK3] {
            check(hex(0x3e3e3e), ink);
            check(hex(0x142e54), ink);
        }
        for ink in [LIGHT_INK2, LIGHT_INK3] {
            check(hex(0xe1e1e1), ink);
            check(hex(0xfafafa), ink);
        }
        for rgb in ACCENT_BARS.into_iter().chain([0x202020, 0x101010]) {
            let marble = marble(hex(rgb));
            assert!(contrast(WHITE, marble) >= 7.0, "white on the marble for {rgb:06x}: {}", contrast(WHITE, marble));
        }
        let marble = marble(hex(0xeeeeee));
        assert!(contrast(BLACK, marble) >= 7.0, "black on the light marble: {}", contrast(BLACK, marble));
    }

    #[test]
    fn every_marble_stands_apart_from_its_taskbar() {
        for rgb in ACCENT_BARS.into_iter().chain([0x202020, 0xeeeeee]) {
            let bar = hex(rgb);
            assert!(contrast(bar, marble(bar)) >= 1.08, "{rgb:06x}: {}", contrast(bar, marble(bar)));
        }
    }

    #[test]
    fn a_vivid_taskbar_still_gives_a_colour_the_screen_can_show() {
        for rgb in [0xff0000, 0x00ff00, 0x0000ff, 0xff00ff] {
            let marble = marble(hex(rgb));
            for channel in [marble.0, marble.1, marble.2] {
                assert!((0.0..=1.0).contains(&channel), "{rgb:06x}: {marble:?}");
            }
        }
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn every_taskbar_colour_produces_valid_srgb(r in any::<u8>(), g in any::<u8>(), b in any::<u8>()) {
                let out = marble(Rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0));
                for channel in [out.0, out.1, out.2] {
                    prop_assert!(channel.is_finite() && (0.0..=1.0).contains(&channel), "{r},{g},{b} -> {out:?}");
                }
                prop_assert_eq!(out.3, 1.0);
            }
        }
    }
}
