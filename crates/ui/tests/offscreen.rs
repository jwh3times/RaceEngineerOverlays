//! The canvas, drawn offscreen on Direct2D's software device (WARP) and read
//! back pixel by pixel. Colours are straight alpha going in and premultiplied
//! coming out.

#![cfg(windows)]

use reo_ui::{Align, Offscreen, Rect, Rgba, Style, Text};

const W: u32 = 64;
const H: u32 = 32;

fn at(px: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
    px[(y * W + x) as usize]
}

fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2)
}

#[test]
fn fills_with_premultiplied_alpha_and_leaves_the_rest_transparent() {
    let mut off = Offscreen::new(W, H).unwrap();
    let half_red = Rgba::hex(0xFF0000).alpha(0.5);
    off.draw(&Style::default(), |c| {
        c.fill_rect(Rect::new(0.0, 0.0, 16.0, 16.0), half_red);
        Ok(())
    })
    .unwrap();
    let px = off.pixels().unwrap();
    assert!(
        near(at(&px, 8, 8), [128, 0, 0, 128]),
        "got {:?}",
        at(&px, 8, 8)
    );
    assert_eq!(at(&px, 40, 24), [0, 0, 0, 0]);
}

#[test]
fn place_moves_and_scales_what_follows() {
    let mut off = Offscreen::new(W, H).unwrap();
    off.draw(&Style::default(), |c| {
        c.place(32.0, 8.0, 2.0);
        c.fill_rect(Rect::new(0.0, 0.0, 8.0, 8.0), Rgba::hex(0x00FF00));
        Ok(())
    })
    .unwrap();
    let px = off.pixels().unwrap();
    // An 8 x 8 square at (0, 0), drawn at (32, 8) twice the size: 32..48, 8..24.
    assert!(near(at(&px, 33, 9), [0, 255, 0, 255]));
    assert!(near(at(&px, 47, 23), [0, 255, 0, 255]));
    assert_eq!(at(&px, 31, 9)[3], 0, "nothing left of the placed square");
    assert_eq!(
        at(&px, 49, 23)[3],
        0,
        "nothing right of it: it was scaled, not just moved"
    );
}

#[test]
fn draws_text_and_draws_nothing_for_empty_text() {
    let text = Text {
        size: 15.0,
        align: Align::Leading,
    };
    let white = Rgba::hex(0xFFFFFF);
    let lit = |s: &str| {
        let mut off = Offscreen::new(W, H).unwrap();
        off.draw(&Style::default(), |c| {
            c.text(s, Rect::new(0.0, 0.0, W as f32, H as f32), text, white)
        })
        .unwrap();
        off.pixels().unwrap().iter().filter(|p| p[3] > 128).count()
    };
    assert!(lit("88") > 10, "text lights pixels");
    assert_eq!(lit(""), 0);
}

/// Pixels lit (more than half opaque), and the rightmost lit column.
fn lit(px: &[[u8; 4]]) -> (usize, Option<u32>) {
    let on: Vec<u32> = (0..px.len() as u32)
        .filter(|&i| px[i as usize][3] > 128)
        .map(|i| i % W)
        .collect();
    (on.len(), on.iter().copied().max())
}

#[test]
fn text_redrawn_in_the_same_box_shows_its_new_value() {
    let text = Text {
        size: 15.0,
        align: Align::Leading,
    };
    let white = Rgba::hex(0xFFFFFF);
    let cell = Rect::new(0.0, 0.0, W as f32, H as f32);
    let mut off = Offscreen::new(W, H).unwrap();
    let mut lit_by = |s: &str| {
        off.draw(&Style::default(), |c| c.text(s, cell, text, white))
            .unwrap();
        lit(&off.pixels().unwrap()).0
    };
    let one = lit_by("1");
    let eight = lit_by("8");
    assert!(eight > one, "8 lights more than 1: {eight} vs {one}");
    assert_eq!(lit_by("1"), one, "and back to 1");
}

#[test]
fn the_same_text_in_a_narrower_box_is_laid_out_for_that_box() {
    let text = Text {
        size: 15.0,
        align: Align::Trailing,
    };
    let white = Rgba::hex(0xFFFFFF);
    let mut off = Offscreen::new(W, H).unwrap();
    let mut right_edge = |width: f32| {
        off.draw(&Style::default(), |c| {
            c.text("1", Rect::new(0.0, 0.0, width, H as f32), text, white)
        })
        .unwrap();
        lit(&off.pixels().unwrap()).1.unwrap()
    };
    let wide = right_edge(W as f32);
    let narrow = right_edge(W as f32 / 2.0);
    assert!(
        narrow + 16 < wide,
        "trailing text ends at its box's right edge: {narrow} vs {wide}"
    );
}

