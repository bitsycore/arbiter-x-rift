//! Card grids: the filters, the cards they keep, a page of tiles (the collection and the builder).

use super::*;
use crate::text::Look;
use arbiter_x_kit::layout::{Area, Cut, FILL, Flow};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::{cols, rows};
use arbiter_x_kit_card::decks;

/// From one Energy cost to the next in the strip of tools.
const COST_STEP: f32 = 40.0;

impl Front {
	/// The cards a filter keeps; in the builder, only those that fit the section shown. Kept
	/// until the filter, the page, the section or the legend changes (it runs every frame).
	pub(super) fn filtered(&self, catalog: &Catalog) -> std::rc::Rc<[CardId]> {
		let builder = match (self.page, &self.draft) {
			(Page::Builder, Some(draft)) => Some((self.section, draft.legend.clone())),
			_ => None,
		};
		// Compared where it is: the filter is copied only when the list is made again.
		if let Some((kept, cards)) = &*self.filtered.borrow()
			&& kept.0 == self.filter
			&& kept.1 == builder
		{
			return cards.clone();
		}
		let key = (self.filter.clone(), builder);
		let filter = &self.filter;
		let search = filter.search.to_lowercase();
		let draft = self.draft.as_ref().filter(|_| key.1.is_some());
		let cards: std::rc::Rc<[CardId]> = catalog
			.collection
			.iter()
			.zip(&catalog.search_text)
			.filter(|(id, text)| {
				let Some(card) = catalog.pool().get(id) else {
					return false;
				};
				if let Some(draft) = draft
					&& !draft.fits(catalog.pool(), self.section, card)
				{
					return false;
				}
				(search.is_empty() || text.contains(&search))
					&& (filter.domains.is_empty()
						|| card
							.domains
							.iter()
							.any(|domain| filter.domains.contains(domain)))
					&& of_types(card, &filter.types)
					&& filter
						.cost
						.is_none_or(|cost| (card.energy_cost as usize).min(7) == cost)
					&& (filter.sets.is_empty()
						|| filter.sets.contains(&deckbuild::set_code(id).as_str()))
			})
			.map(|(id, _)| id.clone())
			.collect();
		*self.filtered.borrow_mut() = Some((key, cards.clone()));
		cards
	}

	/// How many filters are on, besides the search.
	pub(super) fn filters_on(&self) -> usize {
		let filter = &self.filter;
		filter.domains.len()
			+ filter.types.len()
			+ usize::from(filter.cost.is_some())
			+ filter.sets.len()
	}

	/// A phone's filter bar: the search and a Filters button (with how many are on) that opens
	/// the panel of every filter (`filter_sheet`). Returns the grid's area under it.
	pub(super) fn filter_bar_compact(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		area: Rect,
	) -> Rect {
		let ui = self.ui(canvas, painter);
		let [field, button] = cols!(area.top_strip(38.0), 8.0; FILL, 104.0);
		ui.field(
			field,
			&self.filter.search,
			"Search name, text, tag",
			Hit::Field(Field::Search),
		);
		let on = self.filters_on();
		let label = if on == 0 {
			"Filters".to_string()
		} else {
			format!("Filters · {on}")
		};
		ui.chip(
			button.pad_xy(0.0, 1.0),
			&label,
			self.filters_open || on > 0,
			None,
			Hit::Filters,
		);
		area.trim(0.0, 50.0, 0.0, 0.0)
	}

