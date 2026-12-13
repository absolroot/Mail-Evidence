import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import kit
import focus
import guide
from PIL import Image


class GalleryTests(unittest.TestCase):
    def test_bad_coordinates_and_duplicate_steps_fail(self):
        with TemporaryDirectory() as d:
            folder = Path(d)
            for steps in ("a\nb 0.5 1.1", "a\nb 1", "a\na 0.1 0.7", "a\n../b 0.3 0.4"):
                (folder / "steps.txt").write_text(steps)
                with self.assertRaises(ValueError):
                    kit.trace(folder)

    def test_crop_round_trip_at_multiple_scales(self):
        for scale in (1, 1.25, 1.75, 2):
            source = (round(1280*scale), round(784*scale))
            boxes = focus.regions([100, 100, 390], 1280, source, (780, 480))
            click = focus.project((295/1280, 220/784), boxes, source)
            self.assertLessEqual(max(abs(click[0]-390), abs(click[1]-240)), 1)

    def test_columns_and_rows_use_their_own_offsets(self):
        size, source = (780, 480), (1280, 784)
        columns = {"columns": [[100, 150, 260, 240], [900, 150, 130, 240]]}
        rows = [[100, 100, 390, 120], [500, 400, 390, 120]]
        boxes = focus.regions(columns, 1280, source, size)
        self.assertEqual(focus.project((950/1280, 200/784), boxes, source), (620, 100))
        boxes = focus.regions(rows, 1280, source, size)
        self.assertEqual(focus.project((550/1280, 450/784), boxes, source), (100, 340))

    def test_click_must_fit_previous_screen_and_action(self):
        cfg = {"basis": 1280, "views": {"a": [0, 0, 390], "b": [800, 0, 390]}}
        steps = {"a": (), "b": (900/1280, 100/784)}
        args = (cfg, list(steps), steps, (1280, 784), (780, 480))
        with self.assertRaises(ValueError):
            focus.storyboard(*args)
        cfg["actions"] = {"b": [850, 0, 390]}
        self.assertEqual(focus.storyboard(*args)[1][2], (100, 200))
        for bad in ([900, 0, 390], [-10, 0, 390], [0, 0, 1200], [820, 720, 390], [[0, 0, 390, 34]]):
            cfg["actions"]["b"] = bad
            with self.assertRaises(ValueError):
                focus.storyboard(*args)

    def test_playback_speed_rounds_cumulative_frame_boundaries(self):
        times = [40]*80 + [130, 110, 1750]
        self.assertEqual(kit.playback_times(times, 1), times)
        adjusted = kit.playback_times(times, 1.15)
        self.assertEqual(len(adjusted), len(times))
        for i in range(1, len(times)+1):
            self.assertLessEqual(abs(sum(adjusted[:i]) - sum(times[:i])/1.15), 5)
        for speed in (0, -1, "1.15", True, 10):
            with self.assertRaises(ValueError):
                kit.playback_times(times, speed)

    def test_cover_links_to_uncropped_result(self):
        with TemporaryDirectory() as d:
            folder = Path(d)
            (folder/"steps.txt").write_text("a\nb 0.25 0.25")
            for name, color in (("a", "black"), ("b", "green")):
                Image.new("RGB", (800, 600), color).save(folder/(name+".png"))
            card = {"id": "sample", "scenes": ["a", "b", "b"],
                    "cues": {"a": "Select sample", "b": "View result"},
                    "focus": {"basis": 800, "views": {"a": [0, 0, 390], "b": [400, 300, 390]}}}
            item = kit.encode(folder, card, folder, 780)
            self.assertEqual(item["clicks"][0][1:], [400, 300])
            self.assertEqual(item["size"], [780, 519])
            self.assertEqual(kit.digest(folder/"sample.png"), kit.digest(folder/"b.png"))
            with Image.open(folder/"sample.gif") as gif:
                self.assertEqual(gif.convert("RGB").getpixel((100, 100)), (0, 0, 0))
                self.assertLess(item["rests"]["a"], item["clicks"][0][0])
                self.assertLess(item["clicks"][0][0], item["poster_ms"])
                poster = guide.at_time(gif, item["poster_ms"])
                self.assertEqual(poster.getpixel((100, 100)), (0, 128, 0))

    def test_locked_tabs_reject_shift_or_splice(self):
        steps = {"fields": (), "json": (.5, .25)}
        cfg = {"basis": 800, "views": {"fields": [200, 100, 390]}, "locked": True}
        args = (cfg, list(steps), steps, (800, 600), (780, 480))
        shots = focus.storyboard(*args)
        self.assertEqual(shots[0][0], shots[1][0])
        for changed in ([200, 96, 390], [[200, 100, 390, 50], [200, 201, 390, 190]]):
            cfg["views"]["json"] = changed
            with self.assertRaisesRegex(ValueError, "Locked tab sequence"):
                focus.storyboard(*args)

    def test_captions_leave_app_pixels_untouched(self):
        cues = {"a": "Input", "c": "Result"}
        steps = guide.timeline(cues, ["a", "b", "c"])
        self.assertEqual(steps[0], steps[1])
        self.assertEqual(steps[2][:2], (2, 2))
        for height in (240, 288):
            size = focus.output_size(780, {"height": height})
            original = Image.new("RGB", size, "white")
            for cue in steps:
                frame = guide.caption(original, cue)
                self.assertEqual(frame.size, (780, 2*height+39))
                self.assertEqual(frame.crop((0, 0, *size)).tobytes(), original.tobytes())
        with self.assertRaises(ValueError):
            guide.timeline(cues, ["a", "b"])
        with self.assertRaises(ValueError):
            guide.timeline({"a": "Input", "c": ["Result", [2, 2, 100, 30]]}, ["a", "c"])
        with self.assertRaises(ValueError):
            guide.caption(original, (1, 2, "This is too wide " * 12))

    def test_overview_keeps_entire_window(self):
        with TemporaryDirectory() as d:
            folder = Path(d)
            (folder/"steps.txt").write_text("a\nb 0.25 0.25")
            for name, color in (("a", "black"), ("b", "green")):
                Image.new("RGB", (800, 600), color).save(folder/(name+".png"))
            card = {"id": "whole", "scenes": ["a", "b", "b"]}
            info = kit.encode(folder, card, folder, 640, whole=True)
            self.assertEqual(info["size"], [640, 480])
            self.assertEqual(info["clicks"][0][1:], [160, 120])
            self.assertEqual(info["cover"], [((0, 0, 800, 600), (0, 0, 640, 480))])
            self.assertNotIn("cues", info)
            faster = kit.encode(folder, card, folder, 640, whole=True, speed=1.15)
            self.assertLessEqual(abs(faster["ms"] - info["ms"]/1.15), 5)
            self.assertEqual(faster["frames"], info["frames"])
            self.assertEqual(faster["poster_ms"], round(info["poster_ms"]/1.15))
            self.assertEqual(faster["clicks"][0][0], round(info["clicks"][0][0]/1.15))
            self.assertEqual(faster["playback_speed"], 1.15)

    def test_localized_gallery_and_new_language(self):
        item = {"id": "demo", "copy": {"fr": ["Titre", "A & B", 'C "D"']}}
        html = kit.gallery(Path("readme/README.fr.md"), "fr", {"features": [item]})
        self.assertIn('src="../docs/media/features/demo.gif"', html)
        self.assertIn('href="../docs/media/features/demo.png"', html)
        self.assertIn('C &quot;D&quot;', html)
        self.assertNotIn('<table', html)
        self.assertIn('width="720"', html)
        self.assertLess(html.index("### Titre"), html.index("<img"))
        self.assertLess(html.index("A &amp; B"), html.index("<img"))

    def test_app_manual_has_its_own_language_links_and_overview(self):
        group = {"manual": "apps/demo", "features": [], "overview": {"id": "start", "copy": {"en": "Demo"}}}
        cfg = {"languages": {"en": {"file": "README.md", "name": "English", "aliases": ["README.en.md"]}},
               "groups": [group, {"features": []}]}
        root, manual = kit.editions(cfg)
        self.assertIs(root, cfg)
        self.assertEqual(manual["groups"], [group])
        lang = manual["languages"]["en"]
        self.assertNotIn("aliases", lang)
        html = kit.gallery(Path(lang["file"]), "en", group)
        self.assertIn('src="../../docs/media/features/start.gif"', html)
        self.assertEqual(html.count("Demo"), 1)
        self.assertNotIn("<br>", html)

    def test_overview_can_precede_existing_product_sections(self):
        doc = Path("README.md")
        group = {"overview_block": "walkthrough", "overview": {"id": "tour", "copy": {"en": "Demo"}},
                 "features": [{"id": "search", "copy": {"en": ["Search", "Find files.", "Search results"]}}]}
        source = ("<!-- showcase:walkthrough -->\n<!-- /showcase:walkthrough -->\n"
                  "## Why this app?\n\nExisting product copy.\n"
                  "<!-- showcase:features -->\n<!-- /showcase:features -->")
        body = kit.block(source, "walkthrough", kit.overview(doc, "en", group["overview"]))
        body = kit.block(body, "features", kit.gallery(doc, "en", group))
        self.assertEqual(body.count('src="docs/media/features/tour.gif"'), 1)
        self.assertLess(body.index("tour.gif"), body.index("Existing product copy."))
        self.assertLess(body.index("Existing product copy."), body.index("### Search"))

    def test_recordings_leave_the_original_feature_copy_intact(self):
        doc = Path("readme/README.ko.md")
        group = {"overview": {"id": "tour", "copy": {"ko": "Demo"}},
                 "features": [{"id": "search", "copy": {"ko": ["Unused", "Unused", "Results"]}}]}
        before = ("<!-- showcase:tour -->\n<!-- /showcase:tour -->\n\n"
                  "- **Search** Keep the original paragraph.\n\n"
                  "<!-- showcase:search -->\n<!-- /showcase:search -->")
        result = kit.embed_recordings(before, doc, "ko", group)
        self.assertIn("- **Search** Keep the original paragraph.", result)
        self.assertNotIn("Unused", result)
        self.assertEqual(result.count('<img '), 2)
        self.assertIn('src="../docs/media/features/search.gif"', result)
        self.assertEqual(kit.embed_recordings(result, doc, "ko", group), result)
        with self.assertRaises(ValueError):
            kit.embed_recordings(before.split("<!-- showcase:search")[0], doc, "ko", group)

    def test_wide_comparison_requires_a_short_crop(self):
        self.assertEqual(len(focus.regions([0, 50, 1280], 1280, (1280, 784), (900, 320))), 1)
        with self.assertRaises(ValueError):
            focus.regions([0, 0, 1280], 1280, (1280, 784), (1280, 784))

    def test_only_generated_blocks_can_change(self):
        body = "Earlier\n<!-- showcase:main -->\nold\n<!-- /showcase:main -->\nLater"
        self.assertEqual(kit.block(body, "main", "new"), body.replace("old", "new"))
        for bad in (body*2, "unknown", body.replace("<!-- /showcase:main -->", "")):
            with self.assertRaises(ValueError):
                kit.block(bad, "main", "new")

    def test_rollback_on_write_failure(self):
        with TemporaryDirectory() as d:
            root = Path(d)
            stage = root/"stage"
            stage.mkdir()
            paths = [Path(name) for name in ("current.md", "added.md", "locked.md")]
            for path in paths:
                (stage/path).write_text("new")
            (root/paths[0]).write_text("old")
            copy = kit.shutil.copyfile
            def locked(source, target):
                if source.name == "locked.md":
                    raise PermissionError("locked")
                return copy(source, target)
            with patch.object(kit.shutil, "copyfile", side_effect=locked), self.assertRaises(PermissionError):
                kit.publish(root, stage, paths)
            self.assertEqual((root/paths[0]).read_text(), "old")
            self.assertFalse((root/paths[1]).exists())

    def test_published_gifs(self):
        folder = kit.ROOT/kit.OUTPUT
        items = json.loads((folder/"manifest.json").read_text(encoding="utf8"))
        for key, item in items.items():
            with self.subTest(key):
                self.assertGreater(len(item["clicks"]), 0)
                self.assertGreater(item["frames"], 9)
                kit.verify_gif(folder/(key+".gif"), item)
                self.assertGreaterEqual(len(item["cues"]), 2)
                self.assertTrue(all(isinstance(text, str) for text in item["cues"].values()))
                if key == "mail-preview":
                    self.assertTrue(item["focus"]["locked"])
                    self.assertEqual(len(item["cover"]), 1)
                    self.assertGreaterEqual(next(iter(item["focus"]["views"].values()))[2], 680)
                self.assertEqual(item["poster_ms"], item["rests"][item["scenes"][2]])
                if key in {"ntfs-fields", "ntfs-history"} and item["scenes"][0] in {"record", "02-history"}:
                    self.assertTrue(item["focus"]["locked"])
                    self.assertEqual(len(item["focus"]["views"]), 1)


if __name__ == "__main__":
    unittest.main()
