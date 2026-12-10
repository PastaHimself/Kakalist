import unittest
from scoped_crash import PKG, arm, classify

def event(pid, name, declared=None):
    rows=["FATAL EXCEPTION: main", f"Process: {name}, PID: {declared or pid}",
          "java.lang.SecurityException: private text",
          "    at a.z(SourceFile:123)"]
    return "\n".join(f"12-10 14:02:21.000  {pid}  220 E AndroidRuntime: "+r for r in rows)

class Scope(unittest.TestCase):
    def test_uid(self):
        calls=[]
        def shell(*args):
            calls.append(args)
            return "package:"+PKG+" uid:10355" if args[0]=="cmd" else ""
        self.assertEqual(arm(shell),"10355")
        self.assertEqual(calls[-1],("logcat","-b","crash","-c"))
        with self.assertRaises(ValueError):arm(lambda *a:"package:other uid:10355")
    def test_negative(self):
        for s in [event(111,PKG+":crash"),event(111,"other"),event(111,PKG,333),
                  event(111,PKG)+"\n"+event(112,PKG)]:
            self.assertEqual(classify(s,[]),{"main_fatal":"absent_or_ambiguous"})
    def test_positive(self):
        mp=["com.metrolist.android.App -> a:", "    1:4:void initialize():21:22 -> z"]
        s=event(111,PKG)+"\n"+event(440,PKG+":crash")
        self.assertEqual(classify(s,mp),dict(main_fatal="confirmed",categories=["SecurityException"],
                        mapped_frames=["com.metrolist.android.App.initialize"]))
        self.assertFalse(classify(s,mp+["    5:6:void different():1:1 -> z"])["mapped_frames"])
