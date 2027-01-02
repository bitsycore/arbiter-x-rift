# Riftbound on Arbiter X: working notes

Riftbound as a game of Arbiter X: its rules, its bots, its tools, its card data and its
table in AxTable. This repository (`arbiter-x/arbiter-x-rift`) is the whole game. It is
cloned into `games/riftbound` of an Arbiter X checkout (`arbiter-x/arbiter-x`, which
ignores that folder) and builds only there: every path below is written from the root of
that checkout, where the commands run. `git` commands for the game run in
`games/riftbound`.

Read the root's `CLAUDE.md` first: the kernel, the client's shell, the conventions every part
follows (names, Rust, line endings, docs, commit identity, no backward compatibility) and
how a change is verified. This file adds what is Riftbound's: how the engine works, how a
card feature is built, the checks, where things stand.

Its documents (`games/riftbound/docs/`): `CARD_FORMAT.md` (card YAML), `SCENARIO_FORMAT.md`
(rules tests); in `games/riftbound/data/docs/`, `RULES.md` (the official rules, online: no local copy), `card-rulings.md` (what FAQs, patch notes and rules say about
single cards: read it before a card, and add every card ruling found there); in `docs/` again, `DESIGN.md`
and `TABLE.md` (its table: the look and the decisions, the code, art packs, games with
another player, what a build may hold), `DEPLOY.md` (its public page on a server), `TODO.md`
(what is left). What players report comes as a zip in the server's folder (Report a bug, in
the game: DESIGN.md section 1) or as an issue of this repository on GitHub: there is no bug
report file here.

## Layout

