//! The deck builder: the card grid and the deck being built.

use super::*;
use crate::text::Look;
use arbiter_x_kit::cols;
use arbiter_x_kit::layout::{Area, Cut, FILL, split_row};
use arbiter_x_kit::theme::look;
use arbiter_x_kit_card::decks;

impl Front {
	pub(super) fn draw_builder(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		let ui = self.ui(canvas, painter);
		let Some(draft) = &self.draft else {
			return;
		};
		if self.upright() {
			return self.draw_builder_compact(canvas, painter, catalog, draft);
		}
		let [page, side] = cols!(self.screen(), 0.0; FILL, 360.0);
		let [cancel, tabs] =
			cols!(page.trim(24.0, 22.0, 12.0, 0.0).top_strip(40.0), 16.0; 110.0, FILL);
		ui.button(cancel, "‹ Cancel", Style::Normal, Hit::Back);
		// Section tabs.
		let sections = draft.sections(catalog.pool());
		let label = |section: Section, short: bool| {
			format!(
				"{} {}/{}",
				if short {
					section.short()
				} else {
					section.label()
				},
				draft.count(section),
				section.size()
			)
		};
		// The short names when the long ones would run under the deck.
		let long: f32 = sections
			.iter()
			.map(|section| {
				painter.width(
					&label(*section, false),
					theme::TEXT_BODY,
					crate::text::Face::Bold,
				) + 38.0
			})
			.sum();
		let short = long > tabs.width();
		let mut tabs = Cut::row(tabs.trim(0.0, 4.0, 0.0, 2.0), 8.0);
		for section in sections {
			let label = label(section, short);
			let width = painter.width(&label, theme::TEXT_BODY, crate::text::Face::Bold) + 30.0;
			let complete = section.complete(draft.count(section));
			ui.chip(
				tabs.take(width),
				&label,
				self.section == section,
				(!complete).then_some(theme::ink_muted()),
				Hit::Section(section),
			);
		}
		let area = page.trim(24.0, 90.0, 20.0, 16.0);
		let cards = self.filtered(catalog);
		let grid = self.filter_bars(canvas, painter, area, (false, cards.len()));
		self.card_page(canvas, painter, catalog, grid, &cards, Some(draft));
		self.filter_sheet(canvas, painter, area, false);
		// The deck on the right.
		self.draft_panel(canvas, painter, catalog, draft, side, true);
		ui.text(
			area.with_offset((0.0, -23.0)).top_strip(14.0),
			"Click a card to add it · right click or click a tile to remove",
			look::help(),
		);
	}

	/// The deck being built in `side`: its name, the legend, the list as tiles, the curve and
	/// count, what is still wrong, Save. `rail`: drawn as the desktop's right rail.
	pub(super) fn draft_panel(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		draft: &Draft,
		side: Rect,
		rail: bool,
	) {
		let ui = self.ui(canvas, painter);
		if rail {
			let bleed = self.bleed();
			canvas.draw_rect(
				Rect::from_ltrb(side.left, bleed.top, bleed.right, bleed.bottom),
				&paint::fill(theme::rail()),
			);
			canvas.draw_line(
				(side.left, 0.0),
				(side.left, self.height()),
				&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
			);
		}
		// From the top: the name, the legend as a banner; from the bottom: Save, what is
		// wrong, the curve and the count; the list takes what is left.
		let mut column = Cut::column(side.trim(16.0, 22.0, 16.0, 12.0), 10.0);
		let name = column.take(40.0);
		ui.field(name, &draft.name, "Deck name", Hit::Field(Field::DeckName));
		let banner = column.gap(12.0).take(86.0);
		let save = column.gap(6.0).take_end(44.0);
		let problem_at = column.gap(6.0).take_end(18.0);
		let numbers = column.gap(8.0).take_end(56.0);
		match draft.legend.as_ref().and_then(|id| catalog.pool().get(id)) {
			Some(legend) => {
				canvas.save();
				canvas.clip_rrect(paint::rounded(banner, 10.0), None, true);
				canvas.draw_rect(banner, &paint::fill(paint::card_color(legend)));
				if let Some(image) =
					painter.image(&legend.id, canvas, banner, paint::art_window(false))
				{
					paint::draw_cover(canvas, &image, paint::art_window(false), banner, 1.0);
				}
				canvas.draw_rect(
					banner,
					&ui::vertical(banner, theme::clear(), theme::shade_fade()),
				);
				canvas.restore();
				canvas.draw_rrect(
					paint::rounded(banner, 10.0),
					&paint::stroke(
						paint::card_color(legend),
						crate::cardkit::sizes::CARD_EDGE_W,
					),
				);
				painter.draw(
					canvas,
					&legend.name,
					banner.trim(12.0, 0.0, 12.0, 6.0).bottom_strip(24.0),
					Look::new(theme::TEXT_LEAD, theme::ink()).bold(),
				);
				ui.spot(banner, Hit::Remove(Section::Legend, legend.id.clone()));
			}
			None => {
				ui::well(canvas, banner);
				painter.draw(
					canvas,
					"Choose a legend",
					banner,
					Look::new(theme::TEXT_LEAD, theme::ink_muted())
						.bold()
						.center(),
				);
			}
		}
		let mut tiles = column.rest();
		tiles.right -= 8.0;
		self.deck_tiles(canvas, painter, catalog, tiles, draft, true);
		// Count, curve, problem, save.
		let main: Vec<CardId> = draft.main.iter().chain(&draft.champion).cloned().collect();
		let [curve, _, count] = cols!(numbers.trim(4.0, 0.0, 4.0, 0.0), 0.0; 170.0, FILL, 140.0);
		decks::curve(
			painter,
			canvas,
			curve,
			&deckbuild::curve(catalog.pool(), &main),
		);
		let full = main.len() == 40;
		ui.text(
			count.top_strip(40.0),
			&format!("{}/40", main.len()),
			look::display()
				.bold()
				.color(if full { theme::good() } else { theme::ink() })
				.right(),
		);
		if let Some(problem) = self.draft_problem(catalog, draft) {
			ui.text(problem_at, &problem, look::help());
		}
		ui.button(save, "Save deck", Style::Primary, Hit::Save);
	}

