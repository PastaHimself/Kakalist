"""Generate two API 35 dex-metadata files without editing the APK or its profile."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import zipfile


TARGETS = {
    'ChipShelf': 'components.ChipShelfKt',
    'ListItemTitle-cd68TDI': 'components.YTItemCardsKt',
    'YTGridItem-nB3x1JU': 'components.YTItemCardsKt',
    'YTListItem': 'components.YTItemCardsKt',
    'build-d8LSEHM': 'screens.HomeShelfBuilder',
}


def require(ok):
    if not ok:
        raise ValueError('incomplete or mismatched profile sidecar evidence')


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def target_rules(mapping):
    # R8 can move a method into another class. Require its source and unique
    # surviving holder in THIS build, not a holder or method ID from another APK.
    hits = {name: set() for name in TARGETS}
    holder = None
    for line in mapping:
        if not line.startswith((' ', '#')):
            holder = line.rstrip().rpartition(' -> ')[-1].removesuffix(':')
            continue
        name = line.rstrip().rpartition(' -> ')[-1]
        if name in TARGETS and (' com.metrolist.shared.ui.' + TARGETS[name] + '.' + name + '(') in line:
            require(holder)
            hits[name].add('HSPL' + holder.replace('.', '/') + ';->' + name)
    require(all(len(s) == 1 for s in hits.values()))
    return set.union(*hits.values())


def exact_delta(stock, candidate, rules):
    before, after = set(stock), set(candidate)
    added = after - before
    require(len(stock) == len(before) > 0 and len(candidate) == len(after))
    require(before <= after and len(added) == len(rules) == 5)
    require({x.partition('(')[0] for x in added} == rules)
    require(not {x.lstrip('HSP') for x in before} & {x[3:] for x in added})


def make_pair(apk, out):
    work = Path('androidApp/build')
    combined = work / 'intermediates/combined_art_profile/benchmark/compileBenchmarkArtProfile/baseline-prof.txt'
    with (work / 'outputs/mapping/benchmark/mapping.txt').open() as mapping:
        rules = target_rules(mapping)
    target = out / 'plus-five.txt'
    target.write_text(combined.read_text().rstrip() + '\n' +
                      ''.join(x+'(**)**\n' for x in sorted(rules)))

    def profgen(command, *args):
        subprocess.run(['profgen', command, *args, '-a', apk], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)

    # Android S+ needs V015 at install. Do not copy the V010 profile from the APK.
    source = out / 'stock.dm'
    profgen('extractProfile', '-odm', source, '-pf', 'v0_1_5_s')
    with zipfile.ZipFile(source) as z, zipfile.ZipFile(apk) as az:
        require(sorted(z.namelist()) == ['primary.prof','primary.profm'])
        stock, meta = z.read('primary.prof'), z.read('primary.profm')
        require(meta == az.read('assets/dexopt/baseline.profm'))
    original = digest(apk)
    rows, data = {}, {}
    for arm, text in [('A', combined), ('B', target)]:
        path = out / arm
        path.mkdir()
        prof = path / 'primary.prof'
        dump = path / 'dump.txt'
        profgen('bin', text, '-o', prof, '-pf', 'v0_1_5_s')
        data[arm] = prof.read_bytes()
        require(data[arm].startswith(b'pro\x00015\x00'))
        profgen('dumpProfile', '-p', prof, '-o', dump)  # strict CRC/DEX validation
        rows[arm] = dump.read_text().splitlines()
    require(data['A'] == stock)
    exact_delta(rows['A'], rows['B'], rules)
    hashes = {}
    for arm in 'AB':
        path = out / arm / 'base.dm'
        with zipfile.ZipFile(path, 'x') as z:
            for name, blob in [('primary.prof', data[arm]), ('primary.profm', meta)]:
                z.writestr(zipfile.ZipInfo(name), blob, compress_type=zipfile.ZIP_DEFLATED)
        with zipfile.ZipFile(path) as z:
            require(z.read('primary.prof') == data[arm] and z.read('primary.profm') == meta)
        hashes[arm] = digest(path)
    require(original == digest(apk) and hashes['A'] != hashes['B'])
    receipt = {'apk':original, 'dm':hashes, 'rows':{k:len(v) for k,v in rows.items()}}
    (out / 'pair.json').write_text(json.dumps(receipt))
    print('PROFILE_PAIR', json.dumps(receipt), flush=True)


if __name__ == '__main__':
    make_pair(Path(sys.argv[1]), Path(sys.argv[2]))
