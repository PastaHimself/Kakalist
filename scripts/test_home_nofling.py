import unittest
from unittest.mock import patch
from home_ab.nofling import matching, measure
from home_ab.compare import pixel_match

class NoFling(unittest.TestCase):
    def test_strict_anchor_windows(self):
        for fn in (matching,pixel_match):
            self.assertTrue(fn([(1,10,50)],[(1,12,53)]))
            self.assertFalse(fn([(1,10,50)],[(1,19,50)]))
            self.assertFalse(fn([(1,10,50)],[(2,10,50)]))
    def control(self,final):
        cmds=[]
        def shell(*args):
            cmds.append(args)
            if args[0]=="pm": return "package:/data/app/"+args[-1]+"/base.apk"
            if args[:2]==("am","start"): return "Status: ok\nTotalTime: 123"
            if args[0]=="env": return "HOME_TOUCH_OK strokes=1 max_late_ms=3"
            return ""
        r=(0,0,500,700)
        top=((1,0,40),(2,40,80))
        held=((3,0,40),(4,40,80))
        fling=((final,0,40),(final+1,40,80))
        with patch("home_ab.nofling.wait_for",side_effect=[(r,k) for k in (top,top,held,held,top,fling)]),patch("home_ab.nofling.time.sleep"):
            result=measure(shell,"example.app",True)
        self.assertEqual(["hold","fling"],[c[-1] for c in cmds if c[0]=="env"])
        self.assertTrue(all(c[1]=="CLASSPATH=/data/app/example.app.test/base.apk:/data/app/example.app/base.apk" for c in cmds if c[0]=="env"))
        return result
    def test_positive_control_requires_extra_movement(self):
        self.assertIn("fling",self.control(6))
        with self.assertRaisesRegex(ValueError,"not distinguishable"): self.control(3)

class WarmReset(unittest.TestCase):
    def reset(self,snapshots,pids):
        from home_ab.nofling import restore_in_place
        cmds=[]
        def shell(*args):
            cmds.append(args)
            return next(pids) if args[0]=="pidof" else ""
        with patch("home_ab.nofling.time.sleep"):
            restore_in_place(shell,"example.app","123",(0,0,500,700),[(1,0,40)],lambda:next(snapshots))
        return cmds
    def test_only_stock_input_then_twice_stable_top(self):
        off=[(2,0,40)]; top=[(1,0,40)]
        cmds=self.reset(iter([off,top,off,top,top]),iter(["123"]*5))
        self.assertEqual(3,sum(c[:2]==("input","swipe") for c in cmds))
        self.assertFalse(any(c[0] in ("am","env") for c in cmds))
    def test_reject_restart_or_pixel_miss(self):
        with self.assertRaisesRegex(ValueError,"process changed"):
            self.reset(iter([]),iter(["321"]))
        with self.assertRaisesRegex(ValueError,"stable original pixel"):
            self.reset(iter([[(1,9,49)]]*4),iter(["123"]*4))
