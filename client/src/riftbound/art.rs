//! Card art from art packs: pack folders of `kind: arts` (`riftbound.arts/`, built by
//! `ax.py rift art`), on their own or beside card and deck packs, as a folder
//! or in any `*.axpak` zip. An art pack holds `manifest.json`, `index.json` (card id -> image
//! file and artist) and the images. Packs add up: each one adds its cards' images, a later pack
//! wins for a card both have, and each can be turned off (`set_enabled`): reading them is
//! `arbiter_x_pack::art`, and fetching what they only name `arbiter_x_kit_card::art`, shared
//! with every game. Images are JPEG or
//! WebP (WebP read by the pure Rust `image-webp`, as Skia here is built without it).
//!
//! A pack may also give the pictures of the tokens a game makes (`tokens:` in its index: the
//! token's name -> the card key of its image), the back of a card (the card `back-main`) and
//! icons (`icons:`: a name -> shapes, each an SVG path with a color or a gradient). Tokens are
//! found like any card; the back and the icons are the `Skin`, read by the drawing code through
//! `back` and `glyph`, which draw nothing when no pack has them (the caller then draws its own).
//!
//! A card of the index may name where its image is online (`url`) in place of a file: such a
//! pack holds no card art, only links (`ax.py rift art --links`). When fetching is on
//! (`set_fetching`, the player's setting), a card drawn without its image is asked of the
//! host (`wanted`), which gets it on its own and hands the bytes over (`deliver`); until then
//! the card is drawn without art. Only addresses of Riot's own image host are kept
//! (`allowed_url`), whatever a pack says. A card with a file in any pack keeps it: links fill
//! the gaps.
//!
//! Images are decoded off the frame, at the size they are drawn, and kept within a budget by the
//! card layer (`arbiter_x_kit_card::pictures`; `images.rs`): a pack's file is read by the thread
//! that decodes it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use arbiter_x_kernel::CardId;
use arbiter_x_kit_card::art::{CardArt, SMALL, Source};
#[cfg(not(target_arch = "wasm32"))]
use arbiter_x_kit_card::pictures::SMALLEST;
use arbiter_x_kit_card::pictures::{Found, Options, decode_webp, whole};
use arbiter_x_pack::art::{Listed, Part};
use arbiter_x_play::remote::Limits;
use serde_json::Value;
use skia_safe::{Color, Image, Path as Shape, Point, Rect};

mod glyphs;
mod images;
mod index;
mod pack;
#[cfg(test)]
mod tests;

pub use arbiter_x_play_rift::art::{FETCHED_MAX, allowed_url};
pub use glyphs::{BACK, BACK_DARK, BACK_RUNE, Glyph, back, glyph, glyph_inked, has_glyph};
pub use images::CARD_SOURCE;
#[cfg(test)]
pub(crate) use index::built;
pub use pack::{ArtPack, DEFAULT_ART};

use arbiter_x_play_rift::art::{key, small_url};
use glyphs::*;
use images::*;
use index::*;
