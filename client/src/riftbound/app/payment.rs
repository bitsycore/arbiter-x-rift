//! Paying a cost, in one panel. The engine asks `Decision::PayPower` when there is something
//! to choose: several ways to recycle runes for the Power, or abilities that add Energy or
//! Power and could pay some of it (a Seal, a Gold token, "Exhaust: [Add] {1}"). This popup,
//! over the hand, shows the cost and what is in the pool, then one row per answer: each way
//! to pay now with its Pay button, and each ability that adds with what it adds and its Use
//! button (used, it adds at once and the panel shows again). Cancel gives the play up: it is
//! the only Cancel while the panel shows, and Esc does the same.

use crate::text::Look;
use arbiter_x_kernel_rift::Zone;
use arbiter_x_kernel_rift::cards::{Domain, Effect, Power};
use arbiter_x_kernel_rift::state::{Paid, PaidAction, Prompt};

use super::*;
use crate::theme;

const ROW: f32 = 52.0;
const HEAD: f32 = 88.0;
const FOOT: f32 = 54.0;
/// Where a row's words start, after a source's picture.
const TEXT_X: f32 = 44.0;

/// One answer of the payment.
enum Row {
	/// Pay now, recycling runes of these domains for the Power; the Energy it takes, when
	/// there are two prices.
	Pay(Vec<Domain>, Option<u32>),
	/// Use this ability first: its card and what it adds, in words.
	Source(CardId, String),
}

/// The height of a panel over the hand with this `head`, `rows` and `foot`, in `room`: the rows
/// that do not fit scroll between the two.
pub(super) fn panel_height(head: f32, rows: f32, foot: f32, room: f32) -> f32 {
	(head + rows + foot).min(room - 24.0)
}

/// Draws a panel's rows, `content` high, scrolled in `view` under the name `hit`: `draw` gets
/// where a rect of the content shows (none: out of view), for the small cards of the screen.
pub(super) fn scrolled_rows(
	canvas: &Canvas,
	kit: &arbiter_x_kit::widgets::Ui<super::pause::Panel>,
	hit: super::pause::Panel,
	(view, content): (Rect, f32),
	draw: impl FnOnce(&dyn Fn(Rect) -> Option<Rect>),
) {
	let still = canvas.local_to_device_as_3x3();
	kit.scroll(hit, view, content, |_| {
		let moved = canvas.local_to_device_as_3x3();
		let by = (moved.translate_y() - still.translate_y()) / still.scale_y();
		draw(&|rect: Rect| {
			let mut seen = rect.with_offset((0.0, by));
			seen.intersect(view).then_some(seen)
		});
	});
}

/// The panel, its rows (the legal choice's index, the row, where it is, its button) and Cancel.
/// The rows are where they stand before any scroll.
type PaymentRects = (Rect, Vec<(usize, Row, Rect, Rect)>, Option<Rect>);

impl App {
	/// The cost being paid, if the human is asked: Energy and Power symbols.
	fn payment_asked(&self) -> Option<(u32, Vec<Power>)> {
		let session = self.session.as_ref()?;
		if !session.human_turn() {
			return None;
		}
		match session.decision()? {
			Decision::PayPower { energy, power } => Some((*energy, power.clone())),
			_ => None,
		}
	}

	pub fn payment_shown(&self) -> bool {
		self.payment_asked().is_some() && !self.pause && !self.undo_shown()
	}

	/// Whether the panel covers `point` (a press there is the panel's, not the table's).
	pub(super) fn payment_covers(&self, point: Point) -> bool {
		self.payment_shown() && self.payment_rects().0.contains(point)
	}

	/// The panel's buttons, for tests: each row's (true for a way to pay, false for an
	/// ability to use), then Cancel.
	#[cfg(test)]
	pub fn payment_rects_for_test(&self) -> (Vec<(bool, Rect)>, Option<Rect>) {
		let (_, rows, cancel) = self.payment_rects();
		(
			rows.into_iter()
				.map(|(_, row, _, button)| (matches!(row, Row::Pay(..)), button))
				.collect(),
			cancel,
		)
	}

	/// The button of the legal choice `index` on the panel, for tests.
	#[cfg(test)]
	pub fn payment_button_for_test(&self, index: usize) -> Option<Rect> {
		let (_, rows, cancel) = self.payment_rects();
		let session = self.session.as_ref()?;
		if self.payment_shown() && session.legal().get(index) == Some(&Choice::CancelPlay) {
			return cancel;
		}
		rows.into_iter()
			.find(|(choice, ..)| *choice == index)
			.map(|(.., button)| button)
	}

