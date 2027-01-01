//! Places on the table: bases, battlefields, Might totals, hero plates, the turn, the chain and piles.

use super::*;
use crate::text::Look;

/// The size of a chosen place's chip.
const PLACE_CHIP: f32 = 0.8;

impl App {
	/// A place on the desktop table: a base as an open row with its label, a battlefield as a
	/// faint mat with a header (name, control marker) and a hairline between the two sides. A
	/// place you can pick (a destination) gets a dashed accent border.
	pub(super) fn draw_place(
		&self,
		canvas: &Canvas,
		element: &Element,
		rect: Rect,
		hovered: bool,
		compact: bool,
	) {
		match element.key {
			Key::Place(Location::Base(owner)) => {
				self.draw_base(canvas, owner, element.actionable(), rect, hovered, compact)
			}
			Key::Place(Location::Battlefield(index)) => {
				self.draw_battlefield(canvas, element, index, rect, hovered, compact)
			}
			_ => {}
		}
	}

	/// A base: an open row with its label and a hairline toward the battlefields; a phone's is
	/// a mat with its name faint in the middle.
	pub(super) fn draw_base(
		&self,
		canvas: &Canvas,
		owner: PlayerId,
		actionable: bool,
		rect: Rect,
		hovered: bool,
		compact: bool,
	) {
		let painter = &self.painter;
		let label = if owner == me() {
			"Your base"
		} else {
			"Their base"
		};
		let turn = self.turn_player() == Some(owner);
		// A phone: a mat like the battlefields', its name faint in the middle, behind the cards
		// (no room taken from them); yours has a lighter edge.
		if compact {
			let shape = paint::rounded(rect, crate::cardkit::sizes::RADIUS_MAT);
			canvas.draw_rrect(shape, &paint::fill(crate::cardkit::theme::mat()));
			if turn {
				canvas.draw_rrect(shape, &paint::fill(crate::riftbound::theme::TURN_WASH));
			}
			if !actionable {
				canvas.draw_rrect(
					shape,
					&paint::stroke(
						if owner == me() {
							theme::line_soft()
						} else {
							crate::cardkit::theme::line_mat()
						},
						theme::LINE_HAIR_W,
					),
				);
			}
			painter.draw(
				canvas,
				label,
				rect,
				Look::new(theme::TEXT_TITLE, paint::with_alpha(theme::ink(), 0.07))
					.display()
					.center(),
			);
		} else {
			// A tray under the row, a little taller than the cards so they sit inside it.
			let tray = rect.with_outset((0.0, crate::cardkit::sizes::TRAY_PAD));
			crate::cardkit::marks::tray(canvas, tray);
			if turn {
				canvas.draw_rrect(
					paint::rounded(tray, crate::cardkit::sizes::RADIUS_MAT),
					&paint::fill(crate::riftbound::theme::TURN_WASH),
				);
			}
			painter.label(
				canvas,
				label,
				rect.left + 14.0,
				rect.top + 20.0,
				theme::TYPE_LABEL,
				theme::ink_muted(),
			);
		}
		if self.place_picked(Key::Place(Location::Base(owner))) {
			// Under its label, in the column the cards leave free; on a phone, on its top edge.
			let scale = if compact { 0.75 } else { PLACE_CHIP };
			let width = crate::cardkit::marks::picked_chip_width(painter, "Picked", scale);
			let (left, top) = if compact {
				(rect.left + 6.0, rect.top - 7.0)
			} else {
				(
					rect.left + (crate::riftbound::sizes::BASE_LABEL_W - width).max(4.0),
					rect.top + 28.0,
				)
			};
			self.mark_place(canvas, rect, Point::new(left + width / 2.0, top), scale);
		} else if actionable {
			dashed_mat(canvas, rect, hovered);
		}
	}

	/// Whether the open action chose this place.
	pub(super) fn place_picked(&self, place: Key) -> bool {
		self.board
			.as_ref()
			.is_some_and(|board| board.picked.iter().any(|(key, _)| *key == place))
	}

	/// The mark of a place chosen: the ivory ring round it, and its chip at `top`, clear of
	/// the cards that stand there.
	fn mark_place(&self, canvas: &Canvas, rect: Rect, top: Point, scale: f32) {
		ui::pick_ring(
			canvas,
			paint::rounded(rect, crate::cardkit::sizes::RADIUS_MAT),
		);
		crate::cardkit::marks::picked_chip(&self.painter, canvas, "Picked", top, scale);
	}