	/// A phone's open filter panel, under the filter bar and over the grid: domains, Energy
	/// cost, types (`types`) and sets, each wrapped onto rows, then Clear
	/// and Done. Drawn after the grid, so its own hits come first.
	pub(super) fn filter_sheet(&self, canvas: &Canvas, painter: &Painter, area: Rect, types: bool) {
		let ui = self.ui(canvas, painter);
		if !(self.filters_open && self.upright()) {
			return;
		}
		// First where everything goes (the panel's height), then the panel, then the items:
		// each group is a label over its items, wrapped at the panel's edge.
		const LABEL_H: f32 = 22.0;
		let inner = area.trim(14.0, 46.0 + 14.0, 14.0, 0.0);
		let mut top = inner.top;
		let mut group = |label: &'static str, widths: &[f32], size: f32, gap: f32| {
			let rows = Rect::from_ltrb(inner.left, top + LABEL_H, inner.right, f32::MAX);
			let mut flow = Flow::new(rows, size, (gap, gap));
			let rects: Vec<Rect> = widths.iter().map(|width| flow.take(*width)).collect();
			top = flow.bottom() + 14.0;
			(label, rects)
		};
		let type_widths: Vec<f32> = TYPES
			.iter()
			.map(|(_, label)| {
				painter.width(label, theme::TEXT_BODY, crate::text::Face::Bold) + 26.0
			})
			.collect();
		let mut plan = vec![
			group("Domain", &[34.0; 6], 34.0, 8.0),
			group("Energy cost", &[38.0; 8], 38.0, 4.0),
		];
		if types {
			plan.push(group("Type", &type_widths, 34.0, 6.0));
		}
		plan.push(group("Set", &vec![62.0; SETS.len()], 34.0, 6.0));
		let [buttons, _] = rows!(inner.trim(0.0, top + 4.0 - inner.top, 0.0, 0.0), 0.0; 40.0, FILL);
		let panel = Rect::from_ltrb(
			area.left,
			area.top + 46.0,
			area.right,
			buttons.bottom + 14.0,
		);
		ui::shadow(
			canvas,
			paint::rounded(panel, theme::RADIUS_PANEL),
			24.0,
			12.0,
			0.6,
		);
		ui::panel(canvas, panel, false);
		ui.block(panel);
		for (label, rects) in &plan {
			let first = rects.first().map_or(inner.top, |rect| rect.top);
			ui.text(
				Rect::from_xywh(inner.left, first - LABEL_H, 200.0, 18.0),
				label,
				look::small(),
			);
			match *label {
				"Domain" => {
					for (domain, rect) in DOMAINS.into_iter().zip(rects) {
						let selected = self.filter.domains.contains(&domain);
						let hover = ui.over(&Hit::Domain(domain));
						paint::domain_toggle(canvas, *rect, domain, selected, hover);
						ui.spot(*rect, Hit::Domain(domain));
					}
				}
				"Energy cost" => {
					for (cost, rect) in rects.iter().enumerate() {
						if self.filter.cost == Some(cost) {
							canvas.draw_circle(
								rect.center(),
								rect.width() / 2.0 - 1.0,
								&paint::stroke(theme::ink(), 1.5),
							);
						}
						paint::energy_badge(
							painter,
							canvas,
							rect.with_inset((3.0, 3.0)),
							decks::cost_label(cost),
						);
						ui.spot(*rect, Hit::Cost(cost));
					}
				}
				"Type" => {
					for ((card_type, name), rect) in TYPES.iter().zip(rects) {
						ui.chip(
							*rect,
							name,
							self.filter.types.contains(card_type),
							None,
							Hit::Type(*card_type),
						);
					}
				}
				_ => {
					for (set, rect) in SETS.iter().zip(rects) {
						ui.chip(
							*rect,
							set,
							self.filter.sets.contains(set),
							Some(theme::line_soft()),
							Hit::Set(set),
						);
					}
				}
			}
		}
		let [clear, done] = cols!(buttons, 10.0; FILL, FILL);
		ui.button(clear, "Clear", Style::Ghost, Hit::ClearFilters);
		ui.button(done, "Done", Style::Primary, Hit::Filters);
	}

	/// What is above a grid of cards, in `area`: on a wide window the strip of tools (the
	/// search, domains, types when `types`, Energy cost, sets, Clear
	/// when any is set, the cards' size, how many are `shown`); on a phone the search and
	/// the Filters button. Returns the grid's area under it.
	pub(super) fn filter_bars(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		area: Rect,
		(types, shown): (bool, usize),
	) -> Rect {
		let ui = self.ui(canvas, painter);
		if self.upright() {
			return self.filter_bar_compact(canvas, painter, area);
		}
		let kinds: &[(CardType, &str)] = if types { &TYPES } else { &[] };
		let clear = !self.filter.is_clear();
		let mut widths = vec![260.0, tools::DOMAINS_W + 6.0];
		widths.extend(
			kinds
				.iter()
				.map(|(_, label)| self.chip_width(painter, label)),
		);
		widths.push(COST_STEP * 8.0);
		widths.extend(SETS.iter().map(|set| self.chip_width(painter, set)));
		if clear {
			widths.push(self.chip_width(painter, "Clear"));
		}
		let strip = tools::strip(area.left, area.top, area.right, &widths);
		self.strip_frame(
			canvas,
			painter,
			&strip,
			Zoom::Cards,
			&format!("{shown} cards"),
		);
		let mut slots = strip.slots.iter().copied();
		let mut next = || slots.next().unwrap_or_default();
		let field = next();
		ui.field(
			field,
			&self.filter.search,
			"Search name, text, tag",
			Hit::Field(Field::Search),
		);
		self.domain_toggles(&ui, next(), &self.filter.domains, Hit::Domain);
		for (card_type, label) in kinds {
			self.strip_chip(
				canvas,
				painter,
				next(),
				label,
				(self.filter.types.contains(card_type), Hit::Type(*card_type)),
			);
		}
		let costs = next();
		let mut costs = Cut::row(costs, COST_STEP - costs.height());
		for cost in 0..8 {
			let rect = costs.take(costs.rest().height());
			let selected = self.filter.cost == Some(cost);
			let hover = ui.over(&Hit::Cost(cost));
			if selected || hover {
				canvas.draw_circle(
					rect.center(),
					rect.width() / 2.0 - 1.0,
					&paint::stroke(
						if selected {
							theme::ink()
						} else {
							theme::ink_muted()
						},
						1.5,
					),
				);
			}
			paint::energy_badge(
				painter,
				canvas,
				rect.with_inset((3.0, 3.0)),
				decks::cost_label(cost),
			);
			ui.spot(rect, Hit::Cost(cost));
		}
		for set in SETS {
			self.strip_chip(
				canvas,
				painter,
				next(),
				set,
				(self.filter.sets.contains(&set), Hit::Set(set)),
			);
		}
		if clear {
			self.strip_chip(canvas, painter, next(), "Clear", (false, Hit::ClearFilters));
		}
		area.trim(0.0, strip.rect.bottom + tools::UNDER - area.top, 0.0, 0.0)
	}

	/// A page of cards in `area`; returns nothing, registers each card. `copies` badges them.
	pub(super) fn card_page(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		area: Rect,
		cards: &[CardId],
		copies: Option<&Draft>,
	) {
		let ui = self.ui(canvas, painter);
		// Rows of cards scrolled in one column of the page (a little over two rows in view, so
		// the next one shows it is there).
		// A phone shows two cards a row, a tablet as many as stay readable, their size from
		// the width (no size slider), and the count under them (a wide window has both in the
		// strip of tools).
		let compact = self.upright();
		let gap = if compact { 12.0 } else { 24.0 };
		// A wide window's strip of tools is a panel: the cards scroll up to its edge.
		let lift = if compact { 0.0 } else { tools::UNDER };
		let pad = 8.0;
		let under = if compact { 22.0 } else { 0.0 };
		let view = Rect::from_ltrb(
			area.left,
			area.top - lift,
			area.right - 12.0,
			area.bottom - under,
		);
		let card_h = if compact {
			let across = if self.phone() {
				2.0
			} else {
				(view.width() / 240.0).floor().max(3.0)
			};
			(view.width() - gap * (across - 1.0)) / across / CARD_RATIO
		} else {
			((view.height() - lift - gap) / 2.25).min(330.0) * self.settings.card_zoom
		};
		let card_w = card_h * CARD_RATIO;
		// Small cards read better with the board's face (name, cost, Might) than with text
		// too small to read.
		let face = if card_w < 170.0 {
			CardSize::Small
		} else {
			CardSize::Full
		};
		let ahead = |places: &mut dyn Iterator<Item = usize>| {
			if let Some(art) = &painter.art {
				art.prefetch_shown(places.map(|place| &cards[place]), card_w);
			}
		};
		decks::gallery(
			&ui,
			Hit::Grid,
			(view, pad + lift),
			((card_w, card_h), (gap, gap)),
			cards.len(),
			ahead,
			|position, rect| {
				let id = &cards[position];
				let Some(card) = catalog.pool().get(id) else {
					return;
				};
				let hit = Hit::Card(id.clone());
				let hover = ui.over(&hit);
				let rect = if hover {
					rect.with_outset((4.0, 4.0))
				} else {
					rect
				};
				let used_up = copies.is_some_and(|draft| {
					draft.full_of(catalog.pool(), card) && card.card_type != CardType::Rune
				});
				if used_up {
					canvas.save_layer_alpha_f(rect.with_outset((20.0, 20.0)), 0.45);
				}
				// The face and its shadow, laid out once per size (`Painter::cached`).
				painter.keyed(
					canvas,
					rect,
					16.0,
					arbiter_x_kit::cache::key_of_args(format_args!("grid|{}|{face:?}", card.id.0)),
					|canvas, rect| {
						ui::shadow(canvas, paint::rounded(rect, 10.0), 8.0, 6.0, 0.5);
						paint::card_face(painter, canvas, rect, card, None, face);
					},
				);
				if painter.banned(id) {
					paint::banned_band(painter, canvas, rect);
				}
				if used_up {
					canvas.restore();
				}
				if hover {
					canvas.draw_rrect(
						paint::rounded(rect, crate::cardkit::sizes::RADIUS_CARD_LARGE),
						&paint::stroke(theme::ink_muted(), 1.5),
					);
				}
				if let Some(draft) = copies {
					let count = draft.copies_named(catalog.pool(), &card.name)
						+ draft
							.runes
							.iter()
							.chain(&draft.battlefields)
							.chain(&draft.legend)
							.filter(|other| *other == id)
							.count();
					if count > 0 {
						decks::copies(painter, canvas, rect, count);
					}
				}
				ui.spot(rect, hit);
			},
		);
		if compact {
			ui.text(
				area.bottom_strip(4.0).top_strip(20.0),
				&format!("{} cards", cards.len()),
				look::note().center(),
			);
		}
	}

	pub(super) fn draw_collection(&self, canvas: &Canvas, painter: &Painter, catalog: &Catalog) {
		self.top_bar(canvas, painter, "Collection");
		let area = self.screen().trim(24.0, 84.0, 24.0, 16.0);
		let cards = self.filtered(catalog);
		let grid = self.filter_bars(canvas, painter, area, (true, cards.len()));
		self.card_page(canvas, painter, catalog, grid, &cards, None);
		self.filter_sheet(canvas, painter, area, true);
	}
}

