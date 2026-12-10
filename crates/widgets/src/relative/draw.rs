//! How Relative draws its view: the timing slab of #64's prototype. Every
//! colour, size and column comes from the style table.

use reo_service::Snapshot;
use reo_ui::{Align, Canvas, Rect, RelativeColumn, Result, Rgba, Size, Style, Text, Widget};

use super::{Laps, Relative, Row};

/// Where each column sits across a row, from the slab's left edge: `x` and
/// width, by [`slot`]. A column not in the style's list has no width.
struct Columns([(f32, f32); 6]);

fn slot(c: RelativeColumn) -> usize {
    match c {
        RelativeColumn::ClassPosition => 0,
        RelativeColumn::Number => 1,
        RelativeColumn::Name => 2,
        RelativeColumn::License => 3,
        RelativeColumn::Rating => 4,
        RelativeColumn::Time => 5,
    }
}

impl Columns {
    /// Lays out `style`'s columns left to right, after the driver's bar. The
    /// name takes whatever width the others leave.
    fn new(style: &Style) -> Self {
        let m = &style.metrics;
        let fixed = |c: RelativeColumn| match c {
            RelativeColumn::ClassPosition => m.class_position_width,
            RelativeColumn::Number => m.number_width,
            RelativeColumn::Name => 0.0,
            RelativeColumn::License => m.license_width,
            RelativeColumn::Rating => m.rating_width,
            RelativeColumn::Time => m.time_width,
        };
        let columns = &style.relative.columns;
        let left = m.pad_x + m.driver_bar;
        let inner = m.width - m.pad_x - left;
        let gaps = columns.len().saturating_sub(1) as f32 * m.column_spacing;
        let name = (inner - gaps - columns.iter().map(|&c| fixed(c)).sum::<f32>()).max(0.0);
        let mut out = [(0.0, 0.0); 6];
        let mut x = left;
        for &c in columns {
            let w = if c == RelativeColumn::Name {
                name
            } else {
                fixed(c)
            };
            out[slot(c)] = (x, w);
            x += w + m.column_spacing;
        }
        Self(out)
    }

    /// Column `c` of a row at `y`, or `None` when the style doesn't show it.
    fn at(&self, c: RelativeColumn, y: f32, h: f32) -> Option<Rect> {
        let (x, w) = self.0[slot(c)];
        (w > 0.0).then(|| Rect::new(x, y, w, h))
    }
}

impl Widget<Snapshot> for Relative {
    fn update(&mut self, snapshot: &Snapshot) -> bool {
        Relative::update(self, snapshot)
    }

    fn visible(&self) -> bool {
        self.view().is_some()
    }

