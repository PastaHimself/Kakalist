import pathlib,sys,unittest,xml.etree.ElementTree as ET
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from entrypoint import flags,activity,FIXTURE,CRASH,MAIN,PKG,BUTTON,ART
class Entry(unittest.TestCase):
    def test_exact_or_transformed_and_no_guess(self):
        def n(text,kind="Button"):
            return ET.Element("node",{"class":"android.widget."+kind,"text":text,"clickable":"true","enabled":"true"})
        for a,b in [(BUTTON,ART),(BUTTON.upper(),ART.upper())]:
            st,buttons=flags([n(a),n(b)]);self.assertEqual((len(buttons),st["artwork"]),(1,1))
        self.assertFalse(flags([n("Prepare"),n(BUTTON,"TextView")])[1])
    def test_crash_and_foreground(self):
        for klass,expected in [(MAIN,"main"),(CRASH,"crash"),(FIXTURE,"fixture")]:
            self.assertEqual(activity("mCurrentFocus=Window{f01 u0 "+PKG+"/"+klass+"}"),expected)
        self.assertEqual(activity("other.package/"+FIXTURE),"unknown")
        self.assertEqual(activity(PKG+"/"+MAIN+" "+PKG+"/"+FIXTURE),"ambiguous")