	/// A battlefield: its mat and art, the header (name, control marker), the hairline between
	/// the two sides and each side's Might total.
	pub(super) fn draw_battlefield(
		&self,
		canvas: &Canvas,
		element: &Element,
		index: u8,
		rect: Rect,
		hovered: bool,
		compact: bool,
	) {
		let painter = &self.painter;
		let Kind::Place {
			title,
			controller,
			contested,
			fight,
		} = &element.kind
		else {
			return;
		};
		let field = self
			.board
			.as_ref()
			.and_then(|board| board.view.battlefields.get(index as usize));
		let shape = paint::rounded(rect, crate::cardkit::sizes::RADIUS_MAT);
		canvas.draw_rrect(shape, &paint::fill(crate::cardkit::theme::mat()));
		// A phone's column: the name on one line, the control marker under it.
		let narrow = compact && rect.width() < 300.0;
		let header_h = if narrow {
			board::COLUMN_HEAD - 4.0
		} else if compact {
			22.0
		} else {
			crate::riftbound::sizes::MAT_HEADER_H
		};
		if let Some(field) = field
			&& let Some(image) =
				painter.image(&field.card, canvas, rect, paint::BATTLEFIELD_PICTURE)
		{
			painter.cached(
				canvas,
				rect,
				0.0,
				&format!("mat|{}", field.card.0),
				|c, r| paint::mat_art(c, r, crate::cardkit::sizes::RADIUS_MAT, header_h, &image),
			);
		}
		let picked = self.place_picked(element.key);
		if element.actionable() && !picked {
			dashed_mat(canvas, rect, hovered);
		} else {
			ui::frame(canvas, shape);
		}
		let header = Rect::from_xywh(
			rect.left + if compact { 8.0 } else { 14.0 },
			rect.top,
			rect.width() - if compact { 16.0 } else { 28.0 },
			header_h,
		);
		// The control marker on the right: a filled dot is yours, an outlined one theirs or
		// open, with the word; then the fight and contested marks.
		let (word, filled) = match controller {
			Some(player) if *player == me() => ("Yours", true),
			Some(_) => ("Theirs", false),
			None => ("Open", false),
		};
		let mut marker = word.to_string();
		if *contested {
			marker = format!("Contested · {marker}");
		}
		if *fight {
			marker = format!("Showdown · {marker}");
		}
		let size = if narrow {
			theme::TEXT_S
		} else {
			theme::TYPE_BODY
		};
		let marker_w = painter.width(&marker, size, crate::text::Face::Bold);
		// Chosen as the destination: its chip at the header's right end, the marker before it.
		let chip_scale = if compact { 0.75 } else { PLACE_CHIP };
		let chip_w = if picked {
			crate::cardkit::marks::picked_chip_width(painter, "Picked", chip_scale)
		} else {
			0.0
		};
		let marker_rect = if narrow {
			Rect::from_xywh(header.left + 12.0, header.top + 19.0, marker_w, 14.0)
		} else {
			Rect::from_xywh(
				header.right - marker_w - if picked { chip_w + 10.0 } else { 0.0 },
				header.top,
				marker_w,
				header.height(),
			)
		};
		painter.draw(
			canvas,
			&marker,
			marker_rect,
			Look::new(
				size,
				if *fight {
					theme::ink()
				} else {
					theme::ink_muted()
				},
			)
			.bold()
			.right(),
		);
		if picked {
			let top = Point::new(
				header.right - chip_w / 2.0,
				marker_rect.center_y() - 9.5 * chip_scale,
			);
			self.mark_place(canvas, rect, top, chip_scale);
		}
		let dot = Point::new(marker_rect.left - 9.0, marker_rect.center_y());
		if filled {
			canvas.draw_circle(dot, 3.5, &paint::fill(theme::ink()));
		} else {
			canvas.draw_circle(dot, 3.2, &paint::stroke(theme::ink_muted(), 1.2));
		}
		painter.draw(
			canvas,
			title,
			if narrow {
				Rect::from_ltrb(
					header.left,
					header.top + 1.0,
					header.right,
					header.top + 19.0,
				)
			} else {
				Rect::from_ltrb(header.left, header.top, dot.x - 12.0, header.bottom)
			},
			Look::new(crate::riftbound::sizes::TYPE_PLACE, theme::ink()).display(),
		);
		canvas.draw_line(
			(rect.left + 1.0, header.bottom),
			(rect.right - 1.0, header.bottom),
			&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
		);
		// The two sides: theirs above, yours below, a short hairline between them (a phone
		// sizes each side by what it holds).
		let middle = self
			.board
			.as_ref()
			.and_then(|board| board.lane(Location::Battlefield(index), me()))
			.filter(|_| element.rect == rect)
			.map_or(
				header.bottom + (rect.bottom - header.bottom) / 2.0,
				|lane| lane.area.top,
			);
		let inset = rect.width() * 0.2;
		canvas.draw_line(
			(rect.left + inset, middle),
			(rect.right - inset, middle),
			&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
		);
		if let Some(field) = field {
			self.draw_might_totals(canvas, field, rect, header.bottom, middle, compact);
		}
	}

