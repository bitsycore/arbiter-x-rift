//! What a card's numbers may ask of the engine: a pack may be a stranger's, and a number in it
//! can drive a loop.

use serde_json::Value;

use super::*;

/// The highest number a card may have written anywhere (a cost, a Might, a count, a keyword's
/// value), and the lowest below zero.
pub const NUMBER_MAX: u64 = 99;

/// How many effects that repeat another (`REPEATING`) may hold one another.
pub const REPEATS_MAX: usize = 2;

/// The effects that run the effect they hold several times.
const REPEATING: [&str; 5] = ["times", "each", "each_player", "up_to", "burn"];

/// What is out of bounds in a card, for the person who wrote it; none: nothing.
pub(super) fn out_of_bounds(card: &CardDef) -> Option<String> {
	// As written in a pack: every number a card has is there, whatever block holds it.
	let written = serde_json::to_value(card).ok()?;
	in_value("card", &written, 0)
}

/// The first thing out of bounds in `value`, the field `name`, inside `repeats` repeating
/// effects.
fn in_value(name: &str, value: &Value, repeats: usize) -> Option<String> {
	match value {
		Value::Number(number) => {
			let size = number
				.as_i64()
				.map_or_else(|| number.as_u64(), |number| Some(number.unsigned_abs()));
			size.is_none_or(|size| size > NUMBER_MAX)
				.then(|| format!("`{name}: {number}` is over the limit of {NUMBER_MAX}"))
		}
		// A keyword with its value: `assault:2`.
		Value::String(text) => {
			let (_, value) = text.split_once(':')?;
			Keyword::parse(text)?;
			let digits = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
			let fits = value.parse().is_ok_and(|value: u64| value <= NUMBER_MAX);
			(digits && !fits).then(|| format!("`{text}` is over the limit of {NUMBER_MAX}"))
		}
		Value::Array(values) => values
			.iter()
			.find_map(|value| in_value(name, value, repeats)),
		Value::Object(fields) => {
			let repeating = fields
				.get("do")
				.and_then(Value::as_str)
				.is_some_and(|name| REPEATING.contains(&name));
			let repeats = repeats + usize::from(repeating);
			if repeats > REPEATS_MAX {
				return Some(format!(
					"more than {REPEATS_MAX} repeating effects ({}) inside one another",
					REPEATING.join(", ")
				));
			}
			fields
				.iter()
				.filter(|(name, _)| *name != "text")
				.find_map(|(name, value)| in_value(name, value, repeats))
		}
		Value::Null | Value::Bool(_) => None,
	}
}
