//! The cards' images, kept decoded by the card layer (`arbiter_x_kit_card::pictures`): how much of
//! them, which one a card needs.

use super::*;

/// How many bytes of decoded art are kept: about 125 cards of 516 by 720 with mipmaps, or four
/// times as many at half size (a game's two decks fit; drawn faces are kept apart, by the
/// painter). A phone or a tablet keeps less (`DECODED_TIGHT`): about a game's cards at a hand
/// card's size; the system ends an app that holds too much. A browser's page starts with the
/// computer's share and takes the phone's at the first touch (`CardArt::tighten`): a page
/// cannot tell what it runs on before.
pub(super) const DECODED_BYTES: usize = if crate::platform::PHONE {
	DECODED_TIGHT
} else {
	256 << 20
};
pub(super) const DECODED_TIGHT: usize = 96 << 20;

/// How the art packs' images are kept.
pub(super) const KEPT: Options = Options {
	budget: DECODED_BYTES,
	// The art pack's size.
	long: 720.0,
	other: Some(decode_webp),
};

/// The long side of a printed card over its short side.
const CARD_RATIO: f32 = 1.4;

/// The part of a card image a whole card face draws from at most (the printed card fills it;
/// a clean face crops its art window from it, a little enlarged).
pub const CARD_SOURCE: Rect = Rect {
	left: 0.1,
	top: 0.1,
	right: 0.9,
	bottom: 0.9,
};

impl ArtPack {
	/// Starts decoding `cards` off the drawing thread, at the size a hand card of `width` design
	/// units needs. For cards that stay wanted (a game's decks): each is fetched and decoded
	/// however long it takes.
	pub fn prefetch<'a>(&self, cards: impl IntoIterator<Item = &'a CardId>, width: f32) {
		self.prefetch_at(cards, width, true);
	}

	/// As `prefetch`, for what a list shows now and is about to show, asked again at each
	/// drawing: a card the list scrolled past is no longer fetched (`wanted`) nor decoded, and
	/// what is asked now is decoded before what was asked earlier.
	pub fn prefetch_shown<'a>(&self, cards: impl IntoIterator<Item = &'a CardId>, width: f32) {
		self.prefetch_at(cards, width, false);
	}

	fn prefetch_at<'a>(&self, cards: impl IntoIterator<Item = &'a CardId>, width: f32, stay: bool) {
		let keys = cards.into_iter().map(|card| self.art_key(card));
		let size = (width, width * CARD_RATIO);
		(self.shared).prefetch(keys, size, CARD_SOURCE, stay);
	}

	/// The key and size a small image of `id` is kept under: its own image at the smallest
	/// size, or, for a card with only an address whose full image has not come, the small one
	/// fetched for it.
	#[cfg(not(target_arch = "wasm32"))]
	fn small_size(&self, id: &str) -> (String, u8) {
		let (key, own) = self.small_key(id);
		(key, if own { SMALLEST } else { 8 })
	}

	/// A card's image for a drawing that shows little of it (a blurred wall of art): the
	/// smallest size kept and, for a card with only an address, fetched small. None until it is
	/// there; never a stall. In a browser, the image as `image` gives it, at the smallest size.
	pub fn small(&self, card: &CardId, canvas: &skia_safe::Canvas, source: Rect) -> Option<Image> {
		#[cfg(not(target_arch = "wasm32"))]
		{
			let _ = source;
			let (key, size) = self.small_size(self.art_key(card));
			self.pictures.small(canvas, &key, size, || self.find(&key))
		}
		#[cfg(target_arch = "wasm32")]
		self.image(card, canvas, Rect::from_wh(1.0, 1.0), source)
	}

	/// Starts what `small` needs for `cards`, ahead of their first drawing.
	pub fn prefetch_small<'a>(&self, cards: impl IntoIterator<Item = &'a CardId>) {
		self.ahead(|| {
			for card in cards {
				let id = self.art_key(card);
				#[cfg(not(target_arch = "wasm32"))]
				{
					let (key, size) = self.small_size(id);
					self.pictures.ready(&key, size, || self.find(&key));
				}
				#[cfg(target_arch = "wasm32")]
				self.find(id);
			}
		});
	}

	/// The card's whole printed image (upright), large enough for its part `source` (fractions
	/// of the image) to cover `dest` on `canvas`.
	pub fn image(
		&self,
		card: &CardId,
		canvas: &skia_safe::Canvas,
		dest: Rect,
		source: Rect,
	) -> Option<Image> {
		let id = self.art_key(card);
		(self.pictures).image(canvas, id, dest, source, || self.find(id))
	}
}