	/// Each side's Might total in the column on its left (`board::might_column`): ivory for
	/// the side with more, else dark with an ivory edge.
	pub(super) fn draw_might_totals(
		&self,
		canvas: &Canvas,
		field: &arbiter_x_kernel_rift::view::BattlefieldView,
		rect: Rect,
		header_bottom: f32,
		middle: f32,
		compact: bool,
	) {
		let painter = &self.painter;
		let total = |side: bool| -> (u32, usize) {
			field
				.units
				.cards
				.iter()
				.filter(|unit| {
					unit.attached_to.is_none()
						&& unit.might.is_some()
						&& (unit.controller == me()) == side
				})
				.fold((0, 0), |(might, count), unit| {
					(might + unit.might.unwrap_or(0), count + 1)
				})
		};
		let column = board::might_column(compact);
		let (theirs, mine) = (total(false), total(true));
		for (yours, (might, count), center_y) in [
			(
				false,
				theirs,
				header_bottom + (middle - header_bottom) / 2.0,
			),
			(true, mine, middle + (rect.bottom - middle) / 2.0),
		] {
			if count == 0 {
				continue;
			}
			let other = if yours { theirs.0 } else { mine.0 };
			let leads = might > other;
			let d = column - 10.0;
			let x = rect.left + 6.0 + (column - d) / 2.0;
			let disc = Rect::from_xywh(x, center_y - d / 2.0 - 6.0, d, d);
			let center = disc.center();
			canvas.draw_circle(
				Point::new(center.x, center.y + 1.5),
				d / 2.0,
				&paint::fill(crate::cardkit::theme::SHADOW_REST),
			);
			if leads {
				canvas.draw_circle(center, d / 2.0, &paint::fill(theme::ink()));
			} else {
				canvas.draw_circle(center, d / 2.0, &paint::fill(theme::panel()));
				canvas.draw_circle(
					center,
					d / 2.0 - 0.75,
					&paint::stroke(theme::ink_muted(), 1.5),
				);
			}
			painter.draw(
				canvas,
				&might.to_string(),
				disc,
				Look::new(
					d * 0.5,
					if leads {
						theme::ink_on_ivory()
					} else {
						theme::ink()
					},
				)
				.bold()
				.center(),
			);
			painter.draw(
				canvas,
				if yours { "YOU" } else { "THEM" },
				Rect::from_xywh(rect.left + 6.0, disc.bottom + 2.0, column, 12.0),
				Look::new(crate::riftbound::sizes::TEXT_SIDE_MARK, theme::ink_muted())
					.bold()
					.center(),
			);
		}
	}

	/// A player's plate on the left rail: name, score pips, Hand / Deck / Trash / Runes, your
	/// rune counts by domain; the legend and champion are chips along its bottom (drawn as
	/// cards).
	/// Whose turn it is, once the game is past its mulligans (none before).
	pub(super) fn turn_player(&self) -> Option<PlayerId> {
		let view = &self.board.as_ref()?.view;
		(view.phase != arbiter_x_kernel_rift::Phase::Setup).then_some(view.turn_player)
	}

