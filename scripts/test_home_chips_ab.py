"""Offline transcript/measurement gates only. No real device, APK installation, or CI dispatch."""
from copy import deepcopy
import os
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

from home_ab import chips


class HomeChipGates(unittest.TestCase):
    def setUp(self):
        self.rows=[(1,0,50),(2,51,101),(3,102,152)]
        self.end=[(11,10,60),(12,61,111),(13,112,162)]
        self.pair=dict(start_anchors=self.rows,first_scroll=dict(anchors=self.end),repeat_scroll=dict(anchors=self.end))

    def test_equal_routes(self):
        self.assertTrue(chips.held_match(self.pair,deepcopy(self.pair)))

    def test_different_starts(self):
        b=deepcopy(self.pair)
        b["start_anchors"]=[(i,x+9,y+9) for i,x,y in self.rows]
        self.assertFalse(chips.held_match(self.pair,b))

    def test_pairwise_required(self):
        a,b=deepcopy(self.pair),deepcopy(self.pair)
        a["first_scroll"]["anchors"]=[(i,x+8,y+8) for i,x,y in self.end]
        b["first_scroll"]["anchors"]=[(i,x-8,y-8) for i,x,y in self.end]
        self.assertFalse(chips.held_match(a,b))

    def test_exclude_changed_row(self):
        b=deepcopy(self.pair)
        b["repeat_scroll"]["anchors"]=[(i+1,x,y) for i,x,y in self.end]
        self.assertFalse(chips.held_match(self.pair,b))

    def test_partial_scroll_with_three_common_rows(self):
        self.assertEqual(chips.shifted(self.rows,[(i,x-33,y-33) for i,x,y in self.rows]),33)

    def test_static_or_too_little_evidence(self):
        self.assertIsNone(chips.shifted(self.rows,self.rows))
        self.assertIsNone(chips.shifted(self.rows,[(i,x-33,y-33) for i,x,y in self.rows[:2]]))

    def test_chip_only_labels(self):
        raw=ET.fromstring('<root><node content-desc="Bench chip 10, chip" clickable="true" bounds="[10,10][25,50]"/><node content-desc="Bench chip 1, chip" clickable="true" visible-to-user="false"/><node text="private" clickable="true"/></root>')
        self.assertEqual(chips.chips(raw),[(10,10,10,25,50)])

    def test_no_device_access_by_default(self):
        with patch.dict(os.environ,{},clear=True),patch.object(chips,"adb") as adb:
            with self.assertRaises(ValueError):
                chips.run(None)
            adb.assert_not_called()

    def test_no_device_clear_without_disposable_guard(self):
        with patch.object(chips,"shell",return_value="0") as sh:
            with self.assertRaises(ValueError):
                chips.seed(24)
            self.assertTrue(all(call.args[0]=="getprop" for call in sh.call_args_list))

    def test_reject_horizontal_mismatch(self):
        a=dict(held=[self.pair],horizontal=dict(valid=True,start=self.rows,restored=self.rows,first=dict(end=self.end),repeat=dict(end=self.end)))
        b=deepcopy(a)
        b["horizontal"]["first"]["end"]=[(i,x+15,y+15) for i,x,y in self.end]
        self.assertFalse(chips.compare(a,b)["horizontal"])

    def test_no_scroll_is_not_a_comparison(self):
        block=dict(horizontal=dict(start=self.rows),held=[self.pair])
        self.assertFalse(chips.compare(block,block)["horizontal"])
