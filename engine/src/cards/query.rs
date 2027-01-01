//! `Query`: which objects an aura, a group or a count is about.

use super::*;

/// Objects matched without being chosen, from a source's point of view: the units an aura
/// applies to ("Your Mechs", "Other friendly units here"), a group an effect applies to ("all
/// enemy units here"), what a count counts ("each exhausted unit you control"). The parts of a
/// target (`what`, `whose`, `at`, `other`; `at: here` is the source's battlefield, `combat` is
/// attacking or defending) plus a filter (`where`) and printed tags (any one of `tags`). In a
/// pack, a target name (`enemy_unit_here`) or the parts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Query {
	pub what: Chooses,
	pub whose: Side,
	pub place: TargetPlace,
	pub other: bool,
	pub filter: TargetFilter,
	/// "Your Mechs", "Bird, Cat, Dog, and Poro units": one of these printed tags.
	pub tags: Vec<String>,
}

/// The written parts of a `Query`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryParts {
	what: Chooses,
	#[serde(default = "any_side", skip_serializing_if = "is_any_side")]
	whose: Side,
	#[serde(default, rename = "at", skip_serializing_if = "is_board")]
	place: TargetPlace,
	#[serde(default, skip_serializing_if = "is_false")]
	other: bool,
	#[serde(default, rename = "where", skip_serializing_if = "is_no_filter")]
	filter: TargetFilter,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	tags: Vec<String>,
}

pub(super) fn is_no_filter(filter: &TargetFilter) -> bool {
	*filter == TargetFilter::default()
}

/// A query as written: a target name or its parts.
#[derive(Deserialize)]
#[serde(untagged)]
enum QueryRepr {
	Name(String),
	Parts(QueryParts),
}

impl Serialize for Query {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		match self.kind().name() {
			Some(name) if is_no_filter(&self.filter) && self.tags.is_empty() => {
				serializer.serialize_str(name)
			}
			_ => QueryParts {
				what: self.what,
				whose: self.whose,
				place: self.place,
				other: self.other,
				filter: self.filter,
				tags: self.tags.clone(),
			}
			.serialize(serializer),
		}
	}
}

impl<'de> Deserialize<'de> for Query {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		match QueryRepr::deserialize(deserializer)? {
			QueryRepr::Name(name) => TargetKind::named(&name).map(Query::from).ok_or_else(|| {
				serde::de::Error::custom(format!(
					"unknown query `{name}` (a target name or {{ what, whose, at, other, where, tags }})"
				))
			}),
			QueryRepr::Parts(parts) => Ok(Query {
				what: parts.what,
				whose: parts.whose,
				place: parts.place,
				other: parts.other,
				filter: parts.filter,
				tags: parts.tags,
			}),
		}
	}
}

impl From<TargetKind> for Query {
	fn from(kind: TargetKind) -> Self {
		Query {
			what: kind.what,
			whose: kind.whose,
			place: kind.place,
			other: kind.other,
			filter: TargetFilter::default(),
			tags: Vec::new(),
		}
	}
}

/// Friendly units anywhere (an aura's default: "Your units").
impl Default for Query {
	fn default() -> Self {
		Query::from(TargetKind::FRIENDLY_UNIT)
	}
}

impl Query {
	/// Units matching these parts.
	pub fn units(whose: Side, place: TargetPlace, other: bool) -> Self {
		Query::from(TargetKind::new(Chooses::Unit, whose, place, other))
	}

	/// The source itself ("I have …").
	pub fn me() -> Self {
		Query::from(TargetKind::ME)
	}

	/// The same query with this filter.
	pub fn filtered(mut self, filter: TargetFilter) -> Self {
		self.filter = filter;
		self
	}

	/// Its parts as a target kind (without the filter and tags).
	pub fn kind(&self) -> TargetKind {
		TargetKind::new(self.what, self.whose, self.place, self.other)
	}

	/// Only the source itself.
	pub fn is_me(&self) -> bool {
		self.what == Chooses::Source
	}
}
