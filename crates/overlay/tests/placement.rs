//! Placement over made-up monitor lists: anchors, scaling, monitor identity,
//! missing monitors and spanned displays.

use reo_overlay::place::{
    Anchor, Monitor, MonitorName, PixelRect, Place, Placement, SurfacePlan, WidgetPlan, place,
};
use reo_ui::Size;

const RELATIVE: Size = Size {
    width: 352.0,
    height: 195.0,
};

fn monitor(path: &str, primary: bool, rect: PixelRect, scale: f32) -> Monitor {
    Monitor {
        path: path.into(),
        primary,
        rect,
        scale,
    }
}

/// One 2560×1440 monitor at 100 %, the primary.
fn single() -> Vec<Monitor> {
    vec![monitor(
        "\\\\?\\DISPLAY#GSM5B7F#centre",
        true,
        PixelRect::new(0, 0, 2560, 1440),
        1.0,
    )]
}

fn at(monitor: MonitorName, anchor: Anchor, offset: [f32; 2]) -> Place {
    Place {
        monitor,
        anchor,
        offset,
        scale: 1.0,
    }
}

/// The single surface's rectangle on its monitor.
fn only_surface(p: &Placement) -> &SurfacePlan {
    assert_eq!(p.surfaces.len(), 1, "{p:?}");
    &p.surfaces[0]
}

#[test]
fn top_left_with_an_offset_moves_right_and_down() {
    let p = place(
        &[(
            at(MonitorName::Primary, Anchor::TopLeft, [20.0, 30.0]),
            RELATIVE,
        )],
        &single(),
    );
    let s = only_surface(&p);
    assert_eq!(s.monitor, 0);
    assert_eq!(s.rect, PixelRect::new(20, 30, 352, 195));
    assert_eq!(
        s.widgets,
        vec![WidgetPlan {
            widget: 0,
            rect: PixelRect::new(0, 0, 352, 195),
            scale: 1.0,
        }]
    );
    assert!(p.skipped.is_empty());
}

#[test]
fn each_anchor_pins_the_widget_then_the_offset_moves_it() {
    let size = Size {
        width: 300.0,
        height: 200.0,
    };
    // On 2560×1440, a 300×200 box starts at 0, 1130 or 2260 across and at
    // 0, 620 or 1240 down; the offset then moves it 10 right and 20 up.
    let expected = [
        (Anchor::TopLeft, 10, -20),
        (Anchor::Top, 1140, -20),
        (Anchor::TopRight, 2270, -20),
        (Anchor::Left, 10, 600),
        (Anchor::Centre, 1140, 600),
        (Anchor::Right, 2270, 600),
        (Anchor::BottomLeft, 10, 1220),
        (Anchor::Bottom, 1140, 1220),
        (Anchor::BottomRight, 2270, 1220),
    ];
    for (anchor, x, y) in expected {
        let p = place(
            &[(at(MonitorName::Primary, anchor, [10.0, -20.0]), size)],
            &single(),
        );
        assert_eq!(
            only_surface(&p).rect,
            PixelRect::new(x, y, 300, 200),
            "{anchor:?}"
        );
    }
}

#[test]
fn sizes_follow_the_monitor_scaling_and_the_widget_scale() {
    // A 4K monitor at 150 %: the 352×195 box is 528×293 there, and the
    // offset is 30 left and 60 up.
    let monitors = [monitor("4k", true, PixelRect::new(0, 0, 3840, 2160), 1.5)];
    let p = place(
        &[(
            at(MonitorName::Primary, Anchor::BottomRight, [-20.0, -40.0]),
            RELATIVE,
        )],
        &monitors,
    );
    let s = only_surface(&p);
    assert_eq!(s.rect, PixelRect::new(3282, 1807, 528, 293));
    assert_eq!(s.widgets[0].scale, 1.5);

    // The widget's own scale grows its box but not its offset.
    let mut bigger = at(MonitorName::Primary, Anchor::TopLeft, [10.0, 10.0]);
    bigger.scale = 2.0;
    let p = place(&[(bigger, RELATIVE)], &monitors);
    let s = only_surface(&p);
    assert_eq!(s.rect, PixelRect::new(15, 15, 1056, 585));
    assert_eq!(s.widgets[0].scale, 3.0);
}

