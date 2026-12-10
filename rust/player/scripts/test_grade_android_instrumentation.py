import unittest
from grade_android_instrumentation import CASES,SINGLE,grade
def sample(cases):
    out=[];n=len(cases)
    for i,(c,t) in enumerate(cases,1):
        for status in (1,0):
            for k,v in [('class',c),('test',t),('current',i),('numtests',n),('id','AndroidJUnitRunner')]:
                out.append(f"INSTRUMENTATION_STATUS: {k}={v}")
            out.append(f"INSTRUMENTATION_STATUS_CODE: {status}")
    return '\n'.join(out+[f"OK ({n} test{'' if n==1 else 's'})","INSTRUMENTATION_CODE: -1"])
class Grading(unittest.TestCase):
    def test_complete(self):
        for cases in (CASES,SINGLE):grade(sample(cases),len(cases))
    def test_contradictions(self):
        s=sample(SINGLE)
        for a,b in [("OK (","FAILURES!!!\nOK ("),("OK (","INSTRUMENTATION_ABORTED\nOK ("),("OK (","shortMsg=Process crashed.\nOK ("),("OK (1 test)","OK (1 test)\nOK (1 test)"),("OK (1 test)","OK (0 tests)"),("CODE: -1","CODE: 0"),("CODE: -1","CODE: -1\nINSTRUMENTATION_CODE: -1"),("STATUS_CODE: 0","STATUS_CODE: -1"),("STATUS_CODE: 0","STATUS_CODE: -2"),("STATUS_CODE: 0","STATUS_CODE: -3"),("STATUS_CODE: 0","STATUS_CODE: -4"),("STATUS_CODE: 1","STATUS_CODE: 0"),("AndroidJUnitRunner","OtherRunner"),("numtests=1","numtests=2"),("current=1","current=0")]:
            with self.subTest(b=b),self.assertRaises(ValueError):grade(s.replace(a,b),1)
        with self.assertRaises(ValueError):grade("OK (1 test)\nINSTRUMENTATION_CODE: -1",1)
        with self.assertRaises(ValueError):grade(sample([next(iter(SINGLE))]*3),3)
if __name__=='__main__':unittest.main()
