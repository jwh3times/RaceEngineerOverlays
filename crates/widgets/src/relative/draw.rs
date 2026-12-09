//! How Relative draws its view: the timing slab of #64's prototype. Only what
//! the tracer needs is here; the full look (class colours, licence chips,
//! iRating, lapping and pit states, the header's lap and time) is #84.

use reo_service::Snapshot;
use reo_ui::{Align, Canvas, Rect, Result, Size, Style, Text, Widget};

use super::{Relative, Row};

/// Where each column sits across a row, from the slab's left edge.
struct Columns {
    class_position: Rect,
    number: Rect,
    name: Rect,
    time: Rect,
}

impl Columns {
    /// The columns of a row at `y`, for a slab of `style`'s width.
    fn at(style: &Style, y: f32) -> Self {
        let m = &style.metrics;
        let h = m.row_height;
        let time_w = 38.0;
        let time_x = m.width - m.pad_x - time_w;
        let name_x = m.pad_x + 62.0;
        Self {
            class_position: Rect::new(m.pad_x, y, 20.0, h),
            number: Rect::new(m.pad_x + 26.0, y, 30.0, h),
            name: Rect::new(name_x, y, time_x - 6.0 - name_x, h),
            time: Rect::new(time_x, y, time_w, h),
        }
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
            height: m.header_height + (2 * self.each_side + 1) as f32 * m.row_height,
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) -> Result<()> {
        let Some(view) = self.view() else {
            return Ok(());
        };
        let style = canvas.style();
        let m = &style.metrics;
        let rows = view.rows();
        let slab = Rect::new(
            0.0,
            0.0,
            m.width,
            m.header_height + rows.len() as f32 * m.row_height,
        );
        canvas.fill_rounded_rect(slab, m.corner_radius, style.colors.background);

        let header = Rect::new(m.pad_x, 0.0, m.width - 2.0 * m.pad_x, m.header_height);
        let small = Text {
            size: style.font.small_size,
            align: Align::Leading,
        };
        canvas.text("RELATIVE", header, small, style.colors.muted)?;

        for (n, row) in rows.iter().enumerate() {
            let y = m.header_height + n as f32 * m.row_height;
            draw_row(canvas, style, row, y)?;
        }
        Ok(())
    }
}

fn draw_row(canvas: &mut Canvas<'_>, style: &Style, row: &Row, y: f32) -> Result<()> {
    let m = &style.metrics;
    let c = &style.colors;
    if row.is_driver() {
        canvas.fill_rect(Rect::new(0.0, y, m.width, m.row_height), c.driver_band);
    }
    let cols = Columns::at(style, y);
    let text = |align| Text {
        size: style.font.size,
        align,
    };
    canvas.text(
        row.class_position(),
        cols.class_position,
        text(Align::Trailing),
        c.muted,
    )?;
    canvas.text(row.number(), cols.number, text(Align::Center), c.text)?;
    canvas.text(row.name(), cols.name, text(Align::Leading), c.text)?;
    canvas.text(row.time(), cols.time, text(Align::Trailing), c.text)?;
    Ok(())
}