	/// What keeps the deck being built from being saved: checked when the deck changes, not
	/// at every frame (a check goes through every card and the ban list).
	pub(super) fn draft_problem(&self, catalog: &Catalog, draft: &Draft) -> Option<String> {
		let key = arbiter_x_kit::cache::key_of((
			&draft.legend,
			&draft.champion,
			&draft.main,
			&draft.runes,
			&draft.battlefields,
			&draft.extra_legends,
			&draft.sideboard,
			catalog.collection.len(),
		));
		let mut kept = self.problem_kept.borrow_mut();
		if kept.0 != Some(key) {
			*kept = (Some(key), draft.problem(catalog.pool()));
		}
		kept.1.clone()
	}

	/// The builder on a phone: Cancel and two views, the cards to add (the parts of a deck,
	/// search and filters, the grid) or the deck itself, each on the whole width.
	pub(super) fn draw_builder_compact(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		draft: &Draft,
	) {
		let ui = self.ui(canvas, painter);
		let w = self.width;
		let [cancel, deck_views] =
			cols!(Rect::from_ltrb(14.0, 18.0, w - 14.0, 56.0), 12.0; 92.0, FILL);
		ui.button(cancel, "‹ Cancel", Style::Normal, Hit::Back);
		let main = draft.main.len() + draft.champion.iter().count();
		let views = [
			("Cards".to_string(), false),
			(format!("Deck {main}/40"), true),
		];
		for ((label, deck), rect) in views
			.into_iter()
			.zip(cols!(deck_views.pad_xy(0.0, 2.0), 8.0; FILL, FILL))
		{
			ui.chip(
				rect,
				&label,
				self.builder_deck == deck,
				Some(theme::line_soft()),
				Hit::BuilderDeck(deck),
			);
		}
		if self.builder_deck {
			let side = Rect::from_ltrb(0.0, 52.0, w, self.height());
			self.draft_panel(canvas, painter, catalog, draft, side, false);
			return;
		}
		// The parts of a deck, equal chips (muted while a part is not full).
		let sections = draft.sections(catalog.pool());
		let count = sections.len();
		let chips = split_row(Rect::from_ltrb(14.0, 66.0, w - 14.0, 96.0), count, 6.0);
		for (section, rect) in sections.into_iter().zip(chips) {
			let complete = section.complete(draft.count(section));
			ui.chip(
				rect,
				section.short(),
				self.section == section,
				(!complete).then_some(theme::ink_muted()),
				Hit::Section(section),
			);
		}
		let area = Rect::from_ltrb(14.0, 106.0, w - 14.0, self.height() - 12.0);
		let cards = self.filtered(catalog);
		let grid = self.filter_bars(canvas, painter, area, (false, cards.len()));
		self.card_page(canvas, painter, catalog, grid, &cards, Some(draft));
		self.filter_sheet(canvas, painter, area, false);
	}
}
