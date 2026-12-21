import shutil
import subprocess
import tempfile
from pathlib import Path
from collect import collect

roles = ['kurumi', 'kurumiup', 'kurumi-manual', 'kurumi-launch']
with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    cc = work / 'map-cc'
    shutil.copy(Path(__file__).with_name('map-cc'), cc)
    root = work / 'links'
    root.mkdir(mode=0o700)
    spec = work / 'inputs'
    rows = []
    for i, role in enumerate(roles):
        elf = work / f'unfiltered-{i}'
        subprocess.run([cc, '-x', 'c', '-', '-o', elf], check=True,
                       input=f'int main(void){{return {i};}}'.encode())
        rows.append(f'{role}\t{elf}\t{elf}\n')
    spec.write_text(''.join(rows))
    assert len(collect(root, spec, roles)) == 4
    print('fixture link coverage 4/4')
    def reject(reason):
        try:
            collect(root, spec, roles)
        except ValueError:
            print('rejected', reason)
            return
        raise AssertionError(reason)
    d = next(root.iterdir())
    dup = root / 'link.duplicate'
    shutil.copytree(d, dup)
    reject('ambiguous')
    shutil.rmtree(dup)
    orig = elf.read_bytes()
    elf.write_bytes(orig + b'x')
    reject('mutated executable')
    elf.write_bytes(orig)
    (d / 'raw.map').write_bytes(b'partial')
    reject('partial')
    shutil.rmtree(d)
    reject('missing')