/// Three identical 2560×1440 monitors side by side, told apart only by the
/// instance in their device paths. The centre one, listed second, is the
/// primary.
fn triple() -> Vec<Monitor> {
    vec![
        monitor(
            "\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4352",
            false,
            PixelRect::new(-2560, 0, 2560, 1440),
            1.0,
        ),
        monitor(
            "\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4353",
            true,
            PixelRect::new(0, 0, 2560, 1440),
            1.0,
        ),
        monitor(
            "\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4354",
            false,
            PixelRect::new(2560, 0, 2560, 1440),
            1.0,
        ),
    ]
}

#[test]
fn primary_names_whichever_monitor_is_primary() {
    let p = place(
        &[(
            at(MonitorName::Primary, Anchor::TopLeft, [0.0, 0.0]),
            RELATIVE,
        )],
        &triple(),
    );
    assert_eq!(only_surface(&p).monitor, 1);
}

#[test]
fn identical_monitors_are_told_apart_by_their_device_path() {
    let left = MonitorName::Path("\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4352".into());
    // Matched without regard to case, as a hand-typed path may differ.
    let right = MonitorName::Path("\\\\?\\display#gsm5b7f#5&1A2B3C&0&uid4354".into());
    let p = place(
        &[
            (at(right, Anchor::TopLeft, [0.0, 0.0]), RELATIVE),
            (at(left, Anchor::TopLeft, [0.0, 0.0]), RELATIVE),
        ],
        &triple(),
    );
    // Surfaces come in monitor order; the centre monitor has no widget, so
    // no surface.
    let monitors: Vec<_> = p.surfaces.iter().map(|s| s.monitor).collect();
    assert_eq!(monitors, vec![0, 2]);
    assert_eq!(p.surfaces[0].widgets[0].widget, 1);
    assert_eq!(p.surfaces[1].widgets[0].widget, 0);
}

#[test]
fn a_missing_monitor_skips_its_widgets_until_it_returns() {
    let side = MonitorName::Path("\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4354".into());
    let layout = [
        (at(MonitorName::Primary, Anchor::Top, [0.0, 0.0]), RELATIVE),
        (at(side, Anchor::TopLeft, [0.0, 0.0]), RELATIVE),
    ];

    let mut unplugged = triple();
    unplugged.remove(2);
    let p = place(&layout, &unplugged);
    assert_eq!(p.skipped, vec![1]);
    let placed: Vec<_> = p
        .surfaces
        .iter()
        .flat_map(|s| s.widgets.iter().map(|w| w.widget))
        .collect();
    assert_eq!(placed, vec![0]);

    let p = place(&layout, &triple());
    assert!(p.skipped.is_empty());
    assert_eq!(p.surfaces.len(), 2);
    assert_eq!(p.surfaces[1].monitor, 2);
    assert_eq!(p.surfaces[1].widgets[0].widget, 1);
}

#[test]
fn a_surface_is_the_smallest_rectangle_holding_its_widgets() {
    let p = place(
        &[
            (
                at(MonitorName::Primary, Anchor::Left, [100.0, 0.0]),
                RELATIVE,
            ),
            (
                at(MonitorName::Primary, Anchor::Bottom, [0.0, -50.0]),
                RELATIVE,
            ),
        ],
        &single(),
    );
    let s = only_surface(&p);
    // Left: 100 across, 623 down (622.5 rounded). Bottom: 1104 across, 1195
    // down.
    assert_eq!(s.rect, PixelRect::new(100, 623, 1356, 767));
    let rects: Vec<_> = s.widgets.iter().map(|w| w.rect).collect();
    assert_eq!(
        rects,
        vec![
            PixelRect::new(0, 0, 352, 195),
            PixelRect::new(1004, 572, 352, 195),
        ]
    );
}

#[test]
fn a_surround_span_is_one_wide_monitor() {
    let span = [monitor(
        "\\\\?\\DISPLAY#NVS0000#surround",
        true,
        PixelRect::new(0, 0, 7680, 1440),
        1.0,
    )];
    let p = place(
        &[(at(MonitorName::Primary, Anchor::Top, [0.0, 0.0]), RELATIVE)],
        &span,
    );
    assert_eq!(only_surface(&p).rect, PixelRect::new(3664, 0, 352, 195));
}

#[test]
fn half_a_pixel_rounds_away_from_the_anchor_edge() {
    // A 353-wide box centred on 2560 starts at 1103.5, drawn from 1104.
    let odd = Size {
        width: 353.0,
        height: 195.0,
    };
    let p = place(
        &[(at(MonitorName::Primary, Anchor::Top, [0.0, 0.0]), odd)],
        &single(),
    );
    assert_eq!(only_surface(&p).rect, PixelRect::new(1104, 0, 353, 195));
}