	/// The card paid for (played, hidden, or whose ability is used or triggered), when it is
	/// one.
	pub(super) fn payment_card(&self) -> Option<CardId> {
		let state = self.session.as_ref()?.game.state();
		let Some(Prompt::Pay(payment)) = &state.prompt else {
			return None;
		};
		let object = match &payment.action {
			PaidAction::Play(draft) => draft.card,
			PaidAction::Activate { source, .. } => *source,
			PaidAction::Hide { card, .. } => *card,
			PaidAction::Trigger { trigger, .. } => trigger.source,
			PaidAction::Resolving { item, .. } => item.card,
			PaidAction::Move(_) => return None,
		};
		Some(state.object(object).card.clone())
	}

	/// The targets chosen for what is paid.
	fn payment_targets(&self) -> Vec<ObjectId> {
		let Some(session) = &self.session else {
			return Vec::new();
		};
		let Some(Prompt::Pay(payment)) = &session.game.state().prompt else {
			return Vec::new();
		};
		match &payment.action {
			PaidAction::Play(draft) => draft
				.targets
				.iter()
				.copied()
				.flatten()
				.chain(draft.repeat_targets())
				.collect(),
			PaidAction::Activate {
				target,
				later_targets,
				..
			} => target
				.iter()
				.copied()
				.chain(later_targets.iter().copied().flatten())
				.collect(),
			PaidAction::Trigger { trigger, target } if trigger.targets.is_empty() => {
				target.iter().copied().collect()
			}
			PaidAction::Trigger { trigger, .. } => {
				trigger.targets.iter().copied().flatten().collect()
			}
			PaidAction::Resolving {
				paid: Paid::Equip { unit, .. },
				..
			} => vec![*unit],
			PaidAction::Hide { .. } | PaidAction::Move(_) | PaidAction::Resolving { .. } => {
				Vec::new()
			}
		}
	}

	/// The Energy each way to pay says it takes.
	#[cfg(test)]
	pub(crate) fn payment_energies(&self) -> Vec<Option<u32>> {
		let (_, rows, _) = self.payment_rects();
		rows.into_iter()
			.filter_map(|(_, row, ..)| match row {
				Row::Pay(_, energy) => Some(energy),
				Row::Source(..) => None,
			})
			.collect()
	}

	/// What is paid for, with the targets of an ability: "Equip `sfd-095-221` → Nella", and a
	/// spell's cards from a trash.
	pub(crate) fn payment_title(&self) -> String {
		// A move that costs something ("… pay {1} to move here"): who moves, and where.
		if let Some(session) = &self.session
			&& let Some(Prompt::Pay(payment)) = &session.game.state().prompt
			&& let PaidAction::Move(draft) = &payment.action
		{
			let narrator = session.narrator();
			let units: Vec<String> = draft.selected.iter().map(|id| narrator.card(*id)).collect();
			return format!(
				"Pay to move {} → {}",
				units.join(", "),
				narrator.location(draft.to)
			);
		}
		let (Some(session), Some(card)) = (&self.session, self.payment_card()) else {
			return "Pay".to_string();
		};
		let state = session.game.state();
		let name = |card: &CardId| session.pool.get(card).map(|def| def.name.clone());
		let Some(paid) = name(&card) else {
			return "Pay".to_string();
		};
		let action = match &state.prompt {
			Some(Prompt::Pay(payment)) => Some(&payment.action),
			_ => None,
		};
		let (verb, paid) = match action {
			Some(PaidAction::Activate { source, index, .. }) => {
				let attaches = session
					.pool
					.get(&state.object(*source).card)
					.and_then(|def| def.activated.get(usize::from(*index)))
					.is_some_and(|ability| matches!(ability.effect, Effect::Equip { .. }));
				(if attaches { "Equip" } else { "Use" }, paid)
			}
			Some(PaidAction::Hide { .. }) => ("Hide", paid),
			Some(PaidAction::Resolving {
				paid: Paid::Equip { gear, .. },
				..
			}) => ("Equip", name(&state.object(*gear).card).unwrap_or(paid)),
			// A spell's targets are marked on the table; those in a trash are only named.
			Some(PaidAction::Play(draft)) => {
				let mut chosen = Vec::new();
				for id in draft.targets.iter().flatten() {
					let object = state.object(*id);
					if matches!(object.zone, Zone::Trash(_)) {
						chosen.extend(name(&object.card));
					}
				}
				return if chosen.is_empty() {
					format!("Pay for {paid}")
				} else {
					format!("Pay for {paid} → {}", chosen.join(", "))
				};
			}
			_ => ("Pay for", paid),
		};
		let mut targets: Vec<String> = self
			.payment_targets()
			.iter()
			.filter_map(|id| name(&state.object(*id).card))
			.collect();
		targets.dedup();
		if targets.is_empty() {
			format!("{verb} {paid}")
		} else {
			format!("{verb} {paid} → {}", targets.join(", "))
		}
	}

