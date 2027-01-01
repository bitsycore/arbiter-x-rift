"""Riftbound for the project's scripts (tools/axgames.py): its command, its checks, its long
runs and what a client build takes from it."""

import re
import shutil
import sys
from pathlib import Path

import axgames

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
EXE = ".exe" if sys.platform == "win32" else ""

# The card data is a submodule: without it, the scripts leave this game out and say why.
if not (HERE / "data" / "packs").is_dir():
	raise FileNotFoundError("data/ is empty: run `git submodule update --init` in games/riftbound")

ID = "riftbound"
NAME = "Riftbound"

COMMAND = "rift"
SCRIPT = "tools/scripts/rift.py"
README = "games/riftbound/tools/scripts/README.md"
SETUP_NOTE = "The art pack (optional, never committed): python3 ax.py rift art -h"
EXAMPLE = "python3 ax.py rift decks check games/riftbound/data/packs/riftbound-meta.decks"
HELP = """\
Riftbound (from any directory; a path left out is the repository's):
  rift decks check [CARDS] DECK.txt|DIR ...
                        deck lists against the card list and the ban list
  rift decks coverage [PACKS] [DECKS ...]
                        implemented cards by set and type, and by deck
  rift decks starters [PACKS] [DECKS]
                        what keeps each starter deck from complete
  rift status [--check]
                        write the list of every card and what is known of it
  rift catalog CATALOG OUT
                        write the card list from the tcgexplorer catalogue
  rift art [OPTIONS]    build the client's art pack in target/art (never committed;
                        needs Pillow)
  rift positions show WORD ...
                        the table tests' positions of these cards, with names for ids
  rift positions ids FILE ...
                        card names into ids in files of positions
  rift census [--unread [FILE]] [--md OUT]
                        every building block of the card text, ranked by deck use
  rift unread [N] [--unread FILE]
                        card text the recognizer cannot read, by the decks that need it
  rift fit [FILE] [OPTIONS]
                        fit the bots' evaluation weights to recorded games (needs numpy)"""

CLI_NAME = f"arbiter-x-kernel-rift-cli{EXE}"
CLI = ROOT / "target" / "release" / CLI_NAME
# Its workspace: the rules, the bots and the tools (its table is another one, client/).
MANIFEST = HERE / "Cargo.toml"
PACKS = HERE / "data" / "packs"
PUZZLES = HERE / "tests" / "puzzles"
# The card pack, and the card list it is built from.
CARD_PACK = PACKS / "riftbound.cards"
CARD_LIST = HERE / "data" / "cards"
SCRIPT_TESTS = (HERE / "tools" / "scripts" / "tests", HERE / "data" / "scripts" / "tests")


# ==================
# MARK: Verify
# ==================

def verify(step):
	"""Its scripts' tests, its workspace (fmt, clippy, tests, the release build), then the
	scenarios, the puzzles each bot solved, the packs, the card pack built again from its sources and the card status."""
	for vFolder in SCRIPT_TESTS:
		axgames.script_tests(step, vFolder, f"Riftbound script tests ({vFolder.parent.parent.name})")
	axgames.workspace_checks(step, NAME, HERE)
	vScenarios = step("scenarios", CLI, "scenarios")
	for vLine in vScenarios.splitlines():
		if vLine and not vLine.startswith("PASS"):
			print(vLine)
	vPuzzles = step("puzzles", CLI, "puzzles", PUZZLES, "--check", PUZZLES / "solved.txt")
	print(vPuzzles.splitlines()[-1])
	vPacks = step("pack check", CLI, "pack", "check", PACKS)
	print("\n".join(vPacks.splitlines()[-3:]))
	pack_current(step)
	cards_kept(step)


def pack_words(pack):
	"""A pack's id, name and version, from its manifest: what `pack build` is given."""
	vText = (Path(pack) / "manifest.yaml").read_text(encoding="utf-8")
	return tuple(re.search(rf"^{vKey}: (.+)$", vText, re.M).group(1).strip() for vKey in ("id", "name", "version"))