	pub(super) fn draw_plate(&self, canvas: &Canvas, info: &board::HeroInfo, rect: Rect) {
		/// The score medallion's radius.
		const MEDALLION: f32 = 19.0;
		let painter = &self.painter;
		let yours = info.player == me();
		plate_shadow(canvas, rect);
		ui::panel(canvas, rect, false);
		if self.turn_player() == Some(info.player) {
			turn_wash(canvas, rect, theme::RADIUS_PANEL);
			self.turn_light(canvas, rect, theme::RADIUS_PANEL);
		} else if yours {
			canvas.draw_rrect(
				paint::rounded(rect, theme::RADIUS_PANEL),
				&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
			);
		}
		let left = rect.left + 12.0;
		let right = rect.right - 12.0;
		// A bot is named by its level, with a "Bot" chip: the other seat's, and yours when you
		// watch two bots. Then who went first.
		let level = self.session.as_ref().and_then(|session| {
			let bot = !session.on_lan && if yours { session.watched() } else { true };
			bot.then(|| session.bot_kind.level().map(|_| session.bot_kind.title()))
				.flatten()
		});
		let name = match (level, yours) {
			(Some(title), _) => title.to_string(),
			(None, true) => "You".to_string(),
			(None, false) => crate::riftbound::session::opponent(),
		};
		painter.draw_at(
			canvas,
			&name,
			left,
			rect.top + 28.0,
			Look::new(theme::TYPE_TITLE, theme::ink()).display(),
		);
		let mut x = left + painter.width(&name, theme::TYPE_TITLE, paint::Face::Display) + 10.0;
		for (label, shown, ink) in [
			("Bot", level.is_some(), theme::ink_muted()),
			("1st", info.first, theme::accent()),
		] {
			if shown {
				let at = Point::new(x, rect.top + 12.0);
				x = ui::glass_chip(painter, canvas, label, at, false, ink, 1.0).right + 6.0;
			}
		}
		// Score: a diamond per point to win, filled up to the score, and the score itself on a
		// medallion at the plate's corner.
		let y = rect.top + 46.0;
		crate::cardkit::marks::points_track(canvas, left, y, info.points, info.victory, 12.0);
		crate::cardkit::marks::medallion(
			painter,
			canvas,
			// Its edge on the plate's own margins: where the line under it ends.
			Point::new(right - MEDALLION, rect.top + 12.0 + MEDALLION),
			MEDALLION,
			&info.points.to_string(),
		);
		// The runes, the one place they show, as on a table: the Rune Deck as a back with what
		// is left on it, then each rune in play as a small card of its domain, ready ones
		// upright, exhausted ones turned on their side and dimmed. (No hand here: theirs is
		// backs along the table's top edge, yours in view.)
		let y = rect.top + 72.0;
		canvas.draw_line(
			(left, y - 12.0),
			(right, y - 12.0),
			&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
		);
		let runes = format!("Runes · {} / {} ready", info.runes_ready, info.runes);
		painter.label(
			canvas,
			&runes,
			left,
			y + 4.0,
			theme::TEXT_XS,
			theme::ink_muted(),
		);
		// What is in the pool (Energy, Power) waits as a chip at the right, after the XP.
		let mut chip_right = right;
		if !info.pool.is_empty() {
			let label = painter.label_width(&runes, theme::TEXT_XS);
			let xp = if info.xp > 0 { 48.0 } else { 0.0 };
			let room = right - left - label - 10.0 - xp;
			let width = paint::pool_width(painter, &info.pool, room);
			let chip = Rect::from_xywh(right - width, y - 9.0, width, 18.0);
			paint::pool_chip(painter, canvas, chip, &info.pool);
			chip_right = chip.left - 8.0;
		}
		if info.xp > 0 {
			painter.draw(
				canvas,
				&format!("XP {}", info.xp),
				Rect::from_xywh(chip_right - 80.0, y - 8.0, 80.0, 16.0),
				Look::new(theme::TEXT_XS, theme::ink_muted()).right(),
			);
		}
		let (card_w, card_h) = (30.0, 42.0);
		let top = y + 14.0;
		let deck = Rect::from_xywh(left, top, card_w, card_h);
		if info.rune_deck > 0 {
			paint::card_back_of(canvas, deck, crate::riftbound::art::BACK_RUNE);
		} else {
			canvas.draw_rrect(
				paint::rounded(deck, 3.0),
				&ui::dashed(theme::line_soft(), 1.0),
			);
		}
		let count = Rect::from_xywh(deck.center_x() - 11.0, deck.bottom - 12.0, 22.0, 16.0);
		canvas.draw_rrect(paint::rounded(count, 8.0), &paint::fill(theme::table()));
		canvas.draw_rrect(
			paint::rounded(count, 8.0),
			&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
		);
		painter.draw(
			canvas,
			&info.rune_deck.to_string(),
			count,
			Look::new(theme::TEXT_XS, theme::ink()).bold().center(),
		);
		// The runes share the room left: they overlap when they are many, each one's rune on
		// its left edge so it stays in view.
		let row_left = deck.right + 10.0;
		// A rune is a little shorter than the deck and keeps a card's shape; an exhausted one
		// is turned on its side, as on a table, and dimmed.
		let rune_h = card_h - 6.0;
		let rune_w = rune_h * crate::riftbound::board::CARD_RATIO;
		let wide = |exhausted: bool| if exhausted { rune_h } else { rune_w };
		let last = info
			.rune_cards
			.last()
			.map_or(0.0, |(_, _, exhausted)| wide(*exhausted));
		let steps: f32 = info
			.rune_cards
			.iter()
			.map(|(_, _, exhausted)| wide(*exhausted) + 3.0)
			.sum::<f32>()
			- last
			- 3.0;
		let squeeze = if steps > 0.0 {
			((right - row_left - last) / steps).min(1.0)
		} else {
			1.0
		};
		let mut x = row_left;
		for (rune, domain, exhausted) in &info.rune_cards {
			let width = wide(*exhausted);
			let center = Point::new(
				x + width / 2.0,
				top + card_h - (rune_h + rune_w - width) / 2.0,
			);
			x += (width + 3.0) * squeeze;
			let card = Rect::from_xywh(
				center.x - rune_w / 2.0,
				center.y - rune_h / 2.0,
				rune_w,
				rune_h,
			);
			let shape = paint::rounded(card, 3.0);
			canvas.save();
			if *exhausted {
				canvas.rotate(90.0, Some(center));
			}
			// The rune's printed card when an art pack has it, else a card of its color.
			if let Some(image) = painter
				.art
				.as_ref()
				.and_then(|art| art.image(rune, canvas, card, Rect::from_wh(1.0, 1.0)))
			{
				canvas.draw_rrect(shape, &paint::fill(theme::card_body()));
				canvas.save();
				canvas.clip_rrect(shape, None, true);
				let mut tone = skia_safe::Paint::default();
				tone.set_alpha_f(if *exhausted { 0.35 } else { 1.0 });
				canvas.draw_image_rect_with_sampling_options(
					&image,
					None,
					card,
					skia_safe::SamplingOptions::new(
						skia_safe::FilterMode::Linear,
						skia_safe::MipmapMode::Linear,
					),
					&tone,
				);
				canvas.restore();
				canvas.draw_rrect(shape, &paint::stroke(theme::table(), 1.0));
				canvas.restore();
				continue;
			}
			let color = domain.map_or(theme::line_soft(), paint::domain_color);
			canvas.draw_rrect(shape, &paint::fill(theme::card_body()));
			canvas.draw_rrect(
				shape,
				&paint::fill(paint::with_alpha(color, if *exhausted { 0.2 } else { 0.6 })),
			);
			canvas.draw_rrect(shape, &paint::stroke(theme::table(), 1.0));
			let gem = Rect::from_xywh(card.left + 2.0, card.center_y() - 6.5, 13.0, 13.0);
			if *exhausted {
				canvas.save_layer_alpha_f(gem, 0.4);
				paint::power_gem(canvas, gem, *domain);
				canvas.restore();
			} else {
				paint::power_gem(canvas, gem, *domain);
			}
			canvas.restore();
		}
	}

