import unittest
from offline import classify,wait_offline

class Offline(unittest.TestCase):
    def setUp(self):
        self.base=["enabled","1","0","0","","Active default network: none"]
    def accepted(self,args):
        a,w,m,n=classify(*args);return a and w in ("0","3") and m=="off" and n=="none"
    def test_explicit_airplane_off_and_legacy_off(self):
        for w in ["0","3"]:
            self.base[2]=w
            self.assertTrue(self.accepted(self.base))
        self.base[3:5]=["null","isUserDataEnabled=false\nisDataEnabled(internet)=false"]
        self.assertTrue(self.accepted(self.base))
    def test_fail_closed(self):
        for i,vals in [(0,["disabled",""]),(1,["0"]),(2,["1","2","4","","null"]),
                       (3,["1","null",""]),(4,["isDataEnabled(internet)=false","isUserDataEnabled=false\nisDataEnabled(internet)=true","unknown"]),
                       (5,["","Active default network: 123","Active default network: none\nActive default network: 101","Active default network: null"])]:
            for v in vals:
                args=self.base.copy();args[i]=v
                with self.subTest(i=i,v=v): self.assertFalse(self.accepted(args))
    def test_transition_poll(self):
        wifi=iter(["2","3"]); waits=[]
        def shell(*a):
            if a[-1]=="wifi_on":return next(wifi)
            if a[-1]=="mobile_data": return "0"
            if a[-1]=="airplane_mode_on":return "1"
            if a[-1]=="airplane-mode":return "enabled"
            return "Active default network: none" if "dumpsys connectivity" in a[0] else ""
        wait_offline(shell, sleep=waits.append,clock=lambda:0)
        self.assertEqual(waits,[.5])
