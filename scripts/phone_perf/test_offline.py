import unittest
from offline import classify,accepted,wait_offline

class Offline(unittest.TestCase):
    def setUp(self):
        self.base=["enabled","1","0","0","","Active default network: none","Phone Id=0\nmRadioPowerState=0"]
    def test_explicit_airplane_off_and_legacy_off(self):
        for w in ["0","3"]:
            self.base[2]=w
            self.assertTrue(accepted(classify(*self.base)))
        # Preferences are *not* modem state: keep both pieces of evidence separate.
        self.base[3:5]=["1","isUserDataEnabled=true\nisDataEnabled(internet)=true"]
        state=classify(*self.base)
        self.assertTrue(accepted(state));self.assertEqual(state["mobile_pref"],"1")
        self.assertEqual(state["user_pref"],"true");self.assertEqual(state["radio"],"off")
    def test_fail_closed(self):
        for i,vals in [(0,["disabled",""]),(1,["0"]),(2,["1","2","4","","null"]),
                       (5,["","Active default network: 123","Active default network: none\nActive default network: 101","Active default network: null"]),
                       (6,["","Phone Id=0","Phone Id=0\nmRadioPowerState=1","Phone Id=0\nmRadioPowerState=2","Phone Id=0\nmRadioPowerState=9","Phone Id=0\nmRadioPowerState=0\nPhone Id=1","Phone Id=0\nmRadioPowerState=0\nmRadioPowerState=1"])]:
            for v in vals:
                args=self.base.copy();args[i]=v
                with self.subTest(i=i,v=v): self.assertFalse(accepted(classify(*args)))
    def test_transition_poll(self):
        wifi=iter(["2","3"]); waits=[]
        def shell(*a):
            if a[-1]=="wifi_on":return next(wifi)
            if a[-1]=="mobile_data": return "0"
            if a[-1]=="airplane_mode_on":return "1"
            if a[-1]=="airplane-mode":return "enabled"
            if "dumpsys telephony.registry" in a[0]:return "Phone Id=0\nmRadioPowerState=0"
            return "Active default network: none" if "dumpsys connectivity" in a[0] else ""
        wait_offline(shell, sleep=waits.append,clock=lambda:0)
        self.assertEqual(waits,[.5])
