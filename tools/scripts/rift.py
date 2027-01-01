#!/usr/bin/env python3
"""Riftbound's scripts: card data, art, decks and coverage. One command each, from any
directory (a path left out is the repository's):

	python3 ax.py rift catalog CATALOG OUT      the card list from the tcgexplorer catalogue
	python3 ax.py rift art [OPTIONS]            the client's art pack (never committed)
	python3 ax.py rift decks check|coverage|starters ...
	                                            deck lists checked, card coverage
	python3 ax.py rift status [--check]         every card and what is known of it
	python3 ax.py rift positions show|ids ...   the table tests' positions, with names or ids
	python3 ax.py rift census [OPTIONS]         every building block of the card text, ranked
	python3 ax.py rift unread [N] [--unread F]  unread card text, by the decks that need it
	python3 ax.py rift fit [FILE] [OPTIONS]     the bots' evaluation weights from recorded games

Each command is the file of its name, beside this one or in games/riftbound/data/scripts; its
usage is at the top of that file.
This file also runs without ax.py: python3 games/riftbound/tools/scripts/rift.py COMMAND ...
"""

import ast
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
# The commands about the card data are beside it.
FOLDERS = (HERE, HERE.parents[1] / "data" / "scripts")
COMMANDS = ("catalog", "art", "decks", "status", "positions", "census", "unread", "fit")
# The commands that answer -h themselves (argparse); for the others it shows the top of their file.
OWN_HELP = ("art",)


def main():
	vArgs = sys.argv[1:]
	if not vArgs or vArgs[0] in ("-h", "--help"):
		print(__doc__.strip())
		sys.exit(0 if vArgs else 2)
	if vArgs[0] not in COMMANDS:
		print(f"{Path(sys.argv[0]).name}: unknown command '{vArgs[0]}' (one of: {', '.join(COMMANDS)})", file=sys.stderr)
		sys.exit(2)
	sys.argv = [f"{Path(sys.argv[0]).name} {vArgs[0]}", *vArgs[1:]]
	vScript = next((vFolder / f"{vArgs[0]}.py" for vFolder in FOLDERS if (vFolder / f"{vArgs[0]}.py").is_file()), None)
	if vScript is None:
		sys.exit(f"{vArgs[0]}: games/riftbound/data is empty: run `git submodule update --init` in games/riftbound")
	if str(vScript.parent) not in sys.path:
		sys.path.insert(0, str(vScript.parent))
	# Not runpy: it would put the script's path back in sys.argv[0], which names the command in help.
	vSource = vScript.read_text(encoding="utf-8")
	if vArgs[0] not in OWN_HELP and any(vArg in ("-h", "--help") for vArg in vArgs[1:]):
		print(ast.get_docstring(ast.parse(vSource)))
		sys.exit(0)
	vCode = compile(vSource, str(vScript), "exec")
	exec(vCode, {"__name__": "__main__", "__file__": str(vScript)})


if __name__ == "__main__":
	main()
