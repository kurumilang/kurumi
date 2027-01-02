"""Profile the same Kurumi benchmark source against two or more CLI builds."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import random
import subprocess
import tempfile

import compare

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--repeats', type=int, default=21)
    parser.add_argument('compilers', nargs='+', type=Path)
    args = parser.parse_args()
    os.environ.pop("KURUMI_GC_PROFILE", None)
    if args.repeats < 3:
        parser.error('at least three repeats required')
    source = compare.SOURCES / 'wave1.krm'
    payload = b'KurumiBench01234' * 1024
    workloads = dict(compare.WORKLOADS, list_index=1000000, array_index=1000000)
    result = {'host_before': compare.host(), 'workloads': workloads,
              'source_sha256': hashlib.sha256(source.read_bytes()).hexdigest(), 'builds': []}
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        compare.MEASURE = str(work / 'measure')
        subprocess.run(['gcc', '-std=c11', '-O2', compare.SOURCES / 'measure.c',
                        '-o', compare.MEASURE], check=True)
        (work / 'payload').write_bytes(payload)
        cases = []
        for index, compiler in enumerate(args.compilers):
            program = work / f'bench{index}.krm'
            program.write_bytes(source.read_bytes())
            executable = program.with_suffix('')
            compiler = compiler.resolve()
            build = {'compiler_sha256': hashlib.sha256(compiler.read_bytes()).hexdigest(),
                     'version': subprocess.check_output([compiler, 'version'], text=True).strip(),
                     'samples': {}}
            result['builds'].append(build)
            for profile, flags in [('debug', []), ('release', ['--release'])]:
                subprocess.run([compiler, 'build', *flags, program], cwd=work, check=True)
                binary = executable.rename(work / f'bench{index}-{profile}')
                for mode, n in {'startup': 0, **workloads}.items():
                    rows = {'raw': [], 'gc': []}
                    build['samples'][f'{profile}/{mode}'] = rows
                    cmd = [binary, mode, str(n), work / 'payload']
                    expected = n * (n - 1) // 2 if mode.endswith('_index') else compare.oracle(mode, n, payload)
                    cases.append((cmd, expected, rows))
        rng = random.Random(42)
        for _ in range(args.repeats):
            rng.shuffle(cases)
            for cmd, expected, rows in cases:
                sample = compare.capture(cmd, work)
                checksum, elapsed = map(int, sample.pop('output').split())
                if checksum != expected or elapsed < 0:
                    raise ValueError(f'unexpected output: {cmd}: {checksum}, {elapsed}')
                rows['raw'].append(dict(sample, algorithm_us=elapsed))
        for cmd, expected, rows in cases:
            rows.update({k: compare.stats([r[k] for r in rows['raw']])
                         for k in ('wall_us', 'algorithm_us', 'rss_kib')})
            env = dict(os.environ, KURUMI_GC_PROFILE='1')
            for _ in range(3):
                run = subprocess.run(cmd, cwd=work, env=env, check=True,
                                     text=True, capture_output=True)
                if int(run.stdout.split()[0]) != expected:
                    raise ValueError(f'profile checksum: {cmd}')
                if run.stderr.startswith('kurumi_gc '):
                    fields = [s.split('=', 1) for s in run.stderr.split()[1:]]
                    rows['gc'].append({k: int(v) for k, v in fields})
    result['host_after'] = compare.host()
    args.output.write_text(json.dumps(result, indent=2) + '\n')

if __name__ == '__main__':
    main()