	/// How much of the Power `power` is there for the Deflect of what was chosen.
	pub(crate) fn payment_deflect(&self, power: &[Power]) -> Option<String> {
		let session = self.session.as_ref()?;
		let card = self.payment_card()?;
		let any = power.iter().filter(|symbol| **symbol == Power::Any).count();
		let state = session.game.state();
		let deflect: u32 = self
			.payment_targets()
			.into_iter()
			.map(|id| arbiter_x_kernel_rift::deflect_added(&session.pool, state, me(), &card, id))
			.sum();
		let amount = any.min(deflect as usize);
		(amount > 0).then(|| format!("Deflect adds {amount} Power"))
	}

	/// What the battlefield the unit is played to adds to its cost: "`ven-157-166` adds 2 Power".
	pub(crate) fn payment_place(&self) -> Option<String> {
		let session = self.session.as_ref()?;
		let state = session.game.state();
		let Some(Prompt::Pay(payment)) = &state.prompt else {
			return None;
		};
		let PaidAction::Play(draft) = &payment.action else {
			return None;
		};
		let arbiter_x_kernel_rift::Location::Battlefield(index) = draft.to? else {
			return None;
		};
		let more =
			arbiter_x_kernel_rift::opened_power(&session.pool, state, me(), draft.card, index);
		let place = state.battlefields.get(index as usize)?.object;
		let name = &session.pool.get(&state.object(place).card)?.name;
		(more > 0).then(|| format!("{name} adds {more} Power"))
	}

	/// What an ability's cost takes beside the runes: "Also: kill `sfd-093-221`", "Also:
	/// kill this".
	pub(crate) fn payment_takes(&self) -> Option<String> {
		let session = self.session.as_ref()?;
		let state = session.game.state();
		let Some(Prompt::Pay(payment)) = &state.prompt else {
			return None;
		};
		let PaidAction::Activate {
			source,
			index,
			cost_cards,
			..
		} = &payment.action
		else {
			return None;
		};
		if let Some(taken) =
			arbiter_x_kernel_rift::cost_of_itself(&session.pool, state, *source, *index)
		{
			return Some(format!("Also: {taken}"));
		}
		let verb = arbiter_x_kernel_rift::cost_verb(&session.pool, state, *source, *index)?;
		let names: Vec<&str> = cost_cards
			.iter()
			.filter_map(|id| session.pool.get(&state.object(*id).card))
			.map(|def| def.name.as_str())
			.collect();
		(!names.is_empty()).then(|| format!("Also: {} {}", verb.to_lowercase(), names.join(", ")))
	}