	/// A wide window's deck and trash: two cards at the end of the hand, the deck's back and
	/// the trash's top card, each with its count on a chip over its edge (your piles also say
	/// their name under them; the opponent's run off the top of the screen).
	fn draw_side_piles(&self, canvas: &Canvas, info: &board::HeroInfo, rect: Rect, hovered: bool) {
		let painter = &self.painter;
		let [deck, trash, _] = board::pile_spots(rect);
		let empty = |spot: Rect| crate::cardkit::piles::empty(canvas, spot, spot.width() * 0.1);
		// The Main Deck: a back, with more peeking under it the more cards are left.
		if info.deck == 0 {
			empty(deck);
		} else {
			ui::shadow(canvas, paint::rounded(deck, 6.0), 10.0, 6.0, 0.45);
			for under in (0..info.deck.min(3)).rev() {
				let shift = under as f32 * 2.0;
				paint::card_back(canvas, deck.with_offset((shift, shift)));
			}
		}
		// The trash: its top card face up, on the ones under it.
		if info.trash > 0 {
			ui::shadow(canvas, paint::rounded(trash, 6.0), 10.0, 6.0, 0.45);
		}
		under_top(canvas, trash, info.trash);
		match info
			.trash_top
			.as_ref()
			.and_then(|card| self.session.as_ref()?.pool.get(card))
		{
			Some(def) => paint::card_face(painter, canvas, trash, def, None, CardSize::Small),
			None => empty(trash),
		}
		if hovered {
			ui::hover_glow(canvas, paint::rounded(trash, trash.width() * 0.1));
		}
		let yours = rect.top > 0.0;
		for (spot, number, name) in [(deck, info.deck, "Deck"), (trash, info.trash, "Trash")] {
			let text = number.to_string();
			let width = (painter.width(&text, theme::TYPE_BODY + 1.0, crate::text::Face::Bold)
				+ 16.0)
				.max(34.0);
			let chip = Rect::from_xywh(
				spot.center_x() - width / 2.0,
				spot.bottom - 14.0,
				width,
				22.0,
			);
			let chip = if yours {
				chip
			} else {
				chip.with_offset((0.0, -12.0))
			};
			canvas.draw_rrect(paint::rounded(chip, 11.0), &paint::fill(theme::table()));
			canvas.draw_rrect(
				paint::rounded(chip, 11.0),
				&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
			);
			painter.draw(
				canvas,
				&text,
				chip,
				Look::new(theme::TYPE_BODY + 1.0, theme::ink())
					.bold()
					.center(),
			);
			if yours {
				painter.draw(
					canvas,
					name,
					Rect::from_xywh(spot.left, chip.bottom + 4.0, spot.width(), 14.0),
					Look::new(theme::TEXT_XS, theme::ink_muted()).center(),
				);
			}
		}
	}

	/// The turn panel on the right rail: "Turn N", whose turn it is in the display face, and the
	/// phases with the current one marked.
	pub(super) fn draw_turn(&self, canvas: &Canvas, board: &Board, rect: Rect) {
		use arbiter_x_kernel_rift::Phase;
		let painter = &self.painter;
		let view = &board.view;
		plate_shadow(canvas, rect);
		ui::panel(canvas, rect, false);
		let left = rect.left + 14.0;
		painter.label(
			canvas,
			&format!("Turn {}", view.turn.max(1)),
			left,
			rect.top + 20.0,
			theme::TYPE_LABEL,
			theme::ink_label(),
		);
		let winner = match self.session.as_ref().map(|session| session.game.pending()) {
			Some(arbiter_x_kernel::Pending::GameOver { winner }) => Some(*winner),
			_ => None,
		};
		let headline = match winner {
			Some(Some(player)) if player == me() => "Victory",
			Some(Some(_)) => "Defeat",
			Some(None) => "Draw",
			None if view.phase == Phase::Setup => "Mulligan",
			None if view.turn_player == me() => "Your turn",
			None => "Their turn",
		};
		painter.draw(
			canvas,
			headline,
			Rect::from_xywh(left, rect.top + 26.0, rect.width() - 28.0, 36.0),
			Look::new(theme::TYPE_DISPLAY * 0.86, theme::ink()).display(),
		);
		let phases = [
			("Awaken", matches!(view.phase, Phase::Awaken)),
			(
				"Beginning",
				matches!(view.phase, Phase::Beginning | Phase::Scoring),
			),
			("Channel", matches!(view.phase, Phase::Channel)),
			("Draw", matches!(view.phase, Phase::Draw)),
			("Main", matches!(view.phase, Phase::Main)),
			(
				"End",
				matches!(view.phase, Phase::Ending | Phase::Expiration),
			),
		];
		// One row of six ticks, the phases done so far lit, and the current phase's name.
		let track_w = rect.width() - 28.0;
		let gap = 4.0;
		let tick_w = (track_w - gap * 5.0) / 6.0;
		let now = phases.iter().position(|(_, current)| *current);
		// A short panel (a low table) keeps the ticks and leaves the phase's name out.
		let short = rect.height() < 96.0;
		let top = if short {
			rect.bottom - 12.0
		} else {
			rect.top + 72.0
		};
		for index in 0..phases.len() {
			let color = match now {
				Some(now) if index == now => theme::ink(),
				Some(now) if index < now => paint::with_alpha(theme::ink(), 0.45),
				_ => paint::with_alpha(theme::ink(), 0.14),
			};
			canvas.draw_rrect(
				paint::rounded(
					Rect::from_xywh(left + index as f32 * (tick_w + gap), top, tick_w, 3.0),
					1.5,
				),
				&paint::fill(color),
			);
		}
		if let Some(now) = now.filter(|_| !short) {
			let center = left + now as f32 * (tick_w + gap) + tick_w / 2.0;
			let name = phases[now].0;
			let width = painter.width(name, theme::TYPE_BODY - 0.5, crate::text::Face::Bold);
			let x = (center - width / 2.0).within(left, left + track_w - width);
			painter.draw_at(
				canvas,
				name,
				x,
				top + 17.0,
				Look::new(theme::TYPE_BODY - 0.5, theme::ink()).bold(),
			);
		}
	}

