#!/usr/bin/env python3
"""Preload the unmodified wrapper cache from Gradle's official HTTPS sources, then let gradlew verify/unpack."""
import hashlib
import os
import pathlib
import subprocess
import sys
import tempfile

URL = 'https://services.gradle.org/distributions/gradle-9.9.3-bin.zip'
SHA = '4f2135b741f272acc88c168a52202a0a63fceee0cd61ee753da79694cd2b1e4b'

def base36(n):
    result = ''
    while n:
        n, r = divmod(n, 36)
        result = '0123456789abcdefghijklmnopqrstuvwxyz'[r] + result
    return result or '0'

def digest(path):
    h=hashlib.sha256()
    with open(path,'rb') as source:
        for block in iter(lambda: source.read(1024*1024),b''):
            h.update(block)
    return h.hexdigest()

def main():
    config = pathlib.Path('gradle/wrapper/gradle-wrapper.properties').read_text()
    props = dict(line.split('=', 1) for line in config.splitlines() if '=' in line)
    if props['distributionUrl'].replace('\\:', ':') != URL or props['distributionSha256Sum'] != SHA:
        raise SystemExit('Wrapper changed: review pinned Gradle distribution')
    home = pathlib.Path(sys.argv[1]).resolve()
    key = base36(int.from_bytes(hashlib.md5(URL.encode(),usedforsecurity=False).digest(),'big')) # wrapper cache naming, NOT verification
    dest = home / 'wrapper' / 'dists' / 'gradle-9.9.3-bin' / key
    dest.mkdir(parents=True,exist_ok=True)
    final = dest/'gradle-9.9.3-bin.zip'
    if final.exists():
        if not final.is_file() or final.is_symlink() or digest(final)!=SHA:
            raise SystemExit('Existing Gradle archive is not the pinned distribution')
        return
    for url in ('https://downloads.gradle.org/distributions/gradle-9.9.3-bin.zip', URL):
        with tempfile.NamedTemporaryFile(dir=dest) as tmp:
            try:
                subprocess.run(['curl','--fail','--silent','--show-error','--location','--proto','=https','--proto-redir','=https',
                    '--retry','1','--connect-timeout','15','--max-time','180','--output',tmp.name,url],check=True)
            except subprocess.CalledProcessError:
                continue
            if digest(tmp.name)!=SHA:
                raise SystemExit('Gradle checksum mismatch; refusing the archive')
            # Link the verified bytes atomically into the private cache. Do not mint .zip.ok.
            os.link(tmp.name,final)
            print('Verified official Gradle 9.9.3 archive in wrapper cache',key)
            return
    raise SystemExit('Neither official Gradle distribution endpoint was available')
if __name__=='__main__':main()