	fn payment_rects(&self) -> PaymentRects {
		let Some(session) = self.session.as_ref().filter(|_| self.payment_shown()) else {
			return (Rect::default(), Vec::new(), None);
		};
		let state = session.game.state();
		let legal = session.legal();
		// The ways to pay first, then what can add to it.
		let mut found: Vec<(usize, Row)> = Vec::new();
		// rules: cost.either. "{1} or [Rainbow] less": two prices, each with its Energy.
		let two_prices = legal
			.iter()
			.any(|choice| matches!(choice, Choice::PayPower { less_power, .. } if *less_power));
		for (index, choice) in legal.iter().enumerate() {
			if let Choice::PayPower {
				recycle,
				less_power,
			} = choice
			{
				let energy =
					arbiter_x_kernel_rift::payment_price(&session.pool, state, *less_power)
						.filter(|_| two_prices)
						.map(|(energy, _)| energy);
				found.push((index, Row::Pay(recycle.clone(), energy)));
			}
		}
		for (index, choice) in legal.iter().enumerate() {
			if let Choice::Activate {
				source,
				index: ability,
				..
			} = choice
			{
				let card = state.object(*source).card.clone();
				let adds = session
					.pool
					.get(&card)
					.and_then(|def| def.activated.get(usize::from(*ability)))
					.map(|ability| arbiter_x_kernel_rift::narrate::effect_text(&ability.effect))
					.unwrap_or_else(|| "adds resources".into());
				found.push((index, Row::Source(card, sentence(&adds))));
			}
		}
		let play = self.layout().play;
		let width = 540.0f32.min(play.width() - 16.0);
		let room = self.height - self.safe.0 - self.safe.1;
		let height = panel_height(HEAD, found.len() as f32 * ROW, FOOT, room);
		let panel = Rect::from_xywh(
			play.center_x() - width / 2.0,
			self.height - self.safe.1 - 12.0 - height,
			width,
			height,
		);
		let rows = found
			.into_iter()
			.enumerate()
			.map(|(at, (index, row))| {
				let rect = Rect::from_xywh(
					panel.left + 16.0,
					panel.top + HEAD + at as f32 * ROW,
					width - 32.0,
					ROW - 6.0,
				);
				let button = Rect::from_xywh(rect.right - 96.0, rect.center_y() - 17.0, 96.0, 34.0);
				(index, row, rect, button)
			})
			.collect();
		let cancel = self
			.payment_cancels()
			.then(|| Rect::from_xywh(panel.left + 16.0, panel.bottom - 46.0, 110.0, 34.0));
		(panel, rows, cancel)
	}

	/// Whether what is paid for can be given up.
	pub(super) fn payment_cancels(&self) -> bool {
		self.payment_shown()
			&& self.session.as_ref().is_some_and(|session| {
				session.cancels()
					|| session.can_cancel_payment()
					|| session.legal().contains(&Choice::CancelPlay)
			})
	}

	/// Cancel: back to before what is paid for was started, with what was used to pay it. The
	/// engine's own way out only when there is nothing to go back to.
	pub(super) fn payment_cancel(&mut self) {
		let Some(session) = &mut self.session else {
			return;
		};
		// Not sent yet: the picks are dropped, the action with them.
		if !session.cancel_open() {
			if session.can_cancel_payment() {
				session.cancel_payment();
			} else if session.legal().contains(&Choice::CancelPlay) {
				session.apply(Choice::CancelPlay);
			}
		}
		self.refresh();
	}

	/// A row's button: the legal answer at `index` (a way to pay, or an ability that adds).
	pub(super) fn payment_pay(&mut self, index: usize) {
		let choice = self
			.session
			.as_ref()
			.and_then(|session| session.legal().get(index).cloned())
			.filter(|choice| matches!(choice, Choice::PayPower { .. } | Choice::Activate { .. }));
		if let Some(choice) = choice {
			// The rows change with the answer: the keyboard does not stay on a place that
			// now holds another one.
			self.panels.blur();
			self.send(choice);
		}
	}