	/// The chain panel on the right rail: what waits to resolve, top first, or how to start one.
	pub(crate) fn draw_chain(&self, canvas: &Canvas, session: &Session, board: &Board, rect: Rect) {
		if rect.height() < 40.0 {
			return;
		}
		let painter = &self.painter;
		ui::panel(canvas, rect, false);
		let inner = rect.with_inset((14.0, 12.0));
		painter.label(
			canvas,
			"Chain",
			inner.left,
			inner.top + 8.0,
			theme::TYPE_LABEL,
			theme::ink_label(),
		);
		let mut y = inner.top + 18.0;
		if board.view.chain.is_empty() {
			painter.wrapped(
				canvas,
				"Empty. Play a card, use an ability or move units.",
				Rect::from_ltrb(inner.left, y, inner.right, inner.bottom),
				theme::TYPE_BODY,
				theme::ink_muted(),
			);
			return;
		}
		// A row per item, the top one first: a small card, then who and what.
		let row_h = 46.0;
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		for (index, item) in board.view.chain.iter().rev().enumerate() {
			if y + row_h > inner.bottom + 4.0 {
				break;
			}
			let def = session.pool.get(&item.card);
			let name = def.map_or("?", |def| def.name.as_str());
			let thumb = Rect::from_xywh(inner.left, y + 2.0, 30.0, 42.0);
			match def {
				Some(def) => {
					paint::card_face(painter, canvas, thumb, def, None, paint::CardSize::Small)
				}
				None => paint::card_back(canvas, thumb),
			}
			// The item that resolves next, in ivory: nothing is done by pressing it.
			if index == 0 {
				canvas.draw_rrect(
					paint::rounded(thumb.with_outset((1.5, 1.5)), 5.0),
					&paint::stroke(theme::ink(), 2.0),
				);
			}
			// The whole row points at its card.
			let row = Rect::from_ltrb(inner.left, y, inner.right, y + row_h);
			self.shown_cards.borrow_mut().push((row, item.card.clone()));
			// It aims at its targets again under the pointer; in a phone's box a click opens
			// its card.
			let hit = pause::Panel::ChainRow(board.view.chain.len() - 1 - index);
			if board.layout.compact {
				kit.spot(row, hit);
			} else {
				kit.pointed(row, hit);
			}
			let mut whose = if item.controller == me() {
				"You".to_string()
			} else {
				crate::riftbound::session::opponent()
			};
			// A phone's rows are wide: there is room to say where each target is.
			if let Some(aims) = chain_aims(session, item, board.layout.compact) {
				whose = format!("{whose} {aims}");
			}
			let text_x = thumb.right + 10.0;
			painter.draw(
				canvas,
				&format!("{name}{}", if item.ability { " (ability)" } else { "" }),
				Rect::from_xywh(text_x, y + 4.0, inner.right - text_x, 18.0),
				Look::new(
					theme::TYPE_BODY,
					if index == 0 {
						theme::ink()
					} else {
						theme::ink_muted()
					},
				)
				.weight(index == 0),
			);
			painter.draw(
				canvas,
				&whose,
				Rect::from_xywh(text_x, y + 22.0, inner.right - text_x, 16.0),
				Look::new(theme::TYPE_LABEL, theme::ink_muted()),
			);
			y += row_h;
		}
	}

