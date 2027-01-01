//! Card images by their addresses: the art key of a card, the small image of one, and which
//! addresses may be fetched at all. Fetching them is `arbiter_x_play::fetch`; reading and
//! drawing an image is the client's.

use arbiter_x_kernel::CardId;

/// The largest image taken from the network.
pub const FETCHED_MAX: usize = 4 << 20;

/// The only host card images are fetched from: Riot's, where its card gallery keeps them.
pub const ART_HOST: &str = "https://cmsassets.rgpub.io/";

/// How wide a small image is asked, in pixels.
pub const SMALL_W: u32 = 180;

/// `url` asking for the image `SMALL_W` wide (its `w=` changed). None when it names no
/// width, or one no larger.
pub fn small_url(url: &str) -> Option<String> {
	let (path, query) = url.split_once('?')?;
	let mut smaller = false;
	let parts: Vec<String> = query
		.split('&')
		.map(
			|part| match part.strip_prefix("w=").map(str::parse::<u32>) {
				Some(Ok(width)) if width > SMALL_W => {
					smaller = true;
					format!("w={SMALL_W}")
				}
				_ => part.to_string(),
			},
		)
		.collect();
	smaller.then(|| format!("{path}?{}", parts.join("&")))
}

/// Whether `url` may be fetched: an image on Riot's host.
pub fn allowed_url(url: &str) -> bool {
	arbiter_x_play::remote::is_on(ART_HOST, url)
}

/// The art key of a card: its printing key without the pack prefix (`rb:ogn-001-298`).
pub fn key(card: &CardId) -> &str {
	card.0
		.split_once(':')
		.map_or(card.0.as_ref(), |(_, rest)| rest)
}

/// A fetcher of card images, kept in `cache`.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetcher(cache: std::path::PathBuf) -> Option<arbiter_x_play::fetch::Fetcher> {
	arbiter_x_play::fetch::Fetcher::new(cache, allowed_url, FETCHED_MAX)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The addresses a pack may name.
	#[test]
	fn only_riots_image_host_is_an_address() {
		assert!(allowed_url(
			"https://cmsassets.rgpub.io/sanity/images/d/live/abc-744x1039.png?accountingTag=RB&w=516&fm=webp&q=80"
		));
		for other in [
			"http://cmsassets.rgpub.io/a.png",
			"https://cmsassets.rgpub.io.example.org/a.png",
			"https://cmsassets.rgpub.io@example.org/a.png",
			"https://cmsassets.rgpub.io/a/../../b.png",
			"https://cmsassets.rgpub.io/a.png#x",
			"https://cmsassets.rgpub.io/a b.png",
			"https://cmsassets.rgpub.io/a\\b.png",
			"https://example.org/https://cmsassets.rgpub.io/a.png",
			"file:///etc/passwd",
			"",
		] {
			assert!(!allowed_url(other), "{other}");
		}
		assert!(!allowed_url(&format!(
			"https://cmsassets.rgpub.io/{}",
			"a".repeat(400)
		)));
	}
}