Two Cargo workspaces, each with its lock file: the rules, bots and tools
(`games/riftbound/Cargo.toml`, built into the root's `target`) and the table
(`games/riftbound/client`, built into `target/gui`, which needs SDL and Skia). A cargo command
runs in the workspace's folder, or from the root with `--manifest-path
games/riftbound/Cargo.toml`. The kernel, the pack container and the client's shell are named
by path with the version this game was written for (`arbiter-x-kernel = { path =
"../../kernel", version = "0.11" }`): raise it when the game needs a newer one.

In `games/riftbound/`:

- `engine/` (`arbiter-x-kernel-rift`).
- `bots/` (`arbiter-x-kernel-rift-bots`, `src/`: `eager.rs` EagerBot, `tactical.rs` TacticalBot,
  `tuning.rs` its habits, `reads.rs`, `search.rs` the evaluator, the prior and the levels
  `NOVICE`, `CASUAL`, `SKILLED`, `EXPERT`: one bot, weakened: 250 nodes with noise 60 and
  30 (a mistake on purpose never costs a point: `SLIP`), 1,500 nodes, 6,000 nodes with
  `rethink`; the kernel's search: the root's
  `docs/kernel/ARCHITECTURE.md` section 3.3).
- `tools/`: `cli/` (`arbiter-x-kernel-rift-cli`: scenarios, puzzles, self-play, tournament, judge,
  packs; `puzzles.rs` with `puzzles/solver.rs` and `puzzles/turn.rs`), `scenario/` (the
  runner: `format.rs`, `steps.rs`; expectations and snapshots are the root's `scenario/`),
  `scripts/` (`ax.py rift`).
- `tests/`: `scenarios/<topic>/`, `puzzles/` (positions for the bots), `packs/` (the test
  pack `arbiter-x-test.cards/`, `fuzz-main-deck.txt`).
- `data/` (`data/README.md`): everything about Riot's material, which is not under the MIT
  license (the code is): a repository of its own, `arbiter-x-rift-data`, a submodule here. `cards/` (the card list, generated from the
  tcgexplorer catalogue by `ax.py rift catalog`; the recognizer's input), `packs/` (below),
  `printings/` (`arbiter-x-kernel-rift-printings`: reads the card list, no rules), `recognizer/`
  (`arbiter-x-kernel-rift-recognizer`: card text to behavior, build-time only; `manual.yaml`, the
  wordings read by hand), `rules/` (rule keys in `index.yaml`), `docs/` (the rules
  and the rulings), `positions/` (real cards laid out for the table's tests), `scripts/` (the `ax.py rift` commands
  about cards, decks, positions and the art pack). Its two crates are members of this workspace.
- `client/play/` (`arbiter-x-play-rift`): the game below its screen, for any client (no window, no
  toolkit): sessions, bots beside the program, meeting someone (rooms) and games online, what comes before
  a game (dice, battlefields, sideboarding), decks and packs, the history,
  statistics, the review (`docs/PLAY.md`; `examples/terminal.rs` is a whole client). What
  draws nothing goes there, and what any game would want in the root's `table/play/`.
- `client/` (`arbiter-x-table-rift`, a workspace of its own, built into `target/gui`): its
  table (`src/riftbound/`, the only place that names the Riftbound engine in a client)
  and its tests (`src/tests/`). It holds no program.
- `ax_game.py`: what the project's scripts take from this game (`tools/axgames.py` at the
  root): the `ax.py rift` command and its help, its checks for `ax.py verify`, its long runs
  for `ax.py selfplay`, its client's crate and what a build takes (its packs zipped, the art
  pack, the public page's art).

**Packs** (`games/riftbound/data/packs/`, pack folders): `riftbound.cards` (text and
behavior, one file per set, built by `pack build`; its ban list, `bans/standard.txt`, kept by hand); `riftbound-starter.decks` (the official starter
decks, level 1) and `riftbound-meta.decks` (levels 2 to 4, legal under the ban list): one
list per file, a folder per legend, edited by hand, no build step;
`riftbound-bot.knowledges` (`usage/`: by legend, each card's share of decks), written by
`arbiter-x-kernel-rift-cli pack usage --from games/riftbound/data/packs --out
games/riftbound/data/packs/riftbound-bot.knowledges --version X.Y.Z` after the deck lists
changed (`SOURCES.md` in the pack). No other source: nobody else's statistics go in it.

The engine and the client never compile Riot data in: it is loaded at runtime from packs (the
recognizer, a build tool, holds `manual.yaml`). The distribution
zips the cards and the starter decks into `riftbound.axpak`, the file the game needs, and each other pack into its own (`riftbound-meta-decks.axpak`, `riftbound-bot-knowledges.axpak`; `pack zip`; a page's one file has them all), its YAML written again as JSON: the
client that is given away holds no YAML reader (the engine's `yaml` feature is for the tools
and the tests).

## How the engine works (Riftbound)

All in `games/riftbound/engine/src`. `timing.rs` holds the types, the re-exports and the
read-only queries; `timing/` almost all game logic, one file per concern: `board`, `costs`,
`cost_changes`, `power`, `resources`, `targets`, `checks` (with `counted`), `choices`,
`play_steps`, `play`, `pay`, `resolve`, `effects` (amounts, the chain), `wrappers` (`execute`:
effects that hold effects), `leaves` (`execute_leaf`: effects that do one thing, sent to
their family: `leaf_damage`, `leaf_might`, `leaf_cards`, `leaf_board`, `leaf_plays`,
`leaf_turn`), `actions` (what effects do to cards and players), `triggers`, `moves`,
`combat`, `deaths`, `cleanup`, `flow`, `turn` (`impl Ctx`: setup, mulligans, phases,
`advance`, scoring, the end). The card model is `cards.rs` (the re-exports) and `cards/`:
`basics`, `query`, `card` (`CardDef`, `CardPool`), `costs`, `counts`, `triggers`, `checks`,
`targets`, `keywords`, `effects` (the `Effect` enum), `effect_parts`, `effect_reads`
(`slots`, `kinds`, …). The state is `state.rs`, with the open question and its drafts in
`state/prompts.rs`.

- **Decisions.** The engine runs until a player must decide, then stops with
  `Pending::Awaiting { player, decision }` (`decision.rs`: `Decision`, `Choice`). Every legal
  answer is listed (`timing_choices`); `game.rs` `apply_choice` dispatches the answer. Bots
  and UIs only ever pick from the list. `main_phase_step` (and `phase_window` outside the
  Main Phase; `timing/flow.rs`) decides what is asked next: an open prompt first (payment,
  play, predict, discard, move), then combat damage, triggers, priority, Focus, staged
  fights, the turn's action.
- **One open question at a time**: `GameState.prompt` (`Prompt`, `state/prompts.rs`: Move,
  Play, Target, Activate, Destination, UseAbility, Mode, Predict, Pay, Discard, Dig, Resolve,
  Unless, PayOr, Rechoose, Replace, Token, Pick). The rest of a sequence a prompt interrupted
  waits in `GameState.resume`.
- **Playing a card is staged** (rules: play.steps). `Choice::Play { card }` opens
  `Prompt::Play(PlayDraft)`; `Decision::Play { card, step, to, targets }` then asks one
  `PlayStep` at a time, answered with `Choice::Destination`, `Target`, `NoTarget`,
  `OptionalCost { pay }` or `CancelPlay`. In `timing/play_steps.rs`: `next_step`,
  `step_answers`, `feasible` (a draft can still be finished and paid; its cost only grows, so
  only the cheapest answer is tried unless later targets depend on this one), `play_answers`,
  and `advance_play`, which answers single-answer steps itself, then pays and plays. Hosts
  check a whole play first with `PlayDraft::answers` / `answered`. An effect can start a play
  too (`{ do: play }`, `play_by_effect`): the same draft with `by_effect` set (pay, ignore,
  ignore_energy), from any zone, at any speed, not Flow, no `CancelPlay`; the rest of the
  effect waits in `resume`, and a card that just moved is found again with `became`.
  Activated abilities, Hide and Standard Moves are separate choices (moves are staged too:
  `StartMove`, `SelectMover`, `ConfirmMove`).
- **Costs**: `play_cost`, `activate_cost` (`timing/costs.rs`), the board's changes and
  `discount` (`cost_changes.rs`), `power_options` (`power.rs`), `resource_sources`,
  `payment_sources`, `payable_for` (`resources.rs`). A Power cost with several ways to pay
  asks `Decision::PayPower`; so does a cost that an ability which only adds could help pay
  (a Seal, a Gold token): a play is offered when the runes with those abilities can pay it.
- **Activated abilities**: `Choice::Activate { source, index, target }` names the first
  target; a player to choose and later targets are asked one at a time (`Prompt::Activate`,
  `Decision::ChoosePlayer` / `ChooseTarget`), then the cards its cost takes, with the same
  `ChooseTarget`: `open_activation` says which of the two is asked. Single answers are not
  asked (but to a person: `ask_single`), only activations
  that can be finished are offered (`activation_feasible`), and it is paid (Deflect for
  every target) once all are chosen.
- **Effects** (`cards/effects.rs` `Effect`, serde-tagged `do:`; 109 names, one table:
  `effect_names!` in `pack/blocks.rs`, a new effect is one line there): leaves and wrappers
  (`then`, `each`, `where`, `may`, `if`, `if_you_do`, `pay`, `times`, `choose`,
  `its_controller`, …). `Effect::slots()` lists the targets a play chooses, in order;
  `kinds()` the written target kinds. A chain item holds `target` and `later_targets`;
  `bind()` hands each instruction its targets in order, `it` is the last one chosen and `me`
  the source. Every block: `CARD_FORMAT.md` section 2.3, a heading per family.
- **Amounts and checks**: `Amount` (a number, a count, the Might of `me` or `it`); `Query`
  (target parts + filter + tags) for auras, groups and counts, one evaluator `in_query`;
  `Condition = Logic<Check>` evaluated by `holds`.
- **Targets**: `TargetKind` is its parts: `what`, `whose`, `place`, `other` (names in
  `TargetKind::NAMED` are shorthand). `candidates` and `valid_targets` find them;
  `slot_targets` adds the slot's filter, "here" for hidden cards and the `Pairing` with
  earlier targets (Distinct, SameBattlefield, MaySame).
- **Triggers**: `When { on, who, filter, together }` (`When::NAMED`); `happened(on,
  subjects)` fires a card's own triggers and watchers; keyword triggers are rows of
  `Keyword::TRIGGERS`. `flush_triggers` orders them, asks "you may", modes, the player and
  each target in turn (kept in the `PendingTrigger`), pays Deflect, then puts them on the
  chain.
- **Characteristics**: `effective_card` (`timing/board.rs`) merges the printed card with
  grants (Empowered, Equipment, auras, keywords given this turn); `might` reads it.
- **What is kept between two changes**: `GameState.revision` names one content of a state;
  the rules reach the state through `Tracked` (`Ctx.state`), which takes a new revision when
  they ask to change it (`kernel/src/revision.rs`: `Revision`, `Revised`, `Tracked`, the memos
  `Kept` and `KeptAll`). `effective_card`, the board's cost changes, the resource sources,
  the units on the board, the valid targets of a kind and the objects with an aura (with the
  attached gear) are kept per revision. Never hand a plain `&mut GameState` to code that
  reads the board and then changes it; code outside the rules that changes a state calls
  `GameState::touch` first. A write gives a new revision even when it changes nothing: where
  the rules write a field at every step (a cleanup, the end of a resolution), they write it
  only when it differs. Speed is measured with `--features prof` (`kernel/src/prof.rs`): the
  fuzz for the rules alone, `judge --bot skilled --against casual --games 2 --seed 3` for
  what a searching bot costs. Where the time goes, function by function: `samply` (in
  cargo's bin) with the Windows Performance Toolkit (`winget install --id
  Microsoft.WindowsADK`), from an administrator shell, on a build with symbols
  (`CARGO_PROFILE_RELEASE_DEBUG=true cargo build --release -p arbiter-x-kernel-rift-cli --target-dir
  ../../target/sym`): `samply record --save-only -o FILE.json.gz -- PROGRAM ARGS`; the
  addresses of the file are named with `llvm-symbolizer --obj=PROGRAM --relative-address`.
- **Cards by id**: `CardPool::get` finds a card by the address of its id's text when the id
  is the pool's own (`CardPool::intern`, as every object made by the rules holds), by the
  text otherwise. Give a new object `self.pool.intern(card)`, not a copy of another text.
- **Objects**: `GameState.objects` holds every object ever made, each shared with the
  state's copies and with its hash kept (`Arc<Hashed<GameObject>>`, made by
  `GameObject::shared`). One is read as a `GameObject` and changed only through
  `GameState::object_mut` (or `Arc::make_mut(..).change()`), which copies it if a copy of the
  state shares it and forgets its hash: change one only when something differs (the
  Expiration step asks `GameObject::expires` first). What is on the board is read from the
  zones' lists (`board_ids`), not from every object.
- **Hidden information**: `view.rs` builds each viewer's `GameView` and redacts events; the
  `hidden_info` test checks no view leaks a hidden card. `view::imagine` builds the states
  bots search on, from what the player may know.
- **Tests run on optimized rules** (`profile.dev.package` in `Cargo.toml`: the engine, the
  kernel and every dependency at `opt-level = 2`, the test code itself plain).
- **Packs** (`pack.rs` and `pack/`: `blocks`, `cards`, `decks`, `knowledge`, `shelf`): a
  manifest of required blocks (effect, keyword, ability names) and a status per card
  (implemented, partial, missing). The synthetic test cards (`test_pool()`, feature
  `test-cards`) are the test pack's files,
  `games/riftbound/tests/packs/arbiter-x-test.cards/cards/` (YAML, one file per batch of
  features, built in by `test_cards.rs`, which names each file; the comment above a card is
  its text). The fuzz deck's Main Deck is a list,
  `tests/packs/fuzz-main-deck.txt` (read by `mixed_test_deck` in `setup.rs`). The workspace
  dependency on `arbiter-x-kernel-rift` (`games/riftbound/Cargo.toml`) has `default-features =
  false`: a crate that calls
  `test_pool()` or `mixed_test_deck()` must ask for `test-cards` in its `Cargo.toml`.

## Conventions

The root's, and these:

- **A card is named by its id outside `data/`** (`ogn-003-298`: comments, docs, scenario titles,
  the table's tests, which spell it with `said("{ogn-003-298}")`), and an example or a test card
  has a made-up name: no card's, no champion's. What the rules name (runes, tags) stays. Deck
  lists keep names; an id is read there too.
- **Three repositories**: a change that needs the kernel, the client's shell or the scripts
  is committed in Arbiter X first, then here, with the version this game names beside
  the path raised when it needs the newer one; both are checked together (`ax.py verify`
  from the root covers this game) before either is pushed. `.gitattributes` here keeps
  every text file LF, as Arbiter X's does. `data/` is a submodule: a change in it is committed
  in `data/` first, on its `main`, then here, where the commit holds the one it points to (`git
  add data`), with the code that needs it; `data/` is pushed first (`git push
  --recurse-submodules=check` refuses the other order). After a clone or a pull: `git submodule
  update --init`, then `git -C data switch main` before a change. Links into `data/` in the
  documents are addresses of its repository: GitHub follows none through a submodule.
- **Commits**: one per feature, as Conventional Commits (since 2026-12-27, the root's
  notes): `type(scope): summary`, the scope a part of the game (`engine`, `bots`, `table`,
  `recognizer`, `pack`, `tools`), then a body that says what changed and ends with the
  pack coverage move ("4 scenarios, 4 test cards; card pack 0.8.0 (130 -> 169 complete
  cards)"). Commit with `git add -A` (`.claude/` is ignored: **never commit
  it**), then push to `main`.
- **Data policy**: Riot data is loaded at runtime only; card art is never committed (Riot
  owns it); never publish win rates from bot games (the tournament's report stays local). A
  build that is given away never holds the art pack; it may hold the pack
  of image addresses (`ax.py rift art --links`: no card image, each streamed from Riot's host
  when the player allows it), and so does the page for a public site (`ax.py table
  release-web`).
- **Rule keys** (`games/riftbound/data/rules/index.yaml`) name rules instead of official numbers;
  every new mechanic gets a key (also a constant in `rules.rs` if a decision uses it), and
  scenarios point to keys. A test fails if a key used in code is missing from the index.
- **Releases**: `rift-vX.Y.Z` (the version in `games/riftbound/Cargo.toml`, and the same
  number in `client/Cargo.toml`) and `riftdata-vX.Y.Z` (the card pack's version, in
  `data/packs/riftbound.cards/manifest.yaml`, set by `pack build --version`; the deck packs
  get no tag), a tag of the data repository. Cutting one: `python3 ax.py audit` (`cargo audit` and `cargo deny check` in
  the four workspaces, the root's `deny.toml`), `ax.py verify`, `ax.py verify --slow` and
  `ax.py selfplay`, the version set, the two lock files refreshed and committed, then
  annotated tags (`git tag -a rift-vX.Y.Z -m "..."`) pushed, after the kernel's or the
  client's own when it needs a newer one. A tag's message names the Arbiter X commit the
  game was checked with (`git -C ../.. rev-parse --short HEAD`, from this folder: "with
  arbiter-x a99e8a7"): the manifests name version ranges, and only that commit builds the
  tag again exactly. A build says both (`ax.py table version`, the About page). There is no
  releases page: what a release holds is `git log`.
- **Lock files**: a version raised in Arbiter X (the kernel's, the shell's, a kit's) makes
  this game's two lock files stale, and `ax.py verify` fails (`--locked`: "cannot update
  the lock file") until they are refreshed: `cargo update -p arbiter-x-kernel` (the crate
  raised) in `games/riftbound` and in `games/riftbound/client`, as in the root's two
  workspaces, then commit them with the version this game names beside the path.
- **Version info**: each crate here gives `version_info()`, as every library of the project
  does; the table lists its own for the shell (`Entry::libraries`), and its About page
  (`front/about.rs`, reached from the hub) adds the cards, the packs read and the art
  packs, with a Copy for a report. `arbiter-x-kernel-rift-cli version` prints the tools'.
- **The card list** comes from the tcgexplorer catalogue (the source of truth): a wrong
  type or domain is fixed there and re-imported, never patched here.

## How a feature is built

Work **block-first, not card-first** (since 2026-12-10): before adding a variant, check
whether it is a parameter of an existing block (a `Query`, a `Check` count, a filter field,
an `Amount`). `ax.py rift census` counts the blocks every card's text asks for.

1. **Engine** (`games/riftbound/engine/src`): the card model in `cards/` (a new keyword is a
   `Keyword` variant with its name; a new target part needs `candidates()` in
   `timing/targets.rs`), the logic in `timing/`, new decisions in `decision.rs` (and their
   rule key in `game.rs` `rule_for`), events in `event.rs` (and their line in `view.rs`
   `redact` and `narrate/events.rs`), state in `state.rs` (a prompt or a draft in
   `state/prompts.rs`). A new effect name is one line of `effect_names!` in `pack/blocks.rs`.
2. **Recognizer** (`games/riftbound/data/recognizer/src/`): card text -> behavior, run only
   by `pack build`. One file per family: `convert` (one card entry to a `CardDef`),
   `keywords`, `effects` (`parse_effect`), `single` (one instruction), `targets`,
   `conditions`, `costs`, `auras`, `tokens`, `triggers`, `activated`, `digs_and_plays`,
   `pairs_and_players`, `manual` (reads `games/riftbound/data/recognizer/manual.yaml`),
   `errata` (a functional erratum swaps the printed clause before the text is read),
   `unread` (the lines no reader understood); `lib.rs` keeps `recognize` and the loaders.
   Unit tests: `tests.rs` and `tests/`, one file per family.
3. **Other crates** follow new variants: `games/riftbound/tools/scenario` (new steps),
   `games/riftbound/bots` (how bots answer new decisions), `games/riftbound/client` (its own workspace).
4. **Scenarios**: in `games/riftbound/tests/scenarios/<topic>/` (the folder of its topic if
   there is one, else a new one named by the topic, no number), one file per behavior, with
   new test cards in the test pack (YAML, the file of their feature) and in the fuzz deck (a
   line at the end of `tests/packs/fuzz-main-deck.txt`). Then `arbiter-x-kernel-rift-cli scenarios
   <dir> --snapshot` and read the snapshot events before accepting.
5. **Pack**: write the test pack's manifest again and rebuild the card pack with a bumped
   version, then compare the implemented sets (no card may be lost).
6. **Docs**: CARD_FORMAT (YAML reference), SCENARIO_FORMAT (new steps), TODO (remove an item
   once done), the status below, `games/riftbound/data/rules/index.yaml` keys, `card-rulings.md`.
7. **Verify and commit**; long runs, push and distribute after many features (below).

A wording found on one card only may go in `manual.yaml` (read by `manual_line`; an entry
gives the line's text and what it gives the card, written as in a pack; it matches the text
with reminder text stripped; `pack build` fails on an entry no card matched).

## Verification (all must be clean before a commit)

```bash
python3 ax.py verify     # the root's checks, then this game's: its scripts' tests, fmt,
                         # clippy -D warnings, tests and the release build of its
                         # workspace, scenarios, puzzles, pack check, the card pack built again
                         # from its sources, cards kept, then the clients and what
                         # ships compiled (--no-table skips them)
python3 ax.py verify --slow   # before a release: the slow tests (the search over two
                         # games, every deck by clicks, every screen's pictures), minutes
python3 ax.py selfplay   # engine or bot changes: fuzz (15,000 self-play games), real decks
                         # (40 games per deck) and random legal decks of every implemented
                         # card (5,000 games), rules checked, 0 errors, ~7 minutes
```

The real-deck run alone is `arbiter-x-kernel-rift-cli selfplay
--real-decks [GAMES] [SEED] [--pack PATH] [--check]`.

- **Snapshots**: read every changed one (`games/riftbound/tests/scenarios/**/*.snap.new`
  after a run) before re-blessing with `arbiter-x-kernel-rift-cli scenarios
  games/riftbound/tests/scenarios --snapshot`. When a state field is added, every snapshot's
  `state_hash` changes: check that only that line differs (`git diff | grep '^[-+]' | grep -v
  state_hash`). A new step in an existing action changes `journal_len`.
- **Packs**:

```bash
./target/release/arbiter-x-kernel-rift-cli pack test-manifest --out games/riftbound/tests/packs/arbiter-x-test.cards
./target/release/arbiter-x-kernel-rift-cli pack build --from games/riftbound/data/cards \
    --out games/riftbound/data/packs/riftbound.cards --id riftbound --name Riftbound --version X.Y.Z   # bump the current one
./target/release/arbiter-x-kernel-rift-cli pack check games/riftbound/data/packs     # coverage + every deck valid
```

- **No card may be lost by a pack rebuild**: `python3 ax.py rift status` writes
  `data/docs/CARD_STATUS.md` (every card: implemented, how many positions) from the pack and
  the positions; its diff shows what was gained, and it is committed with the pack. `ax.py
  verify` fails when it is stale or a card was lost.
- **Deck packs**, after a deck list changed: `python3 ax.py rift decks check
  games/riftbound/data/cards games/riftbound/data/packs/riftbound-meta.decks` (sizes, copies,
  domains, bans), then `pack check games/riftbound/data/packs`, then the usage tables
  (Layout, "Packs").
- **Recognizer debugging**: `arbiter-x-kernel-rift-cli pack unread [CARDS] [PACKS] [--out FILE]`
  prints every unread line (`UNPARSED <id> <type> <line>`) and, on stderr, the cards fully
  read by type and every deck list checked; `AX_IMPORT_DEBUG=1` prints each line as it is
  met. `ax.py rift unread [N] [--unread FILE]` ranks them by the decks that need the card;
  `ax.py rift census` rebuilds the census.
- **The card pack and its sources**: `verify` builds `riftbound.cards` again from
  `data/cards` (the same id, name and version, into `target/runs/pack-check`) and compares
  every file: a recognizer or card list change without a rebuild fails there (`pack_current`
  in `ax_game.py`). The scripts' tests are in `tests` beside them.
- **Its table**: `cd games/riftbound/client && cargo test` (the slow ones are
  ignored by default), `cargo fmt --all` and clippy (`--workspace --all-targets`) there; the
  slow `every_deck_plays_by_clicks` test when play changed (`ax.py verify --slow` runs it
  with the other slow checks), and screenshots (`AxTable 7
  --shot FILE.png --after N` or `--page NAME`). One card on the table, its
  questions pictured and written down: the card walk (`src/tests/cardwalk.rs`,
  `AX_CARDS="rb:unl-054-219" cargo test card_walk -- --ignored`, into
  `target/runs/cards/`). A card whose effect seldom comes up in a game is laid out in a
  position of its own, played by clicks and checked: `data/positions/*.json`, where a card
  is its id (`ax.py rift positions`: shown with names, written from names), read by
  `src/tests/positions.rs` (`AX_POSITIONS="rad-041-167;rad-154-167" cargo test their_positions`
  writes the report and pictures into `target/runs/positions/`). How many each card
  has: `data/docs/CARD_STATUS.md`. Before a change to it: `docs/DESIGN.md`
  here (its look, how the table behaves, the numbered UX decisions) and the rules every
  table follows, `docs/table/DESIGN.md` at the root; how it is built: `docs/TABLE.md`.

## Status (numbers of 2026-12-31)

- 1,198 scenarios pass (182 folders, each named by its topic). Card pack 0.204.0: 1,098
  cards, **all 1,098 implemented**, 0 partial, 0 missing. Deck packs: 15 official starters
  (level 1), all complete; 91 meta lists for 45 legends (40 intermediate, 33 confirmed, 18
  champion; legal under the 2026-11-23 ban list; each list's header says where it placed), all valid
  and complete. Proving Grounds lists carry two battlefields from the box's other decks so
  they are legal (noted in each file). By set and type: `python3 ax.py rift decks coverage
  games/riftbound/data/packs games/riftbound/data/packs/riftbound-meta.decks`; per starter:
  `python3 ax.py rift decks starters`.
- Latest tags: `rift-v0.22.1`, `riftdata-v0.204.0`.
- Last long runs (Windows, seed 2847681452, `ax.py selfplay` with rule checks): fuzz 15,000
  games, real decks (106) 4,240 finished, random legal decks 5,000 games, none hit the cap, 0
  errors. `FUZZ_ASK_SINGLE=1` fuzzes with people's single-answer questions asked.
- What the engine plays: the full turn and chain, every cost keyword, every card's blocks.
  The CARD_FORMAT reference lists every block.
- **Bots**: `EagerBot`, `TacticalBot` (habits in `Tuning`), `RandomBot` (fuzz) and the
  searching bots (`search::LEVELS`), which AxTable plays on a thread of their own
  (the root's `table/play/src/thinker.rs`: a question taken back or a table let go ends its
  search; with this game's bots and scripts in
  `games/riftbound/client/play/src/thinker.rs`; in a browser, the page's worker).
- **A player's game played again**: `arbiter-x-kernel-rift-cli replay FILE.axgame [--from STEP]
  [--to STEP] [--ask BOT]` prints each answer of an exported game (or of a bug report's
  `game.axgame`) and what it did, both hands shown, and says whether the file's state is
  reached; `--ask expert` adds what that bot would answer at each step and why. The first
  thing to run on a report with a file.
- **Puzzles** (`tests/puzzles/`, 26: scenario files with a `bot: PLAYER` step, that bot plays
  its turn and the file's `expect` says whether it found the line; `arbiter-x-kernel-rift-cli
  puzzles [DIR] [--bot NAME] [--why]`): `tests/puzzles/solved.txt` lists what each bot
  solved (`bot puzzle`), and `verify` fails when one of them is no longer solved (`puzzles
  --check FILE`). After a puzzle is added or a bot solves more: `puzzles
  games/riftbound/tests/puzzles --write games/riftbound/tests/puzzles/solved.txt`, and read
  the diff. Solved now: the solver, Skilled and Expert 26, TacticalBot 21.
- **Bot tools** (`arbiter-x-kernel-rift-cli tournament`, `judge`, `cards`, `guess`, `puzzles`,
  `explain`; options: `COMMAND --help`; a bot's name and dials: `tools/cli/src/bots.rs`;
  `AX_TRACE=1` prints how a game failed and each answer of a puzzle): local only, never
  published; the tournament writes `target/runs/tournament/`. A new bot habit
  goes behind a `Tuning` flag and is kept only if `tournament --pair
  tactical-base+<habit>,tactical-base` shows it wins more.

## Next steps

The work queue is `games/riftbound/docs/TODO.md` (a checklist: tick an item once it is
done): what players report comes first, then its table, the bots, the engine. What is the
kernel's, the shell's or the relay's is marked there.

How to pick the next cards, when a set adds some: `ax.py rift decks coverage` (the cards
keeping the most decks from complete), `ax.py rift decks starters`, and the unread lines by
pattern (`ax.py rift unread`). Look for blocks several cards share before adding any.

A long tournament (`cargo run --release --manifest-path games/riftbound/Cargo.toml -p
arbiter-x-kernel-rift-cli -- tournament [OPTIONS]`) goes in a visible terminal tab, as every long
run does.
