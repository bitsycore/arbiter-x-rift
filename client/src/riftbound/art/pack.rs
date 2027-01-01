//! The art packs in use, and what was fetched for the cards that have only an address.

use super::*;

/// The default art pack's file name (a zip holding `riftbound.arts/`), looked for next to the
/// packs, next to the program and in `target/art`.
pub const DEFAULT_ART: &str = "riftbound-arts.axpak";

/// How many bytes of fetched images are kept in memory. A phone or a tablet keeps less, and so
/// does a browser's page once it was touched (`CardArt::tighten`).
const FETCHED_BYTES: usize = if crate::platform::PHONE {
	FETCHED_TIGHT
} else {
	96 << 20
};
const FETCHED_TIGHT: usize = 32 << 20;

/// What this game says of its cards' pictures.
const SOURCE: Source = Source {
	ruleset: RULESET,
	allowed: allowed_url,
	small: small_url,
	decoded: KEPT,
	decoded_tight: DECODED_TIGHT,
	fetched: Limits {
		held: FETCHED_BYTES,
		tight: FETCHED_TIGHT,
		largest: FETCHED_MAX,
	},
};

pub struct ArtPack {
	/// The packs, the images decoded and those fetched.
	pub(super) shared: CardArt,
	/// Token name -> the card key of its image, from the enabled parts.
	pub(super) tokens: HashMap<String, String>,
	/// Names this pack when it owns the skin (0 until it does).
	pub(super) skin: std::cell::Cell<u64>,
}

impl std::ops::Deref for ArtPack {
	type Target = CardArt;

	fn deref(&self) -> &CardArt {
		&self.shared
	}
}

impl Default for ArtPack {
	/// No pack; images are decoded in the frame that draws them until the program runs
	/// (`Pictures::set_at_once`).
	fn default() -> ArtPack {
		let shared = CardArt::new(SOURCE);
		shared.pictures.set_at_once(true);
		ArtPack {
			shared,
			tokens: HashMap::new(),
			skin: Default::default(),
		}
	}
}

impl ArtPack {
	/// The art packs at `path` (see `add_path`).
	#[cfg(test)]
	pub fn load(path: &Path) -> Result<ArtPack, String> {
		let mut art = ArtPack::default();
		art.add_path(path)?;
		Ok(art)
	}

	/// Adds the art packs at `path`: a zip (`*.axpak`), a pack folder, or a folder of pack
	/// folders and zips. Card and deck packs there are passed over. Returns how many art packs
	/// were added.
	pub fn add_path(&mut self, path: &Path) -> Result<usize, String> {
		let added = self.shared.arts.add_path(path);
		self.reindex();
		added
	}

	/// Adds the art packs of a zip given as bytes (the browser, which has no files).
	#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
	pub fn add_bytes(&mut self, label: &str, bytes: Vec<u8>) -> Result<usize, String> {
		let added = self.shared.arts.add_bytes(label, bytes);
		self.reindex();
		added
	}

	/// Takes the tokens, the icons and the backs of the packs in use; every image is looked
	/// for again.
	fn reindex(&mut self) {
		self.tokens.clear();
		let mut glyphs = HashMap::new();
		for part in self.shared.arts.parts().iter().filter(|part| part.enabled) {
			self.tokens.extend(tokens(part));
			glyphs.extend(icons(part));
		}
		self.pictures.forget();
		let backs = [BACK, BACK_RUNE, BACK_DARK]
			.into_iter()
			.filter_map(|name| {
				let image = whole(&self.arts.picture(name)?.read()?, KEPT.other)?;
				Some((name, image))
			})
			.collect();
		if self.skin.get() == 0 {
			static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
			self.skin
				.set(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
		}
		SKIN.set(Skin {
			owner: self.skin.get(),
			backs,
			glyphs,
		});
	}

	/// The art key of a card: a token's is the key of its kind's image (`token:recruit:1`).
	pub(super) fn art_key<'a>(&'a self, card: &'a CardId) -> &'a str {
		if let Some(rest) = card.0.strip_prefix("token:")
			&& let Some(key) = self.tokens.get(rest.split(':').next().unwrap_or(rest))
		{
			return key;
		}
		key(card)
	}

	/// Whether a pack has `card`'s image as a file (read at once, never fetched).
	pub fn holds(&self, card: &CardId) -> bool {
		self.arts
			.get(self.art_key(card))
			.is_some_and(Listed::packed)
	}

	/// Whether `card`'s image is on its way from the host (asked now, if it was not).
	pub fn awaited(&self, card: &CardId) -> bool {
		matches!(self.find(self.art_key(card)), Found::Awaited)
	}

	/// The art packs, in the order they were added.
	pub fn parts(&self) -> &[Part] {
		self.arts.parts()
	}

	/// Turns an art pack on or off (by its position in `parts`; the Settings page's Packs tab).
	pub fn set_enabled(&mut self, part: usize, enabled: bool) {
		self.shared.arts.set_enabled(part, enabled);
		self.reindex();
	}

	/// The cards printed landscape (battlefields), whose sideways images are turned upright.
	pub fn set_landscape<'a>(&mut self, cards: impl IntoIterator<Item = &'a CardId>) {
		let keys = cards.into_iter().map(key);
		let keys = keys.flat_map(|key| [key.to_string(), format!("{key}{SMALL}")]);
		self.shared.pictures.set_sideways(keys.collect());
	}

	/// How many cards have an image.
	pub fn len(&self) -> usize {
		self.arts.len()
	}

	pub fn is_empty(&self) -> bool {
		self.arts.is_empty()
	}

	pub fn artist(&self, card: &CardId) -> Option<&str> {
		self.arts.get(self.art_key(card))?.artist.as_deref()
	}
}

impl Drop for ArtPack {
	/// Its back and icons go with it, unless another pack's took their place.
	fn drop(&mut self) {
		let _ = SKIN.try_with(|skin| {
			if let Ok(mut skin) = skin.try_borrow_mut()
				&& skin.owner == self.skin.get()
				&& skin.owner != 0
			{
				*skin = Skin::default();
			}
		});
	}
}
