"""Tests of Riftbound's scripts: the pack's comparison, the fitted weights, what the build takes.
Those of the card data's scripts are beside them (data/scripts/tests).

	python3 -m unittest discover -s games/riftbound/tools/scripts/tests

`ax.py verify` runs them.
"""

import ast
import importlib.util
import re
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
GAME = SCRIPTS.parents[1]


def load(name, path):
	vSpec = importlib.util.spec_from_file_location(name, path)
	vModule = importlib.util.module_from_spec(vSpec)
	vSpec.loader.exec_module(vModule)
	return vModule


# ax_game.py takes the common checks from there.
sys.path.insert(0, str(GAME.parents[1] / "tools"))
AX_GAME = load("ax_game_under_test", GAME / "ax_game.py")

class Weights(unittest.TestCase):
	def test_the_fit_compares_with_the_weights_the_bots_use(self):
		"""Read from both sources: fit.py needs numpy to load."""
		vTree = ast.parse((SCRIPTS / "fit.py").read_text(encoding="utf-8"))
		vToday = next(ast.literal_eval(vNode.value) for vNode in vTree.body
			if isinstance(vNode, ast.Assign) and vNode.targets[0].id == "TODAY")
		vRust = (GAME / "bots" / "src" / "search.rs").read_text(encoding="utf-8")
		vBody = re.search(r"impl Default for Weights \{.*?Weights \{(.*?)\}", vRust, re.S).group(1)
		vDefault = {vName: int(vValue) for vName, vValue in re.findall(r"(\w+): (-?\d+),", vBody)}
		vParts = {"point": "points", "field": "fields", "unit": "units", "card": "hand", "scarce": "first3",
			"hidden": "facedown", "rune": "runes", "race": "close"}
		self.assertEqual(vToday, {vParts.get(vName, vName): vValue for vName, vValue in vDefault.items() if vValue})


class Pack(unittest.TestCase):
	def test_two_folders_differ_by_their_files_but_the_notes_line(self):
		with tempfile.TemporaryDirectory() as vTemp:
			vOne, vTwo = Path(vTemp) / "one", Path(vTemp) / "two"
			for vFolder, vFrom in ((vOne, "here"), (vTwo, "there")):
				(vFolder / "cards").mkdir(parents=True)
				(vFolder / "manifest.yaml").write_text(f"id: x\nnotes: 'built from {vFrom}'\n", encoding="utf-8")
				(vFolder / "cards" / "a.yaml").write_text("- id: a\n", encoding="utf-8")
			(vOne / "bans").mkdir()
			(vOne / "bans" / "standard.txt").write_text("- A\n", encoding="utf-8")
			self.assertEqual(AX_GAME.pack_differences(vOne, vTwo), [])
			(vTwo / "cards" / "a.yaml").write_text("- id: b\n", encoding="utf-8")
			(vTwo / "cards" / "new.yaml").write_text("", encoding="utf-8")
			self.assertEqual(AX_GAME.pack_differences(vOne, vTwo), ["cards/a.yaml", "cards/new.yaml"])

	def test_the_manifest_gives_the_three_words_a_build_takes(self):
		vId, vName, vVersion = AX_GAME.pack_words(AX_GAME.CARD_PACK)
		self.assertEqual((vId, vName), ("riftbound", "Riftbound"))
		self.assertRegex(vVersion, r"^\d+\.\d+\.\d+$")


class Build(unittest.TestCase):
	def test_what_a_build_takes_is_named(self):
		self.assertTrue(AX_GAME.PACK.endswith(".axpak") and AX_GAME.ART.endswith(".axpak"))
		self.assertNotEqual(AX_GAME.ART_BUILT, AX_GAME.ART_LINKS)
		# What the client downloads stays out of an Android backup.
		self.assertIn("art-cache", AX_GAME.BACKUP_SKIP)
		self.assertTrue((Path(AX_GAME.CLIENT) / "Cargo.toml").is_file())


class Sets(unittest.TestCase):
	def test_every_list_of_the_main_sets_is_the_same(self):
		vCatalog = ast.parse((GAME / "data" / "scripts" / "catalog.py").read_text(encoding="utf-8"))
		vNames = next(ast.literal_eval(vNode.value) for vNode in vCatalog.body
			if isinstance(vNode, ast.Assign) and vNode.targets[0].id == "SET_NAMES")
		for vFile, vName in (("data/printings/src/lib.rs", "MAIN_SETS"), ("client/src/riftbound/front.rs", "SETS")):
			vList = re.search(rf"const {vName}: \[&str; \d+\] = (\[[^\]]*\]);", (GAME / vFile).read_text(encoding="utf-8"))
			self.assertEqual(ast.literal_eval(vList.group(1)), list(vNames), vFile)


if __name__ == "__main__":
	unittest.main()