	pub(super) fn draw_payment(&self, canvas: &Canvas) {
		let Some((energy, power)) = self.payment_asked().filter(|_| self.payment_shown()) else {
			return;
		};
		let Some(session) = self.session.as_ref() else {
			return;
		};
		let painter = &self.painter;
		let (panel, rows, cancel) = self.payment_rects();
		ui::panel(canvas, panel, true);
		let inner = Rect::from_xywh(panel.left + 16.0, panel.top, panel.width() - 32.0, HEAD);
		let paid = self.payment_card().and_then(|card| session.pool.get(&card));
		let domains: &[Domain] = paid.map_or(&[], |def| &def.domains);
		let action = match &session.game.state().prompt {
			Some(Prompt::Pay(payment)) => Some(&payment.action),
			_ => None,
		};
		painter.draw(
			canvas,
			&self.payment_title(),
			Rect::from_xywh(inner.left, panel.top + 10.0, inner.width(), 26.0),
			Look::new(theme::TEXT_HEADING, theme::ink()).display(),
		);
		// The cost: Energy, then each Power symbol.
		let y = panel.top + 42.0;
		painter.label(
			canvas,
			"Cost",
			inner.left,
			y + 15.0,
			theme::TEXT_XS,
			theme::ink_muted(),
		);
		let mut x = inner.left + painter.label_width("Cost", theme::TEXT_XS) + 8.0;
		if energy > 0 || power.is_empty() {
			paint::energy_badge(
				painter,
				canvas,
				Rect::from_xywh(x, y, 22.0, 22.0),
				&energy.to_string(),
			);
			x += 28.0;
		}
		for symbol in &power {
			let gem = Rect::from_xywh(x, y + 1.0, 20.0, 20.0);
			paint::power_symbol(canvas, gem, &paint::symbol_domains(*symbol, domains));
			x += 24.0;
		}
		// What you have: ready runes and the pool.
		let state = session.game.state();
		let you = state.player(me());
		let ready =
			you.base
				.iter()
				.filter(|id| {
					let object = state.object(**id);
					!object.exhausted
						&& session.pool.get(&object.card).is_some_and(|def| {
							def.card_type == arbiter_x_kernel_rift::CardType::Rune
						})
				})
				.count();
		// Your runes in play, by color (ready or not: an exhausted rune can be recycled).
		let runes: Vec<Domain> = you
			.base
			.iter()
			.filter_map(|id| session.pool.get(&state.object(*id).card))
			.filter(|def| def.card_type == arbiter_x_kernel_rift::CardType::Rune)
			.filter_map(|def| def.domains.first().copied())
			.collect();
		let pool = board::pool_parts(&you.rune_pool);
		let mut have_right = inner.right;
		if !pool.is_empty() {
			let width = paint::pool_width(painter, &pool, (inner.right - x - 12.0) * 0.6);
			let chip = Rect::from_xywh(inner.right - width, y + 1.0, width, 20.0);
			paint::pool_chip(painter, canvas, chip, &pool);
			have_right = chip.left - 8.0;
		}
		painter.draw(
			canvas,
			&format!("{ready} ready rune{}", if ready == 1 { "" } else { "s" }),
			Rect::from_ltrb(x + 12.0, y, have_right, y + 22.0),
			Look::new(theme::TEXT_NOTE, theme::ink_muted()).right(),
		);
		let payable = rows.iter().any(|(_, row, ..)| matches!(row, Row::Pay(..)));
		let sources = rows
			.iter()
			.any(|(_, row, ..)| matches!(row, Row::Source(..)));
		// What else paying takes, said before the last click.
		let also: Vec<String> = [
			self.payment_place(),
			self.payment_deflect(&power),
			self.payment_takes(),
		]
		.into_iter()
		.flatten()
		.collect();
		let also = (!also.is_empty()).then(|| also.join("  ·  "));
		let (note, ink) = match (payable, sources) {
			(true, _) if also.is_some() => (also.unwrap_or_default(), theme::ink()),
			(true, true) => (
				"Pay now, or first use what adds Energy or Power.".to_string(),
				theme::ink_muted(),
			),
			(true, false) => {
				let back = match action {
					_ if cancel.is_none() => "",
					Some(PaidAction::Play(_)) => " Cancel takes the card back.",
					_ => " Cancel takes it back.",
				};
				(
					format!("Recycled runes go under your Rune Deck.{back}"),
					theme::ink_muted(),
				)
			}
			(false, _) => (
				"Your runes can't pay it all: use what adds the rest.".to_string(),
				theme::accent(),
			),
		};
		painter.draw(
			canvas,
			&note,
			Rect::from_xywh(inner.left, panel.top + 66.0, inner.width(), 18.0),
			Look::new(theme::TEXT_NOTE, ink),
		);
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		kit.block(panel);
		// One accent: with several ways to pay, none is the main answer.
		let ways = rows
			.iter()
			.filter(|(_, row, ..)| matches!(row, Row::Pay(..)))
			.count();
		let view = Rect::from_ltrb(
			panel.left,
			panel.top + HEAD,
			panel.right,
			panel.bottom - FOOT,
		);
		let list = super::pause::Panel::Rows(session.payment_start().unwrap_or_default());
		let extent = (view, rows.len() as f32 * ROW);
		scrolled_rows(canvas, &kit, list, extent, |seen| {
			for (index, row, rect, button) in &rows {
				canvas.draw_rrect(
					paint::rounded(*rect, theme::RADIUS_BUTTON_SMALL),
					&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
				);
				let words = Rect::from_ltrb(
					rect.left + TEXT_X,
					rect.top,
					button.left - 10.0,
					rect.bottom,
				);
				let (label, style) = match row {
					Row::Pay(recycle, energy) => {
						// Two prices: each row starts with its Energy.
						let mut start = rect.left + 12.0;
						if let Some(energy) = energy {
							let price = format!("{energy} Energy");
							painter.draw(
								canvas,
								&price,
								Rect::from_ltrb(start, rect.top, words.right, rect.bottom),
								Look::new(theme::TEXT_BODY, theme::ink()).bold(),
							);
							start += painter.label_width(&price, theme::TEXT_BODY) + 22.0;
						}
						if recycle.is_empty() {
							painter.draw(
								canvas,
								match energy {
									Some(_) => "no rune recycled",
									None => "With your runes and pool, no rune recycled",
								},
								Rect::from_ltrb(start, rect.top, words.right, rect.bottom),
								Look::new(theme::TEXT_BODY, theme::ink()),
							);
						} else {
							painter.label(
								canvas,
								"Recycle",
								start,
								rect.center_y() + 5.0,
								theme::TEXT_XS,
								theme::ink_muted(),
							);
							let mut x =
								start + 8.0 + painter.label_width("Recycle", theme::TEXT_XS);
							for domain in recycle {
								paint::power_gem(
									canvas,
									Rect::from_xywh(x, rect.center_y() - 11.0, 22.0, 22.0),
									Some(*domain),
								);
								x += 26.0;
							}
							// What it leaves: "Fury 3 → 2", for each color recycled.
							let mut colors = recycle.clone();
							colors.dedup();
							let left: Vec<String> = colors
								.iter()
								.map(|domain| {
									let have = runes.iter().filter(|rune| *rune == domain).count();
									let gone =
										recycle.iter().filter(|rune| *rune == domain).count();
									format!(
										"{domain:?} runes {have} → {}",
										have.saturating_sub(gone)
									)
								})
								.collect();
							painter.draw(
								canvas,
								&left.join("  ·  "),
								Rect::from_ltrb(x + 6.0, rect.top, words.right, rect.bottom),
								Look::new(theme::TEXT_NOTE, theme::ink_muted()),
							);
						}
						(
							"Pay",
							if ways == 1 {
								Style::Primary
							} else {
								Style::Normal
							},
						)
					}
					Row::Source(card, adds) => {
						let thumb_h = rect.height() - 4.0;
						let thumb = Rect::from_xywh(
							rect.left + 4.0,
							rect.top + 2.0,
							thumb_h * crate::riftbound::board::CARD_RATIO,
							thumb_h,
						);
						let def = session.pool.get(card);
						if let Some(def) = def {
							paint::card_face(
								painter,
								canvas,
								thumb,
								def,
								None,
								paint::CardSize::Small,
							);
							if let Some(seen) = seen(thumb) {
								self.shown_cards.borrow_mut().push((seen, card.clone()));
							}
						}
						painter.draw(
							canvas,
							def.map_or("Ability", |def| def.name.as_str()),
							Rect::from_xywh(words.left, rect.top + 5.0, words.width(), 20.0),
							Look::new(theme::TEXT_BODY, theme::ink()).bold(),
						);
						// With the symbols of what it adds.
						let line =
							Rect::from_xywh(words.left, rect.top + 24.0, words.width(), 18.0);
						let laid =
							painter.rules(adds, line.width(), theme::TEXT_NOTE, theme::ink_muted());
						canvas.save();
						canvas.clip_rect(line, None, true);
						painter.paint_rules(canvas, &laid, Point::new(line.left, line.top));
						canvas.restore();
						("Use", Style::Normal)
					}
				};
				kit.button(*button, label, style, super::pause::Panel::Pay(*index));
			}
		});
		if let Some(rect) = cancel {
			kit.button(rect, "Cancel", Style::Ghost, super::pause::Panel::PayCancel);
		}
	}
}

/// `text` as a sentence: its first letter in upper case.
fn sentence(text: &str) -> String {
	let mut letters = text.chars();
	letters
		.next()
		.map(|first| first.to_uppercase().chain(letters).collect())
		.unwrap_or_default()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_cards_own_power_is_drawn_in_its_domains() {
		let symbol = paint::symbol_domains;
		assert_eq!(symbol(Power::Card, &[Domain::Chaos]), [Domain::Chaos]);
		assert_eq!(
			symbol(Power::Domain(Domain::Fury), &[Domain::Chaos]),
			[Domain::Fury]
		);
		// Of two domains: both, never the rune of any domain.
		assert_eq!(
			symbol(Power::Card, &[Domain::Fury, Domain::Chaos]),
			[Domain::Fury, Domain::Chaos]
		);
		assert_eq!(symbol(Power::Any, &[Domain::Chaos]), []);
	}
}
