import pathlib,sys,unittest,xml.etree.ElementTree as ET
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from editorial_view import frame
class Editorial(unittest.TestCase):
    def test_horizontal_duplicate_and_clipped_row_are_not_vertical_evidence(self):
        src='<node scrollable="true" bounds="[0,0][300,600]"><node scrollable="true" bounds="[1,20][299,220]"><node text="Bench track 025" bounds="[2,25][100,200]"/></node><node text="Bench track 001" bounds="[1,300][200,345]"/><node text="Bench track 077" bounds="[1,700][200,745]"/></node>'
        root=ET.fromstring(src)
        self.assertEqual(frame(list(root.iter("node"))),((0,0,300,600),[1]))
