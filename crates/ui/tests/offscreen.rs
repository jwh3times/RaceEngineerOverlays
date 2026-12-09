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