	/// A turn just started: the frame of its player's plate lights up in ivory and fades as
	/// the turn's banner does, so the eye is led to whose turn it is.
	pub(in crate::riftbound::app) fn turn_light(&self, canvas: &Canvas, rect: Rect, radius: f32) {
		let Some((_, since)) = self.turn_banner else {
			return;
		};
		let t = since.elapsed().as_secs_f32() / crate::riftbound::app::TURN_BANNER.as_secs_f32();
		if t >= 1.0 {
			return;
		}
		// Up fast, then down slowly.
		let light = if t < 0.15 {
			t / 0.15
		} else {
			1.0 - (t - 0.15) / 0.85
		};
		let shape = paint::rounded(rect, radius);
		ui::glow(
			canvas,
			shape,
			paint::with_alpha(theme::ink(), 0.55 * light),
			14.0,
		);
		canvas.draw_rrect(
			shape,
			&paint::stroke(paint::with_alpha(theme::ink(), light), 2.0),
		);
	}

	/// "Your turn" / "Their turn" across the table when a turn starts: a band slides in, holds,
	/// fades, and the board dims under it.
	pub(super) fn draw_turn_banner(&self, canvas: &Canvas, play: Rect, middle: f32) {
		let Some((yours, since)) = self.turn_banner else {
			return;
		};
		let text = if yours { "Your turn" } else { "Their turn" };
		crate::cardkit::banner::draw(&self.painter, canvas, play, middle, text, since.elapsed());
	}

	/// A player as a bar of the compact layout: name and score, runes, then hand, deck and
	/// trash (and XP or a pool), left of the legend and champion drawn at the bar's right end.
	/// A player's piles beside their base: the Main Deck (a back and how many), the trash (its
	/// top card and how many), the runes (their domains, ready / in play); a wide window
	/// names each and counts the Rune Deck.
	pub(super) fn draw_piles(
		&self,
		canvas: &Canvas,
		info: &board::HeroInfo,
		rect: Rect,
		hovered: bool,
	) {
		if rect.width() >= crate::riftbound::sizes::SIDE_W {
			return self.draw_side_piles(canvas, info, rect, hovered);
		}
		let painter = &self.painter;
		let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
		canvas.draw_rrect(shape, &paint::fill(crate::cardkit::theme::mat()));
		canvas.draw_rrect(
			shape,
			&paint::stroke(crate::cardkit::theme::line_mat(), theme::LINE_HAIR_W),
		);
		if hovered {
			ui::hover_glow(canvas, shape);
		}
		let wide = rect.width() > 80.0;
		let rows = board::pile_spots(rect.with_inset((5.0, 4.0)));
		let thumb_h = (rows[0].height() - 6.0).min(56.0);
		let thumb_w = thumb_h * board::CARD_RATIO;
		let text_left = rows[0].left + thumb_w + 6.0;
		let count = |row: Rect, number: String, name: &str| {
			let (size, top) = if wide {
				(15.0, row.center_y() - 14.0)
			} else {
				(12.0, row.center_y() - 9.0)
			};
			painter.draw(
				canvas,
				&number,
				Rect::from_xywh(text_left, top, row.right - text_left, 18.0),
				Look::new(size, theme::ink()).bold(),
			);
			if wide {
				painter.draw(
					canvas,
					name,
					Rect::from_xywh(text_left, row.center_y() + 2.0, row.right - text_left, 14.0),
					Look::new(theme::TEXT_XS, theme::ink_muted()),
				);
			}
		};
		let thumb =
			|row: Rect| Rect::from_xywh(row.left, row.center_y() - thumb_h / 2.0, thumb_w, thumb_h);
		// The Main Deck: a back with a second one peeking under it.
		let deck = thumb(rows[0]);
		if !crate::cardkit::piles::stack(canvas, deck, info.deck, (2.0, 2.0), paint::card_back) {
			crate::cardkit::piles::empty(canvas, deck, 3.0);
		}
		count(rows[0], info.deck.to_string(), "Deck");
		// The trash: its top card face up, on the ones under it.
		let trash = thumb(rows[1]);
		under_top(canvas, trash, info.trash);
		match info
			.trash_top
			.as_ref()
			.and_then(|card| self.session.as_ref()?.pool.get(card))
		{
			Some(def) => paint::card_face(painter, canvas, trash, def, None, CardSize::Small),
			None => crate::cardkit::piles::empty(canvas, trash, 3.0),
		}
		count(rows[1], info.trash.to_string(), "Trash");
		// The runes, the one place they show: how many of each domain (a dot of its color),
		// how many are ready of those in play, and a wide window counts the Rune Deck.
		let row = rows[2];
		let domains: Vec<_> = info
			.rune_domains
			.iter()
			.filter(|(_, count)| *count > 0)
			.collect();
		let line_h = (row.height() / domains.len().max(1) as f32).min(16.0);
		let lines_top = row.center_y() - line_h * domains.len() as f32 / 2.0;
		let dot = if wide { 5.0 } else { 4.0 };
		for (index, (domain, number)) in domains.iter().enumerate() {
			let y = lines_top + line_h * (index as f32 + 0.5);
			// The domain's own symbol: told by its shape too, not its color alone.
			let gem = dot * 1.5;
			paint::power_gem(
				canvas,
				Rect::from_xywh(row.left + dot + 1.0 - gem, y - gem, gem * 2.0, gem * 2.0),
				Some(*domain),
			);
			painter.draw(
				canvas,
				&number.to_string(),
				Rect::from_xywh(row.left + dot * 2.0 + 4.0, y - 8.0, 20.0, 16.0),
				Look::new(if wide { 12.0 } else { 11.0 }, theme::ink()).bold(),
			);
		}
		let ready_left = row.left + if wide { 32.0 } else { 24.0 };
		painter.draw(
			canvas,
			&format!("{}/{}", info.runes_ready, info.runes),
			Rect::from_xywh(
				ready_left,
				row.center_y() - if wide { 14.0 } else { 8.0 },
				row.right - ready_left,
				16.0,
			),
			Look::new(if wide { 14.0 } else { 11.0 }, theme::ink())
				.bold()
				.right(),
		);
		if wide {
			painter.draw(
				canvas,
				&format!("ready · {} left", info.rune_deck),
				Rect::from_xywh(
					ready_left,
					row.center_y() + 2.0,
					row.right - ready_left,
					14.0,
				),
				Look::new(theme::TEXT_XS, theme::ink_muted()).right(),
			);
		}
		// What is in the pool (Energy, Power) waits as a chip on the column's bottom edge.
		if !info.pool.is_empty() {
			let width = paint::pool_width(painter, &info.pool, rect.width() + 8.0);
			let chip = Rect::from_xywh(
				rect.center_x() - width / 2.0,
				rect.bottom - 10.0,
				width,
				18.0,
			);
			paint::pool_chip(painter, canvas, chip, &info.pool);
		}
	}

