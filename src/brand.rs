//! The footer monogram and the full title share the same two vector initials.

use rune::{Curve, Easing, El, Icon, Transition, Tx, el, icon, oklch, row};

use crate::state::SupremeCommanderState;
use crate::theme::Palette;

// A common 32-unit em, with the baseline at 25 and room for the p descender.
macro_rules! letter {
    ($name:ident, $path:literal) => {
        static $name: Icon = Icon {
            name: concat!("sc-letter-", stringify!($name)),
            view: 32.0,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="4.1" d=""#,
                $path,
                r#""/>"#
            ),
        };
    };
}

letter!(S, "M19 7H8a4.5 4.5 0 1 0 0 9h6a4.5 4.5 0 1 1 0 9H2");
letter!(C, "M20 7h-9a9 9 0 0 0 0 18h9");
letter!(U, "M2.5 12v7.5a5.5 5.5 0 0 0 11 0V12");
letter!(P, "M2.5 31V19a6 6 0 1 1 6 6h-6");
letter!(R, "M2.5 27V19a6 6 0 0 1 6-6H11");
letter!(E, "M14 25H8.5a6 6 0 1 1 6-6H2.5");
letter!(M, "M2.5 27v-9a5 5 0 0 1 10 0v9m0-9a5 5 0 0 1 10 0v9");
letter!(O, "M2.5 19a6 6 0 1 1 12 0a6 6 0 1 1-12 0");
letter!(A, "M14.5 27v-8a6 6 0 1 0-6 6h6");
letter!(N, "M2.5 27v-8.5a5.5 5.5 0 0 1 11 0V27");
letter!(D, "M14.5 5v14a6 6 0 1 1-6-6h6");

const TITLE_SCALE: f32 = 1.8;

fn initials(expanded: bool, dark: bool, p: &Palette) -> El {
    let (scale, width, c_start, duration) = if expanded {
        (TITLE_SCALE, 326.0, 145.0, 0.42)
    } else {
        (0.6, 41.0, 21.0, 0.32)
    };
    let initial = |glyph: &'static Icon, x: f32| {
        icon(glyph, 32.0 * scale)
            .absolute(x * scale, 0.0)
            .color(if dark { oklch(0.911, 0.167, 98.0) } else { p.text })
            .matched(glyph.name)
            .matched_motion(Curve::tween(duration, Easing::EASE_IN_OUT))
    };
    el().size(width * scale, 32.0 * scale)
        .child(initial(&S, 0.0))
        .child(initial(&C, c_start))
}

pub fn button(height: f32, dark: bool, p: &Palette) -> El {
    el().key("sc-monogram")
        .role("button")
        .label("Show Supreme Commander")
        .hit()
        .size(36.0, 28.0)
        .radius(7.0)
        .hover(p.row_hover)
        .center()
        .child(initials(false, dark, p))
        .on_press_tx(move |s: &mut SupremeCommanderState, tx: &mut Tx| {
            s.wordmark_height = Some(height);
            s.query.focused = false;
            tx.blur();
            tx.animated();
        })
}

pub fn wordmark(height: f32, dark: bool, p: &Palette) -> El {
    let mut title = initials(true, dark, p);

    // Optical spacing. Let each word unfurl behind its travelling initial.
    let supreme = [(&U, 22), (&P, 40), (&R, 59), (&E, 71), (&M, 90), (&E, 117)];
    let commander = [
        (&O, 167), (&M, 186), (&M, 213), (&A, 240), (&N, 259), (&D, 277), (&E, 296), (&R, 315),
    ];
    for word in [&supreme[..], &commander[..]] {
        for (i, &(glyph, x)) in word.iter().enumerate() {
            title = title.child(
                icon(glyph, 32.0 * TITLE_SCALE)
                    .color(p.text)
                    .absolute(x as f32 * TITLE_SCALE, 0.0)
                    .transition(Transition::offset(0.0, 12.0).combined(Transition::opacity()))
                    .transition_motion(
                        Curve::tween(0.26, Easing::EASE_OUT),
                        Curve::tween(0.13, Easing::EASE_IN),
                    )
                    .enter_delay(0.27 + i as f32 * 0.022),
            );
        }
    }

    row()
        .key("sc-wordmark")
        .role("button")
        .label("Supreme Commander — return to search")
        .hit()
        .w_full()
        .h(height - 1.0)
        .center()
        .child(title)
        .on_press_tx(SupremeCommanderState::return_to_search)
}
