import unittest
from unittest.mock import patch

from observations import Recovery, frame_rates, frames, pressure, traffic
from run import CASES, DEFAULT_CASES, SKIPPED, inputs


class Checks(unittest.TestCase):
    def test_matrix_has_both_roles_and_two_old_trials(self):
        self.assertEqual(len(CASES), 13)
        self.assertEqual(set(SKIPPED), {"full-old-160", "full-new-160", "full-new-130"})
        self.assertTrue(CASES.keys().isdisjoint(SKIPPED))
        for way in ("direct", "relay"):
            for first, second in (("new", "v010"), ("new", "v020"), ("v020", "new"), ("new", "new")):
                self.assertIn((first, second, way), [case[:3] for case in CASES.values()])
        self.assertEqual(CASES.keys() - set(DEFAULT_CASES), {"full-old-190-1", "full-old-190-2"})
        for trial in ("full-old-190-1", "full-old-190-2"):
            self.assertEqual(CASES[trial], ("new", "v020", "direct", "190"))
        self.assertIn("new-new-slow", DEFAULT_CASES)
        self.assertEqual(CASES["new-new-slow"], ("new", "new", "direct", "220"))

    @patch.dict("os.environ", {}, clear=True)
    def test_no_codec_is_not_a_pass(self):
        with self.assertRaisesRegex(ValueError, "STREMIOWT_CODEC"):
            inputs(["page-new"])

    def test_a_frozen_picture_and_the_other_person_do_not_inflate_fps(self):
        size = (320, 180)
        drawn = [(0, 1, size, 1), (1, 0, size, 2), (1, 1, size, 3), (2, 1, size, 3), (3, 1, size, 4)]
        self.assertEqual(frames(drawn, 1, 1, 3), (size, 0.5))
        self.assertEqual(frames(drawn, 1, 4, 5), ((0, 0), 0))
        for slow, fast in ((0.5, 15), (15, 15), (10, 12)):
            with self.assertRaises(AssertionError):
                frame_rates(slow, fast)
        frame_rates(10, 15)

    def test_the_first_failed_wire_comparison_still_fails(self):
        with self.assertRaises(AssertionError):
            traffic(308, 343)
        traffic(300, 552)

    def test_congestion_needs_all_three_observations(self):
        smaller = [{"profile": "144p"}]
        pressure(smaller, [True, True], True)
        for sample in (([], [True, True], True), (smaller, [True, False], True), (smaller, [True, True], False)):
            with self.assertRaises(AssertionError):
                pressure(*sample)

    def test_a_brief_recovery_and_a_later_stop_are_not_success(self):
        state = Recovery()
        up = {"is": "sending", "profile": "240p"}
        down = {"is": "sending", "profile": "144p"}
        self.assertFalse(state.stable([], 80))
        self.assertFalse(state.stable([up], 81))
        self.assertFalse(state.stable([down, up], 88))
        self.assertFalse(state.stable([], 95))
        self.assertTrue(state.stable([], 96))
        with self.assertRaisesRegex(AssertionError, "full"):
            state.stable([{"is": "camera", "on": False, "error": "full"}, up], 97)

    def test_a_late_downgrade_resets_the_clock(self):
        state = Recovery()
        self.assertFalse(state.stable([{"is": "sending", "profile": "240p"}], 16))
        self.assertTrue(state.stable([], 24))
        self.assertFalse(state.stable([{"is": "sending", "profile": ""}], 24.5))
        self.assertFalse(state.stable([], 79))


if __name__ == "__main__":
    unittest.main()