def pack_differences(one, two):
	"""The files that differ between two pack folders, by their path in the pack. The
	manifest's `notes:` line is left out: it names the folder the pack was built from. So are the
	ban lists (`bans/`), which are kept by hand."""
	def files(folder):
		return {vFile.relative_to(folder).as_posix(): vFile for vFile in Path(folder).rglob("*")
			if vFile.is_file() and vFile.parent.name != "bans"}

	def content(path):
		vBytes = path.read_bytes().replace(b"\r\n", b"\n")
		if path.name == "manifest.yaml":
			vBytes = b"\n".join(vLine for vLine in vBytes.split(b"\n") if not vLine.startswith(b"notes:"))
		return vBytes

	vOne, vTwo = files(one), files(two)
	return sorted(vName for vName in set(vOne) | set(vTwo)
		if vName not in vOne or vName not in vTwo or content(vOne[vName]) != content(vTwo[vName]))


def pack_current(step):
	"""The card pack is what its sources give now: built again from the card list (the same
	id, name and version) in the build folder and compared file by file. A recognizer or card
	list change without a rebuild fails here."""
	vBuilt = ROOT / "target" / "runs" / "pack-check" / CARD_PACK.name
	shutil.rmtree(vBuilt.parent, ignore_errors=True)
	vId, vName, vVersion = pack_words(CARD_PACK)
	step("card pack from its sources", CLI, "pack", "build", "--from", CARD_LIST, "--out", vBuilt,
		"--id", vId, "--name", vName, "--version", vVersion)
	vDifferent = pack_differences(CARD_PACK, vBuilt)
	if vDifferent:
		print("\n".join(f"differs: {vFile}" for vFile in vDifferent))
		print(f"FAILED: {CARD_PACK.name} is not what games/riftbound/data/cards gives: build it again "
			"with a raised version (CLAUDE.md, Verification)")
		sys.exit(1)
	print(f"{CARD_PACK.name} {vVersion} is what its sources give")


def cards_kept(step):
	"""data/docs/CARD_STATUS.md is what the packs and the positions give, and no card it says is
	implemented was lost."""
	print(step("card status", sys.executable, ROOT / "ax.py", COMMAND, "status", "--check").strip())


def verify_client(step, count):
	"""Its client (client/, a workspace of its own): fmt, clippy, and its tests in release."""
	axgames.workspace_checks(step, f"{NAME} client", CLIENT, release_tests=True)


# The slow tests that check something (the measurements are run by hand): a search over two
# whole games, every deck played by clicks, the pictures of every screen written.
SLOW_BOTS = ("a_search_keeps_what_a_state_asks",)
SLOW_CLIENT = ("every_deck_plays_by_clicks", "keyword_sheets", "ux_survey", "mobile_survey", "low_survey",
	"waiting_shots", "about_shots", "real_screenshots", "aim_shots")


def verify_slow(step, count):
	"""Its slow tests (`ax.py verify --slow`): minutes."""
	count(step("Riftbound slow tests", "cargo", "test", "-q", "--locked", "--release", "-p", "arbiter-x-kernel-rift-bots",
		"--", "--ignored", *SLOW_BOTS, cwd=HERE))
	count(step("Riftbound client slow tests", "cargo", "test", "-q", "--locked", "--release",
		"--", "--ignored", *SLOW_CLIENT, cwd=CLIENT))


# ==================
# MARK: Selfplay
# ==================

FUZZ_GAMES = 15000
DECK_GAMES = 40
RANDOM_GAMES = 5000
# Decisions between two invariant checks (1: after every decision).
CHECK_EVERY = "1"


