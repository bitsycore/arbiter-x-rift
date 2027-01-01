//! The strip of tools under a page's title, on a wide window: the page's filters from the
//! left, wrapped onto as many rows as they need, the grid's size slider at the right of the
//! first row and how many items the filters keep at the right of the last one.

use super::*;
use arbiter_x_kit::layout::{Anchor, Area, ToolStrip, tool_strip};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::widgets::Ui;

/// The room between a strip of tools and the list under it. The list scrolls through it,
/// up to the strip's edge, so what leaves goes under the strip and is not cut short of it.
pub(super) const UNDER: f32 = 10.0;

/// A strip from `left` to `right` under `top` for tools of these widths, the grid's size
/// slider and the count at its ends.
pub(super) fn strip(left: f32, top: f32, right: f32, widths: &[f32]) -> ToolStrip {
	tool_strip(left, top, right, widths, (190.0, 110.0))
}

impl Front {
	/// The strip's ground, its size slider and its count ("106 decks").
	pub(super) fn strip_frame(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		strip: &ToolStrip,
		zoom: Zoom,
		count: &str,
	) {
		ui::panel(canvas, strip.rect, false);
		let ui = self.ui(canvas, painter);
		self.zoom_slider(&ui, strip.first_end.pad_xy(0.0, 7.0), zoom);
		ui.text(strip.last_end, count, look::note().right());
	}

	/// The six domains as toggles in `slot`; `chosen` and `hit` are the page's.
	pub(super) fn domain_toggles(
		&self,
		ui: &Ui<Hit>,
		slot: Rect,
		chosen: &[Domain],
		hit: fn(Domain) -> Hit,
	) {
		for (position, domain) in DOMAINS.into_iter().enumerate() {
			let rect = slot
				.place((32.0, 32.0), Anchor::Start, Anchor::Middle)
				.with_offset((position as f32 * DOMAIN_STEP, 0.0));
			let item = hit(domain);
			let hover = ui.over(&item);
			paint::domain_toggle(ui.canvas, rect, domain, chosen.contains(&domain), hover);
			ui.spot(rect, item);
		}
	}

	/// A chip as tall as a chip is, in the middle of `slot`.
	pub(super) fn strip_chip(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		slot: Rect,
		label: &str,
		(selected, hit): (bool, Hit),
	) {
		let ui = self.ui(canvas, painter);
		ui.chip(
			slot.place((slot.width(), 32.0), Anchor::Start, Anchor::Middle),
			label,
			selected,
			None,
			hit,
		);
	}

	/// A chip's width for its label.
	pub(super) fn chip_width(&self, painter: &Painter, label: &str) -> f32 {
		painter.width(label, theme::TEXT_BODY, crate::text::Face::Bold) + 28.0
	}
}

/// From one domain toggle to the next.
const DOMAIN_STEP: f32 = 38.0;
/// The six domain toggles' width.
pub(super) const DOMAINS_W: f32 = DOMAIN_STEP * 5.0 + 32.0;