/// A deck list row: cost gem, name, art strip, copies (as deck lists look in card games).
pub fn card_tile(
	canvas: &Canvas,
	painter: &Painter,
	rect: Rect,
	card: &CardDef,
	count: usize,
	hover: bool,
) {
	decks::tile(canvas, rect, paint::card_color(card), hover, |strip| {
		if let Some(image) = painter.image(&card.id, canvas, strip, paint::art_window(false)) {
			let landscape = image.width() > image.height();
			paint::draw_cover(canvas, &image, paint::art_window(landscape), strip, 1.0);
		}
	});
	let gem = Rect::from_xywh(
		rect.left + 8.0,
		rect.top + 3.0,
		rect.height() - 6.0,
		rect.height() - 6.0,
	);
	if matches!(
		card.card_type,
		CardType::Unit | CardType::Spell | CardType::Gear
	) {
		paint::energy_badge(painter, canvas, gem, &card.energy_cost.to_string());
	} else if let Some(domain) = card.domains.first() {
		paint::power_gem(canvas, gem.with_inset((4.0, 4.0)), Some(*domain));
	}
	let count_w = if count > 1 { 34.0 } else { 0.0 };
	// A card the engine does not fully play: the warning sign before the copies.
	let sign = painter.unplayed(&card.id).map(|status| {
		let size = (rect.height() * 0.5).clamp(12.0, 20.0);
		let center = Point::new(rect.right - count_w - 6.0 - size * 0.7, rect.center_y());
		paint::warning_sign(painter, canvas, center, size, status);
		size * 1.4 + 4.0
	});
	let count_w = count_w + sign.unwrap_or(0.0);
	let count_w = if painter.banned(&card.id) {
		count_w + 4.0 + paint::banned_chip(painter, canvas, rect.right - count_w - 6.0, rect)
	} else {
		count_w
	};
	painter.draw(
		canvas,
		&card.name,
		Rect::from_ltrb(
			gem.right + 8.0,
			rect.top,
			rect.right - count_w - 6.0,
			rect.bottom,
		),
		Look::new(theme::TEXT_BODY, theme::ink()).bold(),
	);
	decks::tile_copies(painter, canvas, rect, count);
}

/// Whether the type filter keeps a card: no type asked, or one of them is one of the card's
/// (a unit printed as gear too is kept by Units and by Gear).
fn of_types(card: &CardDef, types: &[CardType]) -> bool {
	types.is_empty() || types.iter().any(|kind| card.is(*kind))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A unit printed as gear too (`ven-058-166`) is shown under Units and under Gear.
	#[test]
	fn a_unit_that_is_gear_too_is_kept_by_the_gear_filter() {
		let mut both = CardDef::simple("both", "Both", CardType::Unit, &[Domain::Mind]);
		both.also_gear = true;
		let unit = CardDef::simple("unit", "Unit", CardType::Unit, &[Domain::Mind]);
		assert!(of_types(&both, &[CardType::Gear]));
		assert!(of_types(&both, &[CardType::Unit]));
		assert!(!of_types(&both, &[CardType::Spell]));
		assert!(of_types(&both, &[]));
		assert!(!of_types(&unit, &[CardType::Gear]));
		assert!(of_types(&unit, &[CardType::Spell, CardType::Unit]));
	}
}
