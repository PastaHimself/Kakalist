import csv, glob, math, statistics
from collections import defaultdict
samples = defaultdict(list)
overlap = defaultdict(list)
for filename in sorted(glob.glob('run*.csv')):
    with open(filename, newline='') as f:
        for record in csv.DictReader(f):
            key = int(record['dim']), int(record['pool']), record['mode'].strip()
            samples[key].append(int(record['ns']))
            if key[-1] == 'i8':
                overlap[key[:2]].append(int(record['overlap10']))
print('dimensions,candidates,mode,observations,p50_us,p95_us,mean_top10_overlap_vs_float')
for key, data in sorted(samples.items()):
    d, n, mode = key
    med = statistics.median(data)/1000
    p95 = sorted(data)[math.ceil(.95*len(data))-1]/1000
    print(f'{d},{n},{mode},{len(data)},{med:.3f},{p95:.3f},{statistics.mean(overlap[key[:2]]):.4f}')
