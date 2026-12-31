import unittest
from loop_qualification import check_single

class ExpectedControls(unittest.TestCase):
    def test_schedule_negative_actually_observed(self):
        text=("running 1 test\ntest loop_gate::schedule_exact_counts ... "
              "GATE_SCHEDULE thirty-orbit hz=60 frames=1860 expected=1800\n"
              "test result: failed. 0 passed; 1 failed;")
        self.assertEqual(check_single(text,101,"schedule_exact_counts",True,"rate31"),"EXPECTED_FAIL")
        with self.assertRaises(ValueError):
            check_single(text.replace("thirty-orbit","current-orbit"),101,"schedule_exact_counts",True,"rate31")
        with self.assertRaises(ValueError):
            check_single("compiler error",101,"schedule_exact_counts",True,"rate31")
    def test_product_red_not_skipped(self):
        name="input_track_button_keeps_two_clicks_before_one_frame"
        text=f"running 1 test\ntest loop_gate::{name} ... GATE_INPUT coalesced-track-clicks [Center]\nassertion failed\ntest result: failed. 0 passed; 1 failed;"
        self.assertEqual(check_single(text,101,name,True),"EXPECTED_FAIL")
        with self.assertRaises(ValueError):
            check_single(text.replace("GATE_INPUT coalesced-track-clicks","not_supported"),101,name,True)

if __name__=="__main__":
    unittest.main()
