//! The art pack and the installed packs: switching, loading in the background, freeing memory.

use super::*;

impl App {
	/// Adds the card art; battlefields stored sideways are turned upright.
	pub fn set_art(&mut self, mut art: crate::riftbound::art::ArtPack) {
		let pool = self.pool();
		art.set_landscape(
			pool.iter()
				.filter(|card| card.card_type == CardType::Battlefield)
				.map(|card| &card.id),
		);
		self.painter.art = Some(art);
		self.switch_art();
	}

	/// Turns each art pack on or off as the settings say (Settings, Packs tab).
	pub(super) fn switch_art(&mut self) {
		let off = &self.front.settings.art_off;
		if let Some(art) = &mut self.painter.art {
			let changes: Vec<(usize, bool)> = art
				.parts()
				.iter()
				.enumerate()
				.filter_map(|(position, part)| {
					let wanted = !off.contains(&part.id);
					(part.enabled != wanted).then_some((position, wanted))
				})
				.collect();
			for (position, enabled) in changes {
				art.set_enabled(position, enabled);
			}
			// A browser's page always fetches (the setting is not shown there).
			art.set_fetching(cfg!(target_arch = "wasm32") || self.front.settings.fetch_art);
		}
		self.painter.forget_faces();
		self.art_ahead = (false, None);
	}

	/// Empties the caches that can be filled again (SDL's low memory event, the app going to
	/// the background); the game's cards are decoded ahead again.
	#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
	pub fn release_memory(&mut self) {
		self.painter.release_memory();
		self.art_ahead = (false, None);
	}

	/// Has the art worker decode ahead the images about to be drawn (the hub's fan, every card
	/// of the game's decks) and keeps what it finished.
	/// True when an image came that changes what is drawn, or one waits to be decoded.
	pub(super) fn prefetch_art(&mut self) -> bool {
		#[cfg(not(target_arch = "wasm32"))]
		let came = self.fetch_art();
		#[cfg(target_arch = "wasm32")]
		let came = false;
		let Some(art) = &self.painter.art else {
			return came;
		};
		art.pictures.set_at_once(self.front.still);
		// What the worker finished may be what a drawing waited for (the wall's pictures).
		let came = came | art.pictures.poll();
		if !self.art_ahead.0 {
			self.art_ahead.0 = true;
			#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
			if let Cards::Pack(catalog) = &self.cards {
				art.prefetch(
					crate::riftbound::front::hub_fan(catalog)
						.into_iter()
						.chain(crate::riftbound::front::hub_tiles(catalog))
						.map(|card| &card.id),
					crate::cardkit::sizes::CARD_HAND_W,
				);
				// The wall behind the pages: its cards, when the pack has no picture of the
				// whole wall. (A deck's box asks for its legend when it is in view.)
				if !art.holds(&CardId(crate::riftbound::front::WALL_PICTURE.into())) {
					art.prefetch_small(crate::riftbound::front::wall_cards(catalog, self.frame));
				}
			}
		}
		if let Some(session) = &self.session
			&& self.art_ahead.1 != Some(session.seed)
		{
			self.art_ahead.1 = Some(session.seed);
			art.prefetch(
				session.setup.decks.iter().flat_map(|deck| {
					[&deck.legend, &deck.champion]
						.into_iter()
						.chain(&deck.battlefields)
						.chain(&deck.rune_deck)
						.chain(&deck.main_deck)
				}),
				crate::cardkit::sizes::CARD_HAND_W,
			);
		}
		came
	}

	/// Asks for the card images wanted and keeps those that came (the desktop and phones;
	/// a browser's page does it, `art_wanted` and `art_came`). True when one came.
	#[cfg(not(target_arch = "wasm32"))]
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	fn fetch_art(&mut self) -> bool {
		let Some(art) = &self.painter.art else {
			return false;
		};
		if !art.fetching() {
			return false;
		}
		if self.art_fetcher.is_none() {
			let Cards::Pack(catalog) = &self.cards else {
				return false;
			};
			let cache = catalog.user_dir.join("art-cache");
			self.art_fetcher = arbiter_x_play_rift::art::fetcher(cache);
		}
		let Some(fetcher) = &mut self.art_fetcher else {
			return false;
		};
		for (key, url) in art.wanted(fetcher.free()) {
			fetcher.ask(key, url);
		}
		let mut came = false;
		while let Some((key, bytes)) = fetcher.poll() {
			came |= art.deliver(&key, bytes);
		}
		came
	}
}

