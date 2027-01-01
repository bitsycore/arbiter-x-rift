//! The question window: its answers, where it stands, its lists and its buttons.

use super::*;

/// The height of the search over a long list of names.
const SEARCH_H: f32 = 36.0;

impl<'a> Builder<'a> {
	/// Choices: closing ones as large buttons; the others in the tips list or, when no board
	/// element offers them, in the question window.
	pub(super) fn answers(&self) -> Answers {
		let (legal, session, options) = (self.legal, self.session, self.options);
		let anchored = |index: usize| {
			anchor_in(session, &legal[index])
				.is_some_and(|key| self.elements.iter().any(|element| element.key == key))
		};
		// What goes first is asked as a list of all of them, those on the board too.
		let in_order = matches!(
			self.decision,
			Some(Decision::OrderTriggers { .. } | Decision::OrderReplacements { .. })
		);
		// Buttons: the closing ones, and Skip for a target that may be left out.
		let button = |choice: &Choice| is_closing(choice) || *choice == Choice::NoTarget;
		// A payment has its own panel, with the only Cancel (`app/payment.rs`): nothing of it is
		// asked here.
		let paying = matches!(self.decision, Some(Decision::PayPower { .. }));
		let closing: Vec<usize> = (0..legal.len())
			.filter(|index| button(&legal[*index]))
			.filter(|index| !(paying && legal[*index] == Choice::CancelPlay))
			.collect();
		let mut listed: Vec<usize> = (0..legal.len())
			.filter(|index| !button(&legal[*index]))
			.filter(|index| !(self.mulligan && matches!(legal[*index], Choice::Mulligan { .. })))
			.filter(|index| {
				options.tips || in_order || !(anchored(*index) || drag_only(&legal[*index]))
			})
			.collect();
		// A payment's answers are its panel's (`app/payment.rs`).
		if paying && !options.tips {
			listed.clear();
		}
		// A long list of names keeps the ones searched; the window keeps its size.
		let all = listed.len();
		if !options.tips
			&& let Some(search) = &options.search
		{
			let wanted = search.trim().to_lowercase();
			listed.retain(|index| self.labels[*index].to_lowercase().contains(&wanted));
		}
		// Cards you may play from outside your hand, outside a question: behind an icon in the
		// action bar until it is tapped (then they are the window's only answers).
		let hand = &self
			.view
			.players
			.get(&me().to_string())
			.map(|player| {
				player
					.hand
					.cards
					.iter()
					.map(|card| card.id)
					.collect::<Vec<_>>()
			})
			.unwrap_or_default();
		let elsewhere: Vec<usize> = if self
			.decision
			.is_some_and(crate::riftbound::session::is_question)
			|| options.tips
		{
			Vec::new()
		} else {
			listed
				.iter()
				.copied()
				.filter(
					|index| matches!(&legal[*index], Choice::Play { card } if !hand.contains(card)),
				)
				.collect()
		};
		if !elsewhere.is_empty() {
			if options.elsewhere_open {
				listed = elsewhere.clone();
			} else {
				listed.retain(|index| !elsewhere.contains(index));
			}
		}
		// Answers that are cards off the table: their faces, when each one is a card shown to you.
		let narrator = session.narrator();
		let cards: Vec<CardView> = if options.tips || listed.is_empty() {
			Vec::new()
		} else {
			listed
				.iter()
				.map(|index| {
					narrator
						.choice_card(&legal[*index])
						.and_then(|id| self.view.find(id))
						.cloned()
				})
				.collect::<Option<Vec<_>>>()
				// Two abilities of one card look the same: their rows say what each is for.
				.filter(|cards: &Vec<CardView>| {
					!in_order
						|| (1..cards.len())
							.all(|at| cards[..at].iter().all(|other| other.card != cards[at].card))
				})
				.unwrap_or_default()
		};
		let tile_w = if self.geometry.compact {
			ANSWER_CARD_W_COMPACT
		} else {
			ANSWER_CARD_W
		};
		let tile = (tile_w, tile_w / CARD_RATIO);
		let rows = if options.tips {
			0
		} else if options.search.is_some() {
			all
		} else {
			listed.len()
		};
		let window = (options.question || rows > 0) && session.human_turn() && !paying;
		// A phone asks in a popup in the middle of the screen; the eye hides it to see the
		// table (its buttons then wait in the action row).
		let open = window && !options.ask_hidden;
		let footer: Vec<usize> = if open {
			closing
				.iter()
				.copied()
				.filter(|index| legal[*index] != Choice::EndTurn)
				.collect()
		} else {
			Vec::new()
		};
		// Picks held: Confirm sends them, Cancel drops them (a play has its own Cancel).
		let held = session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some());
		let batch_cancel = session.cancels()
			&& !paying
			&& !closing
				.iter()
				.any(|index| legal[*index] == Choice::CancelPlay);
		Answers {
			elsewhere: elsewhere.len(),
			closing,
			listed,
			footer,
			list_row: if !cards.is_empty() {
				tile.1 + ANSWER_CARD_GAP
			} else if self.geometry.compact {
				42.0
			} else {
				36.0
			},
			rows,
			window,
			open,
			marks: session.marks(),
			held,
			batch_cancel,
			cards,
			tile,
		}
	}

	// ============
	//  The question window

	/// The question window: the question, its answers, its buttons, in one place (on top of the
	/// table, or a popup on a phone); hidden, a pill or a bar icon brings it back.
	pub(super) fn ask_window(&mut self, answers: &Answers) -> Window {
		let play = self.geometry.play;
		let mut window = Window {
			ask: None,
			list_area: Rect::from_xywh(play.center_x(), 300.0, 0.0, answers.list_row),
			footer: Vec::new(),
			bar_icons: Vec::new(),
		};
		if answers.open {
			self.open_window(answers, &mut window);
		} else if answers.window && self.geometry.compact {
			// A phone: the hidden question waits as an icon in the action bar.
			window.bar_icons.push(BarIcon::Question);
		} else if answers.window {
			let label = if self.options.question {
				"Show question"
			} else {
				"Also possible"
			};
			self.button(
				Key::AskToggle,
				Rect::from_xywh(play.center_x() - 95.0, 8.0, 190.0, 38.0),
				label.to_string(),
				true,
				Action::ToggleAsk,
			);
		}
		window
	}

	/// Places the open question window: its header, list area and footer slots, and its Hide.
	pub(super) fn open_window(&mut self, answers: &Answers, window: &mut Window) {
		let geometry = self.geometry;
		let play = geometry.play;
		let footer_count = answers.footer_count(self.mulligan);
		// The rows it shows, and the fewest it may: the others scroll.
		let (most, least) = match (answers.cards.is_empty(), geometry.compact) {
			(false, _) => (2, 1),
			(true, true) => (4, 2),
			(true, false) => (8, 3),
		};
		let search_h = if self.options.search.is_some() {
			SEARCH_H + 8.0
		} else {
			0.0
		};
		// A popup when nothing on the table answers (the hand may) and no cards looked at lie
		// there: like the reaction popup.
		let hand_top = geometry.hand.top;
		let looked_at = crate::riftbound::board::subject::looked_at(self.session);
		let popup = looked_at.is_empty()
			&& !self.elements.iter().any(|element| {
				!element.in_ask()
					&& matches!(element.action, Action::Choices(_) | Action::Toggle(_))
					&& matches!(
						element.kind,
						Kind::Card { .. }
							| Kind::Back
							| Kind::Hero(_)
							| Kind::Place { .. }
							| Kind::Piles(_)
					)
					&& element.rect.bottom <= hand_top + 1.0
			});
		let emblem = if popup {
			crate::riftbound::board::POPUP_EMBLEM_ROOM
		} else {
			0.0
		};
		// Where it covers the fewest answers on the board, then the fewest cards and places it
		// is about, then hides the fewest rows: on top, at the bottom or over the battlefields,
		// centered or against a side of a wide table, narrower when it must; on a phone in the
		// middle, on top, above the action bar or over the hand.
		let spots = |width: f32, header: f32, shown: usize| -> Vec<Rect> {
			let height = emblem
				+ header
				+ search_h
				+ if shown > 0 {
					answers.list_row * shown as f32 + 4.0
				} else {
					0.0
				}
				+ if footer_count > 0 { 52.0 } else { 6.0 };
			let center = play.center_x() - width / 2.0;
			let at = |left: f32, top: f32| Rect::from_xywh(left, top, width, height);
			let middle = (geometry.middle - height / 2.0).max(8.0 + emblem);
			if geometry.compact {
				let top = geometry.their_base.0;
				let bottom = (geometry.bar.top - 4.0 - height).max(top);
				let low = (play.bottom - 8.0 - height).max(top);
				return [middle, top, bottom, low]
					.map(|top| at(center, top))
					.to_vec();
			}
			let bottom = play.bottom - 8.0 - height;
			let tops = if popup {
				[middle, 8.0 + emblem, bottom]
			} else {
				[8.0, bottom, middle]
			};
			[center, play.left + 8.0, play.right - 8.0 - width]
				.into_iter()
				.flat_map(|left| tops.map(|top| at(left, top)))
				.collect()
		};
		let mut chosen: Vec<ObjectId> = match self.decision {
			Some(Decision::Play { targets, .. }) => targets.iter().flatten().copied().collect(),
			_ => Vec::new(),
		};
		chosen.extend(looked_at);
		chosen.extend(answers.marks.iter().filter_map(|mark| match mark {
			Choice::Target { unit }
			| Choice::Activate {
				target: Some(unit), ..
			} => Some(*unit),
			_ => None,
		}));
		let covered = |spot: &Rect| {
			let under = |wanted: &dyn Fn(&Element) -> bool| {
				self.elements
					.iter()
					.filter(|element| wanted(element) && spot.intersects(element.rect))
					.count()
			};
			let answers = under(&|element| {
				element.actionable()
					&& element.action != Action::Drag
					&& !element.action.only_shows()
					&& matches!(element.kind, Kind::Card { .. } | Kind::Back | Kind::Hero(_))
			});
			let targets = under(&|element| {
				matches!(element.kind, Kind::Card { .. } | Kind::Back)
					&& (matches!(element.key, Key::Object(id) if chosen.contains(&id))
						|| self.subjects.iter().any(|about| about.key == element.key))
			});
			(answers, targets)
		};
		let mut found = None;
		for (at, width) in ask_widths(&geometry).into_iter().enumerate() {
			let rows = answers.rows_in(width - 28.0);
			let (most, least) = (rows.min(most), rows.min(least));
			let header = self.options.ask_header[at];
			for shown in (least..=most).rev() {
				for spot in spots(width, header, shown) {
					let cost = (covered(&spot), at, most - shown);
					if found.is_none_or(|(best, ..): (_, f32, usize, Rect)| cost < best) {
						found = Some((cost, header, shown, spot));
					}
				}
			}
		}
		let Some((_, header_h, shown, rect)) = found else {
			return;
		};
		let rows_h = answers.list_row * shown as f32;
		let header = Rect::from_xywh(rect.left, rect.top + emblem, rect.width(), header_h);
		window.list_area = Rect::from_xywh(
			rect.left + 14.0,
			header.bottom + search_h,
			rect.width() - 28.0,
			rows_h,
		);
		let search = self.options.search.is_some().then(|| {
			Rect::from_xywh(
				rect.left + 14.0,
				header.bottom,
				rect.width() - 28.0,
				SEARCH_H,
			)
		});
		let button_w = ((rect.width() - 28.0 - 8.0 * (footer_count as f32 - 1.0))
			/ footer_count.max(1) as f32)
			.min(170.0);
		window.footer = (0..footer_count)
			.map(|position| {
				Rect::from_xywh(
					rect.right - 14.0 - (button_w + 8.0) * (position + 1) as f32 + 8.0,
					rect.bottom - 48.0,
					button_w,
					40.0,
				)
			})
			.collect();
		self.button(
			Key::AskToggle,
			Rect::from_xywh(header.right - 12.0 - 40.0, header.top + 8.0, 40.0, 32.0),
			String::new(),
			false,
			Action::ToggleAsk,
		);
		window.ask = Some(Ask {
			rect,
			header,
			search,
			popup,
		});
	}

	/// The tips list's panel, when every choice is listed; returns the list area.
	pub(super) fn tips_panel(&mut self, answers: &Answers, list_area: Rect) -> Rect {
		if !self.options.tips {
			return list_area;
		}
		let tips = self.geometry.tips;
		if !answers.listed.is_empty() {
			self.elements.push(Element {
				key: Key::Panel,
				rect: tips,
				kind: Kind::Panel {
					title: "Every choice".to_string(),
				},
				action: Action::None,
			});
		}
		Rect::from_ltrb(
			tips.left + 12.0,
			tips.top + 44.0,
			tips.right - 12.0,
			tips.bottom - 10.0,
		)
	}

	// ============
	//  Buttons. The question window's footer is filled right to left: the main answer first.

	/// Confirm for the mulligan, and for the picks held.
	pub(super) fn confirm_buttons(
		&mut self,
		answers: &Answers,
		checked: &[ObjectId],
		footer: &mut impl Iterator<Item = Rect>,
	) {
		let end = self.geometry.end;
		if self.mulligan {
			let ready = self.options.mulligan_ready;
			let label = if ready {
				format!(
					"Ready · waiting for {}",
					crate::riftbound::session::opponent()
				)
			} else if checked.is_empty() {
				"Keep this hand".into()
			} else {
				format!("Set aside {} and draw", checked.len())
			};
			let action = if ready {
				Action::None
			} else {
				Action::ConfirmMulligan
			};
			let rect = footer.next().unwrap_or(end);
			self.button(Key::Confirm, rect, label, !ready, action);
		}
		if answers.held {
			let marks = answers.marks.len();
			let label = match self.decision {
				Some(Decision::Play { .. }) => "Play".to_string(),
				Some(Decision::Discard { .. }) => format!("Discard {marks}"),
				Some(Decision::AssignDamage { .. }) => "Assign damage".to_string(),
				_ if marks > 1 => format!("Confirm {marks} picks"),
				_ => "Confirm".to_string(),
			};
			let rect = if answers.open {
				footer.next().unwrap_or(end)
			} else {
				end
			};
			self.button(Key::BatchGo, rect, label, true, Action::ConfirmBatch);
		}
	}

	/// The listed choices as rows of the question window or the tips list.
	pub(super) fn listed_buttons(&mut self, answers: &Answers, list_area: Rect) {
		if !(self.options.tips || answers.open) {
			return;
		}
		let list_row = answers.list_row;
		// Card faces in a grid, centered; a click answers, hovered they zoom, a right click or a
		// long press opens one.
		if answers.open && !answers.cards.is_empty() {
			let (w, h) = answers.tile;
			let per_row = answers.per_row(list_area.width());
			let columns = per_row.min(answers.cards.len());
			let row_w = columns as f32 * (w + ANSWER_CARD_GAP) - ANSWER_CARD_GAP;
			let left = list_area.center_x() - row_w / 2.0;
			for (position, (index, view)) in answers
				.listed
				.iter()
				.copied()
				.zip(&answers.cards)
				.enumerate()
			{
				let (row, column) = (position / per_row, position % per_row);
				let rect = Rect::from_xywh(
					left + column as f32 * (w + ANSWER_CARD_GAP),
					list_area.top + row as f32 * list_row + ANSWER_CARD_GAP / 2.0,
					w,
					h,
				);
				self.elements.push(Element {
					key: Key::Action(index),
					rect,
					kind: Kind::Card { view: view.clone() },
					action: Action::Choices(vec![index]),
				});
			}
			return;
		}
		for (position, index) in answers.listed.iter().copied().enumerate() {
			let rect = Rect::from_xywh(
				list_area.left,
				list_area.top + list_row * position as f32,
				list_area.width(),
				list_row - 4.0,
			);
			let label = self.labels[index].clone();
			self.button(
				Key::Action(index),
				rect,
				label,
				false,
				Action::Choices(vec![index]),
			);
		}
	}

	/// The closing choices; returns how many Cancel slots they took. One accent at a time: the
	/// main action of the moment (Confirm move during a move, Pass with an open chain); End
	/// turn is red in its own place; planned moves take Confirm.
	pub(super) fn closing_buttons(
		&mut self,
		answers: &Answers,
		plan: &MovePlan,
		footer: &mut impl Iterator<Item = Rect>,
	) -> usize {
		let (legal, geometry) = (self.legal, self.geometry);
		let main = if plan.is_empty() {
			[Choice::ConfirmMove, Choice::Pass]
				.iter()
				.find_map(|wanted| {
					answers
						.closing
						.iter()
						.copied()
						.find(|index| legal[*index] == *wanted)
				})
		} else {
			None
		};
		let mut cancels = 0;
		for index in answers.closing.iter().copied() {
			let primary = Some(index) == main;
			let label = match (&legal[index], self.decision) {
				(Choice::EndTurn, _) if geometry.compact => "End".to_string(),
				// Moves planned and not confirmed are dropped by ending the turn: it says so.
				(Choice::EndTurn, _) if !plan.is_empty() => "End turn, drop moves".to_string(),
				(Choice::EndTurn, _) => "End turn".to_string(),
				(Choice::Pass, Some(Decision::Focus { .. })) => "Pass Focus".to_string(),
				(Choice::Pass, _) => "Pass".to_string(),
				(Choice::ConfirmMove, _) => "Confirm move".to_string(),
				// A cost that acts on an object is declined by its verb, never "Skip".
				(
					Choice::NoTarget,
					Some(Decision::Play {
						card,
						step: arbiter_x_kernel_rift::PlayStep::CostAction,
						..
					}),
				) => self.session.narrator().cost_skip(*card),
				(Choice::NoTarget, _) => self.session.skip_label().to_string(),
				_ => "Cancel".to_string(),
			};
			let in_footer = answers.footer.contains(&index);
			let rect = match &legal[index] {
				_ if in_footer => footer.next().unwrap_or(geometry.cancel),
				_ if primary => geometry.end,
				Choice::EndTurn | Choice::NoTarget => geometry.end_turn,
				Choice::Pass => geometry.pass,
				_ => {
					cancels += 1;
					geometry
						.cancel
						.with_offset((0.0, 46.0 * (cancels - 1) as f32))
				}
			};
			self.button(
				Key::End(index),
				rect,
				label,
				primary,
				Action::Choices(vec![index]),
			);
		}
		cancels
	}

	/// Cancel for the picks held, under the closing ones' `cancels`.
	pub(super) fn cancel_button(
		&mut self,
		answers: &Answers,
		cancels: usize,
		footer: &mut impl Iterator<Item = Rect>,
	) {
		if !answers.batch_cancel {
			return;
		}
		let cancel = self.geometry.cancel;
		let rect = if answers.open {
			footer.next().unwrap_or(cancel)
		} else {
			cancel.with_offset((0.0, 46.0 * cancels as f32))
		};
		self.button(
			Key::BatchCancel,
			rect,
			if self.session.goes_back() {
				"Back"
			} else {
				"Cancel"
			}
			.to_string(),
			false,
			Action::CancelBatch,
		);
	}
}
