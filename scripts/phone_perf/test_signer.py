import unittest
from signer import attest

H="ab"*32
def transcript(label, digest=H):
    return f"{label}certificate DN: CN=Android Debug\n{label}certificate SHA-256 digest: {digest}\n"

class Signer(unittest.TestCase):
    def test_legacy_and_build_tools_37(self):
        for label in ["Signer #1 ", "V2 Signer: "]:
            attest(transcript(label), H)
    def test_reject(self):
        valid=transcript("V2 Signer: ")
        for text in ["", valid.replace(H,"cd"*32), valid.replace(H,H[:-1]), valid+valid,
                     valid+transcript("Signer #2 "), valid+transcript("V3 Signer: ","cd"*32),
                     valid+transcript("Signer #1 "), valid+"unrecognized signer format",
                     valid.replace("SHA-256", "SHA-1"), valid.replace("V2 Signer:", "V2 unknown:")]:
            with self.subTest(text=text), self.assertRaises(ValueError): attest(text,H)
