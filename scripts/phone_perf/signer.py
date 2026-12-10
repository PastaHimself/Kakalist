"""Attest exactly one signer from a successful SDK apksigner verify --print-certs (stdout only)."""
import argparse
import hashlib
from pathlib import Path
import re


def attest(transcript: str, expected: str) -> None:
    if not re.fullmatch(r"[a-f0-9]{64}", expected):
        raise ValueError("invalid expected certificate digest")
    fields = {}
    label = None
    for line in transcript.splitlines():
        if not line.strip():
            continue
        match = re.fullmatch(
            r"(Signer #1 |V[1234](?:\.1)? Signer: )certificate (DN|SHA-256 digest|SHA-1 digest|MD5 digest): (.+)",
            line,
        )
        if not match:
            raise ValueError("unknown signer record or extra signer")
        source, field, value = match.groups()
        if field in fields or (label is not None and label != source):
            raise ValueError("duplicate or mixed signer records")
        fields[field] = value
        label = source
    if fields.get("SHA-256 digest") != expected or not fields.get("DN"):
        raise ValueError("missing signer or wrong certificate")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("signers", type=Path)
    p.add_argument("certificate_der", type=Path)
    args = p.parse_args()
    der = args.certificate_der.read_bytes()
    if not der:
        raise ValueError("empty exported debug certificate")
    expected = hashlib.sha256(der).hexdigest()
    attest(args.signers.read_text(), expected)
    print("Attested one exact runner debug signing certificate:", expected)