def selfplay(runs):
	"""Its tools built, then fuzz on the test cards' deck, every deck of the packs, random legal decks of every
	implemented card: each game checked for the rules and replayed. The program is copied
	first, so a rebuild during the runs doesn't clash (Windows locks a running program)."""
	import shutil
	runs.step("build", "cargo", "build", "-q", "--locked", "--release", "--manifest-path", MANIFEST)
	if not CLI.is_file():
		return
	vCli = runs.folder / CLI_NAME
	shutil.copy2(CLI, vCli)
	runs.say(f"== Fuzz: {FUZZ_GAMES:,} self-play games, every core, rules checked")
	runs.step("fuzz", vCli, "selfplay", FUZZ_GAMES, runs.seed, "--every", FUZZ_GAMES // 20,
		"--check-every", CHECK_EVERY)
	runs.say(f"== Real decks: {DECK_GAMES} games per deck, rules checked")
	runs.step("real decks", vCli, "selfplay", "--real-decks", DECK_GAMES, runs.seed,
		"--pack", PACKS, "--check-every", CHECK_EVERY)
	runs.say(f"== Random decks: {RANDOM_GAMES:,} games on random legal decks, every core, rules checked")
	runs.step("random decks", vCli, "selfplay", RANDOM_GAMES, runs.seed, "--random-decks",
		"--every", RANDOM_GAMES // 10, "--check-every", CHECK_EVERY)


# ==================
# MARK: Client builds
# ==================

# Its table in AxTable: the crate a program links (`ax.py table` writes the program from the
# games found), first on the screen that chooses a game.
CLIENT = HERE / "client"
CLIENT_CRATE = "arbiter-x-table-rift"
# A build's version says the game's from these tags (`ax.py table version`).
TAG = "rift-v"
# What a program and its packs are built from here: a commit to anything else (a document,
# a test, a script) leaves a build's version as it was.
BUILT_FROM = ["engine", "bots", "client", "data", "tools/cli", "Cargo.toml", "Cargo.lock"]
RANK = 1

PACK = "riftbound.axpak"
# The packs it holds, in PACKS, and the files of the others.
BASE = ("riftbound.cards", "riftbound-starter.decks")
EXTRAS = {
	"riftbound-meta-decks.axpak": ("riftbound-meta.decks",),
	"riftbound-bot-knowledges.axpak": ("riftbound-bot.knowledges",),
}
ART = "riftbound-arts.axpak"
ART_BUILT = ROOT / "target" / "art" / "riftbound-arts.axpak"
ART_LINKS = ROOT / "target" / "art" / "riftbound-links.axpak"
# What the client downloads again by itself (the images it fetched): out of an Android backup.
BACKUP_SKIP = ("art-cache",)
HOSTED = True
# The same host as the client's `art::index::ART_HOST`.
ART_HOST = "https://cmsassets.rgpub.io/"
NOTICE = "Riftbound and its cards are Riot Games'. Riot Games does not endorse or sponsor this project."
ABOUT = "A card table: play Riftbound against a bot or a friend. A fan project, not endorsed by Riot Games."
# The pictures a hosted page has in its pack: the menus' wall and the table's painting
# (`GROUND` in client/src/riftbound/app/draw.rs).
SCENES = "wall,rad-160-167"


def build_tools(run):
	"""The CLI, current with the engine (it reads the packs), in the root's target."""
	run("cargo", "build", "-q", "--locked", "--release", "--manifest-path", MANIFEST, "-p", "arbiter-x-kernel-rift-cli",
		env={"CARGO_TARGET_DIR": str(ROOT / "target")})


def zip_packs(run, folders, out):
	"""The packs `folders` zipped into the file `out`."""
	run(CLI, "pack", "zip", *folders, "--out", out)


def art_links(run):
	"""Writes ART_LINKS again: the addresses of the card images, no image."""
	run(sys.executable, ROOT / "ax.py", COMMAND, "art", "--links")


def art_static(run, out):
	"""The card images as files in `out`, from the art pack built."""
	run(sys.executable, ROOT / "ax.py", COMMAND, "art", "--offline", "--static", out)


def art_embedded(run, out):
	"""The pack of addresses with what the page shows at once in it (SCENES)."""
	run(sys.executable, ROOT / "ax.py", COMMAND, "art", "--offline", "--links", "--embed", SCENES, "--out", out)
