# Scenario format (`*.rrs.yaml`)

A **scenario** is an executable rules situation: a setup, the players' choices, and what must
be true at the end. Scenarios are the engine's main regression suite and its living rules
documentation, in `games/riftbound/tests/scenarios/`. The runner is
`games/riftbound/tools/scenario`; a field it does not know is refused. What is not built yet is
in section 9 only.

- **Readable by a judge**, not only by a programmer: YAML, and names instead of numeric ids.
- **Partial setups**: say what matters, the rest has defaults.
- **Test cards**: a scenario plays synthetic cards (`test:unit-3`), so an erratum of a real
  card changes none. They are the test pack,
  `games/riftbound/tests/packs/arbiter-x-test.cards/cards/`, one YAML file per feature.
- **Hidden information**: what one player sees can be checked apart from the whole state.
- **Outcomes that can be compared**: every run is held to a snapshot of all its events, so a
  change shows exactly which scenarios it touches.

A **puzzle** is a scenario with a `- bot: P1` step (`games/riftbound/tests/puzzles/`): a bot
plays that player's turn, the others pass, and `expect:` checks the outcome. Puzzles have no
snapshot and run with `arbiter-x-kernel-rift-cli puzzles`, not with `scenarios`. Check a new one
with the `solver` column, and that its outcome is the best play, not only a possible one.

---

## 1. Files

One folder per topic, one file per behavior. `engine/` has the engine's own steps (switches,
undo, consent); `rulings/` has answers of an official FAQ or a judge. Each `foo.rrs.yaml` has
its snapshot beside it, `foo.rrs.snap` (section 6).

## 2. Full example

`tests/scenarios/cost-keywords/repeat-runs-twice.rrs.yaml`:

```yaml
id: cost-keywords/repeat-runs-twice
title: Paying Repeat runs the spell's effect a second time, with its own target
rules: [keyword.repeat, chain.resolve]
sources:
  - { kind: core-rules, version: 2026-10-09, ref: "820.1.d, 820.2.a" }
tags: [keyword, cost, targeting]
ruleset: core-2026-10-09
seed: 1
setup:
  first_player: P1
  skip_mulligan: true
  players:
    P1: { hand: [test:barrage], runes: 1 }
    P2: { base: [test:unit-1, test:unit-3] }
script:
  # Barrage: 1 energy, deal 2 to a unit; Repeat 2 energy. Three runes pay both.
  - P1: { play: { card: test:barrage, target: "test:unit-1@P2", repeat: true, repeat_target: "test:unit-3@P2" } }
  - P1: pass
  - P2: pass
expect:
  decision: { player: P1, kind: main_action }
  state:
    players.P2.trash.count: 1
    players.P2.base.cards.@len: 1
    players.P2.base.cards.0.damage: 2
```

The header:

| Field | Meaning |
|---|---|
| `id`, `title` | the folder and file name; what it shows, in a sentence |
| `status` | `confirmed` (default), `disputed`, `pending-ruling`, `known-bug` |
| `rules` | the rule keys it shows (section 7) |
| `sources` | where the rule is, for a reader |
| `tags` | words to find it by |
| `ruleset` | `core-2026-10-09` |
| `mode` | `duel`, the one mode the engine plays |
| `seed` | what is shuffled and drawn at random (0 if left out) |
| `policy` | `solo` (default), `casual` (undo and switches need consent), `competitive` (no tabletop, no undo) |

## 3. `setup`

| Field | Meaning |
|---|---|
| `first_player` | `P1` or `P2` |
| `skip_mulligan` | `true`: both keep their hand |
| `ask_single` | `[P1]`: the players asked even a question with one answer, as a person is |
| `battlefield_controllers` | `{ 0: P1 }`, by battlefield |
| `battlefield_units` | `{ 0: { P2: [test:unit-3] } }`, ready |
| `validate_decks` | `true`: the deck construction rules are checked |
| `expect_setup_error` | the scenario passes only if the setup fails with this text |
| `players` | `{ P1: …, P2: … }`, below |

For each player, everything optional:

