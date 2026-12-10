//! Placement: where each widget goes, worked out from the layout and the
//! monitors connected now.
//!
//! [`place`] is a pure function, so it knows nothing of Win32: the runtime
//! enumerates the monitors, places the widgets, and builds one surface per
//! monitor that has a widget on it.

use std::fmt;

use reo_ui::Size;

/// The monitor a widget is placed on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MonitorName {
    /// Whichever monitor is the primary one.
    Primary,
    /// A monitor's device path from Windows' display configuration, compared
    /// without regard to ASCII case. It is built from the monitor's EDID and
    /// its connector, so identical monitors differ and it survives reboots.
    Path(String),
}

impl fmt::Display for MonitorName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MonitorName::Primary => f.write_str("primary"),
            MonitorName::Path(path) => f.write_str(path),
        }
    }
}

/// Where on its monitor a widget's box is pinned before its offset applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Centre,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// A widget's place in the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub monitor: MonitorName,
    pub anchor: Anchor,
    /// Added to the anchored position, in device-independent pixels: `x`
    /// rightward and `y` downward, so a negative `y` moves a widget up.
    pub offset: [f32; 2],
    /// The widget's own scale, on top of the monitor's.
    pub scale: f32,
}

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl PixelRect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }
}

/// A connected monitor, as Windows reports it. A spanned display, such as
/// NVIDIA Surround, is one monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// Its device path.
    pub path: String,
    pub primary: bool,
    /// Its rectangle on the virtual desktop.
    pub rect: PixelRect,
    /// Its Windows scaling: `1.0` at 100 %.
    pub scale: f32,
}

/// Where everything goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    /// One per monitor with at least one widget on it, in monitor order.
    pub surfaces: Vec<SurfacePlan>,
    /// The widgets left out because their monitor isn't connected, by their
    /// index in the layout.
    pub skipped: Vec<usize>,
}

/// A surface on one monitor: the smallest rectangle holding its widgets.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfacePlan {
    /// Its monitor, by index in the monitor list.
    pub monitor: usize,
    /// On the monitor, from the monitor's top-left corner.
    pub rect: PixelRect,
    /// Its widgets, in layout order.
    pub widgets: Vec<WidgetPlan>,
}

/// A widget placed on a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WidgetPlan {
    /// Its index in the layout.
    pub widget: usize,
    /// On the surface, from the surface's top-left corner.
    pub rect: PixelRect,
    /// What its device-independent pixels are multiplied by: the monitor's
    /// scaling times the widget's own.
    pub scale: f32,
}

/// Places each widget, given its place and its size in device-independent
/// pixels at scale 1, on the monitors connected now.
pub fn place(widgets: &[(Place, Size)], monitors: &[Monitor]) -> Placement {
    let mut placement = Placement::default();
    let mut on: Vec<Vec<WidgetPlan>> = vec![Vec::new(); monitors.len()];
    for (i, (place, size)) in widgets.iter().enumerate() {
        match find(&place.monitor, monitors) {
            Some(m) => on[m].push(WidgetPlan {
                widget: i,
                rect: anchored(place, *size, &monitors[m]),
                scale: monitors[m].scale * place.scale,
            }),
            None => placement.skipped.push(i),
        }
    }
    for (monitor, mut widgets) in on.into_iter().enumerate() {
        let Some(rect) = bounds(&widgets) else {
            continue;
        };
        for w in &mut widgets {
            w.rect.x -= rect.x;
            w.rect.y -= rect.y;
        }
        placement.surfaces.push(SurfacePlan {
            monitor,
            rect,
            widgets,
        });
    }
    placement
}

/// The monitor `name` names, by index.
fn find(name: &MonitorName, monitors: &[Monitor]) -> Option<usize> {
    monitors.iter().position(|m| match name {
        MonitorName::Primary => m.primary,
        MonitorName::Path(path) => m.path.eq_ignore_ascii_case(path),
    })
}

/// A widget's rectangle on `monitor`, from the monitor's top-left corner, in
/// whole pixels.
fn anchored(place: &Place, size: Size, monitor: &Monitor) -> PixelRect {
    let scale = monitor.scale * place.scale;
    let width = (size.width * scale).ceil() as i32;
    let height = (size.height * scale).ceil() as i32;
    let (across, down) = match place.anchor {
        Anchor::TopLeft => (Edge::Start, Edge::Start),
        Anchor::Top => (Edge::Middle, Edge::Start),
        Anchor::TopRight => (Edge::End, Edge::Start),
        Anchor::Left => (Edge::Start, Edge::Middle),
        Anchor::Centre => (Edge::Middle, Edge::Middle),
        Anchor::Right => (Edge::End, Edge::Middle),
        Anchor::BottomLeft => (Edge::Start, Edge::End),
        Anchor::Bottom => (Edge::Middle, Edge::End),
        Anchor::BottomRight => (Edge::End, Edge::End),
    };
    let x = across.at(monitor.rect.width, width) + place.offset[0] * monitor.scale;
    let y = down.at(monitor.rect.height, height) + place.offset[1] * monitor.scale;
    PixelRect::new(x.round() as i32, y.round() as i32, width, height)
}

/// Where along one side of a monitor a widget is pinned.
#[derive(Clone, Copy)]
enum Edge {
    Start,
    Middle,
    End,
}

impl Edge {
    /// Where a widget of `length` starts on a side of `side`.
    fn at(self, side: i32, length: i32) -> f32 {
        match self {
            Edge::Start => 0.0,
            Edge::Middle => (side - length) as f32 / 2.0,
            Edge::End => (side - length) as f32,
        }
    }
}

/// The smallest rectangle holding every widget, or `None` for none.
fn bounds(widgets: &[WidgetPlan]) -> Option<PixelRect> {
    let first = widgets.first()?.rect;
    let (mut left, mut top) = (first.x, first.y);
    let (mut right, mut bottom) = (first.right(), first.bottom());
    for w in &widgets[1..] {
        left = left.min(w.rect.x);
        top = top.min(w.rect.y);
        right = right.max(w.rect.right());
        bottom = bottom.max(w.rect.bottom());
    }
    Some(PixelRect::new(
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    ))
}