    fn size(&self, style: &Style) -> Size {
        let m = &style.metrics;
        Size {
            width: m.width,
            height: m.header_height + self.max_rows() as f32 * m.row_height,
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) -> Result<()> {
        let Some(view) = self.view() else {
            return Ok(());
        };
        let style = canvas.style();
        let m = &style.metrics;
        let c = &style.colors;
        let rows = view.rows();
        let slab = Rect::new(
            0.0,
            0.0,
            m.width,
            m.header_height + rows.len() as f32 * m.row_height,
        );
        canvas.fill_rounded_rect(slab, m.corner_radius, c.background);

        let header = Rect::new(m.pad_x, 0.0, m.width - 2.0 * m.pad_x, m.header_height);
        let small = |align| Text {
            size: style.font.small_size,
            align,
        };
        shadowed(canvas, "RELATIVE", header, small(Align::Leading), c.muted)?;
        shadowed(
            canvas,
            view.header(),
            header,
            small(Align::Trailing),
            c.muted,
        )?;
        canvas.fill_rect(
            Rect::new(0.0, m.header_height - 1.0, m.width, 1.0),
            c.header_rule,
        );

        let columns = Columns::new(style);
        for (n, row) in rows.iter().enumerate() {
            let y = m.header_height + n as f32 * m.row_height;
            draw_row(canvas, &columns, row, n, y)?;
        }
        Ok(())
    }
}

/// Draws `s` over its shadow.
fn shadowed(canvas: &mut Canvas<'_>, s: &str, r: Rect, text: Text, c: Rgba) -> Result<()> {
    let style = canvas.style();
    let d = style.metrics.shadow_offset;
    let shadow = Rect::new(r.x + d, r.y + d, r.width, r.height);
    canvas.text(s, shadow, text, style.colors.shadow.fade(c.a))?;
    canvas.text(s, r, text, c)
}

/// Row `n` of the slab, at `y`.
fn draw_row(canvas: &mut Canvas<'_>, columns: &Columns, row: &Row, n: usize, y: f32) -> Result<()> {
    let style = canvas.style();
    let m = &style.metrics;
    let c = &style.colors;
    let h = m.row_height;
    // A car in the pits is drawn faded, all but the slab behind it.
    let opacity = if row.in_pits() { c.pit_opacity } else { 1.0 };
    let class = row.class_color().map(Rgba::hex);

    if row.is_driver() {
        canvas.fill_rect(Rect::new(0.0, y, m.width, h), c.driver_band);
        canvas.fill_rect(Rect::new(0.0, y, m.driver_bar, h), c.driver_bar);
    } else {
        if n % 2 == 1 {
            canvas.fill_rect(Rect::new(0.0, y, m.width, h), c.row_alternate);
        }
        if let Some(class) = class {
            canvas.fill_rect(Rect::new(0.0, y, m.class_bar, h), class.fade(opacity));
        }
    }

    let text = |size, align| Text { size, align };
    let main = |align| text(style.font.size, align);
    let small = text(style.font.small_size, Align::Center);
    let chip = |r: Rect| {
        Rect::new(
            r.x,
            r.y + (r.height - m.chip_height) / 2.0,
            r.width,
            m.chip_height,
        )
    };

    if let Some(r) = columns.at(RelativeColumn::ClassPosition, y, h) {
        let s = row.class_position();
        shadowed(canvas, s, r, main(Align::Trailing), c.muted.fade(opacity))?;
    }
    if let Some(r) = columns.at(RelativeColumn::Number, y, h) {
        let color = class.unwrap_or(c.text).fade(opacity);
        shadowed(canvas, row.number(), r, main(Align::Center), color)?;
    }
    if let Some(mut r) = columns.at(RelativeColumn::Name, y, h) {
        if row.in_pits() {
            r.width = (r.width - m.pit_tag_width - m.column_spacing).max(0.0);
            let tag = chip(Rect::new(
                r.right() + m.column_spacing,
                y,
                m.pit_tag_width,
                h,
            ));
            // The outline's 1 px line sits on whole pixels.
            let outline = Rect::new(tag.x + 0.5, tag.y + 0.5, tag.width - 1.0, tag.height - 1.0);
            canvas.stroke_rounded_rect(outline, m.chip_radius, 1.0, c.muted.fade(opacity));
            canvas.text("PIT", tag, small, c.text.fade(opacity))?;
        }
        let color = match row.laps() {
            Laps::Lapping => c.lapping,
            Laps::Lapped => c.lapped,
            Laps::Same => c.text,
        };
        shadowed(
            canvas,
            row.name(),
            r,
            main(Align::Leading),
            color.fade(opacity),
        )?;
    }
    if let Some(r) = columns.at(RelativeColumn::License, y, h)
        && !row.license().is_empty()
    {
        let r = chip(r);
        let color = row.license_color().map_or(c.muted, Rgba::hex);
        canvas.fill_rounded_rect(r, m.chip_radius, color.fade(opacity));
        let text = if color.is_light() {
            c.chip_text_on_light
        } else {
            c.chip_text
        };
        canvas.text(row.license(), r, small, text.fade(opacity))?;
    }
    if let Some(r) = columns.at(RelativeColumn::Rating, y, h) {
        let t = text(style.font.secondary_size, Align::Trailing);
        shadowed(canvas, row.rating(), r, t, c.muted.fade(opacity))?;
    }
    if let Some(r) = columns.at(RelativeColumn::Time, y, h) {
        shadowed(
            canvas,
            row.time(),
            r,
            main(Align::Trailing),
            c.text.fade(opacity),
        )?;
    }
    Ok(())
}