| Field | Meaning |
|---|---|
| `deck`, `rune_deck` | how many filler cards (39 and 12) |
| `main_deck` | `{ test:unit-1: 3, test:hero: 1 }`: the cards and their copies, in place of the filler. A YAML anchor `P1: &deck`, `P2: *deck` gives both the same |
| `hand` | replaces the opening hand |
| `deck_top` | the cards on top of the deck after the opening hand, the first on top |
| `trash` | the first at the bottom |
| `base` | permanents there, ready |
| `runes` | how many ready runes more |
| `points`, `xp` | what the player starts with |
| `legend`, `extra_legends` | `test:legend-scholar`; default `test:legend`, no abilities (rules: deck.extra-legends) |
| `battlefield` | the battlefield the player brings (`test:battlefield-7`) |

---

## 4. `script`

One step per line. A step a player takes must be legal, else the scenario fails, unless
`expect_error` follows it.

| Step | Meaning |
|------|---------|
| `P1: CHOICE` | `P1` answers the question asked |
| `until: CONDITION` | the first legal answer is given for everyone until `game_over`, `{ turn: N }` or `{ decision: { player: P1, kind: main_action } }` |
| `expect: { … }` | checks at this point, as the final `expect` (section 5) |
| `expect_error: …` | the step before must be refused |
| `bot: P1` | in a puzzle: a bot plays this player's turn |
| `switch`, `table`, `undo`, `propose`, `approve`, `reject` | the engine's own steps: strict or tabletop play, an edit by hand, undo and consent: `switch: tabletop` or `strict` (or `{ by, to }`); `undo: N` (or `{ by, to_entry }`); `propose: { by, switch }` or `{ by, undo }`; `approve` and `reject: { by, id }` (the last proposal with no id); `table: { by: P1, op: move_object, from: "hand:P1", index: 0, to: "trash:P1" }` |

**An object** is named `card[@controller][#n]` (`"test:unit-3@P2"`, `"test:tools#1"` for the
second copy: `#n` counts from 0). It is looked for on the board, then the chain, the trashes, facedown cards,
the hands, the legends and the banished cards.

**A choice in one word**: `pass`, `end_turn`, `keep`, `confirm_move`, `cancel_move`,
`cancel_play`, `no_target` (leave an optional target of a trigger out), `take_none` (a dig takes
nothing), `use`, `decline` (also the answer to `pay_unless`: pay to keep a spell, or let it be
countered), `recycle` and `keep_on_top` (Predict), `concede`.

**A choice with fields**:

| Choice | Meaning |
|---|---|
| `{ mulligan: [0, 2] }` | the places in hand of the cards set aside |
| `{ play: test:unit-3 }` | to the player's base |
| `{ play: { card, … } }` | with the fields below |
| `{ start_play: test:rain }` | only starts a play: its questions then come one by one, and `cancel_play` takes it back |
| `{ move: { units: [test:unit-3], to: "battlefield:0" } }` | start, select and confirm |
| `{ hide: { card: test:prowler, battlefield: 0 } }` | Hidden: put a card facedown |
| `{ activate: { card, target, targets, player, ability } }` | an ability of a permanent: `ability: 1` for the second. A battlefield every player may use is found too. What is not given is left to the next steps |
| `{ target: "test:unit-1@P2" }` | the target of an ability, or the unit killed for a replacement |
| `{ destination: "base:P2" }` | where an ability moves its unit (also `"battlefield:0"`) |
| `{ player: P2 }` | "choose an opponent" |
| `{ take: test:unit-3 }` | the card a dig takes, among those looked at |
| `{ discard: test:unit-3 }` | a card to discard |
| `{ mode: 1 }` | the mode of a "choose one" ability, from 0 |
| `{ fight: 1 }` | which staged fight comes first |
| `{ assign: "test:unit-1@P2" }` | combat damage |
| `{ order: test:berserker }` | the pending trigger put on the chain next; `{ card, nth: 1 }` for the second of its abilities that wait |
| `{ first: test:ward }` | which of several replacements of one death applies first |
| `{ pay: [fury, calm] }` | the domains of the runes recycled for a Power cost, `[]` for none. An ability that adds may be used before, with `activate`; the payment is then asked again (rules: cost.pay-with-abilities) |
| `{ pay_less_power: [] }` | the other price of "{1} or [Rainbow] less" (rules: cost.either) |

**The fields of `play`.** The engine asks a play one question at a time (rules: play.steps). The
runner answers each from these fields and first checks the whole play, so an illegal one
changes nothing.