#[test]
fn strokes_a_rounded_outline_and_leaves_its_inside_empty() {
    let mut off = Offscreen::new(W, H).unwrap();
    off.draw(&Style::default(), |c| {
        c.stroke_rounded_rect(
            Rect::new(4.5, 4.5, 40.0, 20.0),
            2.0,
            1.0,
            Rgba::hex(0x00FF00),
        );
        Ok(())
    })
    .unwrap();
    let px = off.pixels().unwrap();
    assert!(near(at(&px, 20, 4), [0, 255, 0, 255]), "the top edge");
    assert_eq!(at(&px, 20, 14)[3], 0, "nothing inside");
}

/// Draws `s` across the whole target, in one pass.
fn draw_text(off: &mut Offscreen, s: &str) {
    let text = Text {
        size: 15.0,
        align: Align::Leading,
    };
    let cell = Rect::new(0.0, 0.0, W as f32, H as f32);
    off.draw(&Style::default(), |c| {
        c.text(s, cell, text, Rgba::hex(0xFFFFFF))
    })
    .unwrap();
}

#[test]
fn redrawing_the_same_text_lays_it_out_once() {
    let mut off = Offscreen::new(W, H).unwrap();
    draw_text(&mut off, "12.3");
    let made = off.text_layouts_made();
    for _ in 0..5 {
        draw_text(&mut off, "12.3");
    }
    assert_eq!(
        off.text_layouts_made(),
        made,
        "the same text in the same box"
    );
    draw_text(&mut off, "12.4");
    assert_eq!(off.text_layouts_made(), made + 1, "a new text is laid out");
}

#[test]
fn text_on_one_surface_stays_laid_out_while_others_draw_between_its_passes() {
    // The render thread draws each monitor's surface in its own pass with one
    // set of devices. Here three take turns: two show fixed text, and one a
    // clock that changes every pass.
    let mut off = Offscreen::new(W, H).unwrap();
    let mut clock = 0;
    let mut round = |off: &mut Offscreen| {
        draw_text(off, "LEFT");
        draw_text(off, "RIGHT");
        clock += 1;
        draw_text(off, &format!("{clock}"));
    };
    round(&mut off);
    round(&mut off);
    let made = off.text_layouts_made();
    // More clock values than the cache holds (512), so it fills and has to
    // give up the texts drawn longest ago: old clock values, never the
    // surfaces' fixed text.
    const ROUNDS: u64 = 600;
    for _ in 0..ROUNDS {
        round(&mut off);
    }
    assert_eq!(
        off.text_layouts_made(),
        made + ROUNDS,
        "only the clock's new texts are laid out"
    );
}

/// The pixels of `s` drawn in `family`, otherwise in the default style.
fn drawn_in(family: &str, s: &str) -> Vec<[u8; 4]> {
    let mut style = Style::default();
    style.font.family = family.into();
    let text = Text {
        size: 15.0,
        align: Align::Leading,
    };
    let mut off = Offscreen::new(W, H).unwrap();
    off.draw(&style, |c| {
        c.text(
            s,
            Rect::new(0.0, 0.0, W as f32, H as f32),
            text,
            Rgba::hex(0xFFFFFF),
        )
    })
    .unwrap();
    off.pixels().unwrap()
}

#[test]
fn an_installed_font_is_drawn_in() {
    // Arial, which every Windows has, Server included.
    let mut off = Offscreen::new(W, H).unwrap();
    let mut style = Style::default();
    style.font.family = "Arial".into();
    off.draw(&style, |_| Ok(())).unwrap();
    assert_eq!(off.font_family(), "Arial");
}

#[test]
fn a_font_that_is_not_installed_falls_back_to_segoe_ui() {
    let s = "Rg 1:08.4";
    let mut off = Offscreen::new(W, H).unwrap();
    let mut style = Style::default();
    style.font.family = "reo test: no such font".into();
    off.draw(&style, |_| Ok(())).unwrap();
    assert_eq!(off.font_family(), "Segoe UI");
    assert_eq!(
        drawn_in("reo test: no such font", s),
        drawn_in("Segoe UI", s),
        "drawn as Segoe UI draws it"
    );
}