	pub(super) fn draw_bar(&self, canvas: &Canvas, info: &board::HeroInfo, rect: Rect) {
		let painter = &self.painter;
		// Its panel is the bar row's (`draw_game`), drawn under the table's elements.
		let cards_w = 2.0 * ((rect.height() - 8.0) * board::CARD_RATIO + 4.0) + 6.0;
		let left = rect.left + 14.0;
		let right = rect.right - cards_w;
		let name = if info.player == me() {
			"You".to_string()
		} else {
			crate::riftbound::session::opponent()
		};
		painter.draw_at(
			canvas,
			&name,
			left,
			rect.top + 21.0,
			Look::new(theme::TEXT_STRONG, theme::ink()).display(),
		);
		let x = left + painter.width(&name, theme::TEXT_STRONG, paint::Face::Display) + 8.0;
		let mut name_right = x;
		if info.first {
			name_right = x + 40.0;
			ui::glass_chip(
				painter,
				canvas,
				"1st",
				Point::new(x, rect.top + 7.0),
				false,
				theme::accent(),
				0.9,
			);
		}
		// A bot's level, after its name.
		if info.player != me()
			&& let Some(session) = &self.session
			&& !session.on_lan
			&& session.bot_kind.level().is_some()
		{
			let chip = ui::glass_chip(
				painter,
				canvas,
				session.bot_kind.title(),
				Point::new(name_right, rect.top + 7.0),
				false,
				theme::ink_muted(),
				0.9,
			);
			name_right = chip.right + 4.0;
		}
		// The score as diamonds, then the hand (the deck, trash and runes are beside the base).
		let track_right = crate::cardkit::marks::points_track(
			canvas,
			left,
			rect.top + 39.0,
			info.points,
			info.victory,
			11.0,
		);
		let left = track_right + 10.0;
		let second = if info.xp > 0 {
			format!("XP {}", info.xp)
		} else {
			String::new()
		};
		// Their hand as backs the bar's full height in the room left (yours is in view); many
		// overlap, and they shrink only when they cannot fit.
		if info.player != me() {
			let after = left
				+ if second.is_empty() {
					0.0
				} else {
					painter.width(&second, theme::TEXT_S, crate::text::Face::Regular) + 10.0
				};
			let area = Rect::from_ltrb(
				name_right.max(after) + 6.0,
				rect.top + 5.0,
				right - 6.0,
				rect.bottom - 5.0,
			);
			paint::hand_backs(canvas, area, info.hand);
		}
		painter.draw(
			canvas,
			&second,
			Rect::from_xywh(left, rect.top + 30.0, (right - left).max(0.0), 18.0),
			Look::new(theme::TEXT_S, theme::ink_muted()),
		);
	}
}

/// A plate lies on the table with some weight: a soft shadow under it.
fn plate_shadow(canvas: &Canvas, rect: Rect) {
	ui::shadow(
		canvas,
		paint::rounded(rect, theme::RADIUS_PANEL),
		14.0,
		7.0,
		0.42,
	);
}

/// The cards under a pile's top card: an edge or two peeking at its right and bottom, by how
/// many the pile holds.
fn under_top(canvas: &Canvas, top: Rect, count: usize) {
	for layer in (1..=count.saturating_sub(1).min(2)).rev() {
		let shift = layer as f32 * 2.0;
		let shape = paint::rounded(top.with_offset((shift, shift)), 3.0);
		canvas.draw_rrect(shape, &paint::fill(theme::card_body()));
		canvas.draw_rrect(
			shape,
			&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
		);
	}
}