impl App {
	/// Installs pack files or folders into the player's packs (Settings, Packs: the file
	/// dialog, or files dropped on the window), then reads every pack again.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn install_packs(&mut self, paths: Vec<std::path::PathBuf>) {
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		let user_dir = catalog.user_dir.clone();
		let mut installed = Vec::new();
		for path in paths {
			match arbiter_x_table::packs::install(&user_dir, &path) {
				Ok(what) => installed.push(what),
				Err(error) => self.front.say(format!("Not installed: {error}")),
			}
		}
		if !installed.is_empty() {
			self.reload_packs();
			self.front
				.say(format!("Installed: {}", installed.join("; ")));
		}
	}

	/// Removes an installed pack (a file or folder of the player's packs), then reads every
	/// pack again.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn remove_pack(&mut self, item: &std::path::Path) {
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		match arbiter_x_table::packs::remove(&catalog.user_dir, item) {
			Ok(()) => {
				self.reload_packs();
				self.front.say("Pack removed.");
			}
			Err(error) => self.front.say(error),
		}
	}

	/// Carries out a pack install or removal asked on the Packs tab, and installs the files
	/// the file dialog returned; true when something changed.
	pub(super) fn pack_work(&mut self) -> bool {
		let mut changed = false;
		match self.front.pack_action.take() {
			Some(crate::riftbound::front::PackAction::Pick) => {
				#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
				if let Err(error) = arbiter_x_table::packs::picked::ask() {
					self.front.say(format!("No file dialog: {error}"));
				}
				#[cfg(any(target_arch = "wasm32", target_os = "android", target_os = "ios"))]
				self.front.say("Packs are installed on a computer");
				changed = true;
			}
			Some(crate::riftbound::front::PackAction::Remove(item)) => {
				self.remove_pack(&item);
				changed = true;
			}
			None => {}
		}
		#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
		{
			let picked = arbiter_x_table::packs::picked::take();
			if !picked.is_empty() {
				self.install_packs(picked);
				changed = true;
			}
		}
		changed
	}

	/// Reads the card, deck and art packs again (after an install or a removal).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn reload_packs(&mut self) {
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		if !catalog.places.is_empty() {
			let off = self.front.settings.packs_off.clone();
			let read = Catalog::read(&catalog.places, catalog.user_dir.clone(), &off)
				.or_else(|_| Catalog::read(&catalog.places, catalog.user_dir.clone(), &[]));
			match read {
				Ok(fresh) => {
					if let Some(trouble) = &fresh.trouble {
						crate::note(trouble);
					}
					self.front.settings.packs_off = fresh.off.clone();
					self.cards = Cards::Pack(Box::new(fresh));
					self.sync_unplayed();
					self.front.yours = None;
					self.front.theirs = None;
				}
				Err(error) => self.front.say(format!("Packs not read: {error}")),
			}
		}
		if !self.art_places.is_empty() {
			let mut art = crate::riftbound::art::ArtPack::default();
			for place in self.art_places.iter().filter(|place| place.exists()) {
				if let Err(error) = art.add_path(place) {
					crate::note(&format!("art pack not loaded: {error}"));
				}
			}
			if art.is_empty() {
				self.painter.art = None;
				self.painter.forget_faces();
			} else {
				self.set_art(art);
			}
		}
		self.rebuild();
	}

	/// Puts the card and deck packs together again when the settings turn some on or off
	/// (Settings, Packs tab). A choice that leaves a game no card pack is undone.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn switch_packs(&mut self) {
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		let off = &self.front.settings.packs_off;
		if catalog.off == *off || catalog.shelf.is_none() {
			return;
		}
		match catalog.with_off(off) {
			Ok(catalog) => {
				self.cards = Cards::Pack(Box::new(catalog));
				self.sync_unplayed();
				// Deck choices were positions in the old list.
				self.front.yours = None;
				self.front.theirs = None;
			}
			Err(error) => {
				self.front.settings.packs_off = catalog.off.clone();
				self.front.say(format!("Packs not changed: {error}"));
			}
		}
	}
}