| Field | Meaning |
|---|---|
| `card`, `to` | the card and where it goes (`"battlefield:0"`) |
| `target`, `target2`, `targets` | one target, a second, or the list in order for three or more (for "Do this N times", the same unit may be given again) |
| `to`, `to2` | for a spell that moves units: where the first and the second go |
| `player` | the player it chooses (not needed with only one possible) |
| `mode`, `modes` | the mode of "Choose one —", from 0; `[0, 2]` for "Choose two —" |
| `tag` | the tag a card names as it is played |
| `amount` | the Power a "pay any amount of Power" cost takes |
| `accelerate`, `additional`, `alternative` | `true`: that optional cost is paid |
| `repeat`, `repeats` | `true` for every Repeat cost; `[false, true]` for each on its own |
| `repeat_target`, `repeat_targets`, `repeat_to`, `repeat_modes` | the repeats' targets, destinations and modes, the first repeat's first |
| `cost`, `costs` | the object, or every object in order, an action cost takes (rules: cost.action); found in hand, the Champion Zone, facedown, the trash, then banishment |
| `exhaust` | the units a legend's "exhaust me and three friendly units" cost takes |
| `show_off` | the object shown, in hand or on the board |

---

## 5. `expect`

- `state:` paths on everything there is, hidden cards included.
- `views:` `{ P1: { … } }`: paths on what that viewer sees (`P1`, `P2`, `spectator`). This is how
  hidden information is tested.
- `winner:` `P1`, `P2`, `tie` (over, nobody won) or `none` (not over).
- `decision:` fields of the question asked: `{ player: P1, kind: main_action }`.

A path is the names of fields and the places in lists, joined by dots, in the JSON of
`GameView` (`players.P2.base.cards.0.damage`). `@len` is a list's length. A last field the view
leaves out reads as `null`.

---

## 6. Snapshots

Running a scenario is compared with `foo.rrs.snap` (shortened here):

```yaml
scenario: triggers/activated-ability-timing
ruleset: core-2026-10-09
state_hash: b110ae69ceade9c8      # changes with any state field: check the diff is only this line
enforcement: Strict
journal_len: 7
events:                           # omniscient, one JSON event per line
  - {"event":"game_started","first_player":"P2"}
  - {"event":"drew","player":"P1","object":108,"card":"test:filler-unit"}
  - ...
```

`arbiter-x-kernel-rift-cli scenarios` reports a scenario whose snapshot differs as "outcome changed" and writes
`foo.rrs.snap.new`; `arbiter-x-kernel-rift-cli scenarios DIR --snapshot` accepts the new snapshots. A
scenario with no snapshot fails (its outcome was never reviewed), and `--snapshot` never writes
the snapshot of a scenario that failed its expectations. Snapshots carry no engine version, so a
version bump leaves them unchanged.

---

## 7. Rule keys (why not official rule numbers)

Riot renumbers hundreds of rules in every Core Rules update. Official numbers are therefore **not** stable identifiers.

- The engine and scenarios use **semantic rule keys**: `turn.channel`, `chain.finalize`,
  `cleanup.lethal`, `combat.damage.assignment`, `keyword.tank`, `win.victory-score-check`...
- `games/riftbound/data/rules/index.yaml` maps each key to its official number(s), under the rules version they are of, plus a short
  paraphrase:

```yaml
combat.damage.assignment:
  summary: Attacker assigns first, then defender; lethal in full; Tank first, Backline last.
  official:
    core-2026-10-09: ["467.2", "467.2.c.5", "467.2.c.8"]
```

## 8. Coverage report

`arbiter-x-kernel-rift-cli coverage` cross-references:

- rule keys in `games/riftbound/data/rules/index.yaml` (and through it the official numbers of the Core Rules: `games/riftbound/data/docs/RULES.md`),
- `RuleKey("combat.damage.assignment")` uses in engine code (constants in `games/riftbound/engine/src/rules.rs`),
- `rules:` lists in scenarios,

and prints which rules have code but no scenario, and the reverse.

---

## 9. Not built yet

- **A new rules version**: running every scenario under another ruleset, a report of the
  outcomes that changed, and a comparison of two Core Rules texts that proposes the new numbers
  of each rule key. Today a change of rules is made in the engine, and the snapshots that
  changed are read one by one.
- **A whole board written in the file** (a turn in progress, items on the chain, a combat under
  way). Today a scenario reaches it from `setup` by its script.
- **A game exported as a scenario**: a saved game is played again with
  `arbiter-x-kernel-rift-cli replay FILE.axgame`, and its scenario is written by hand.
