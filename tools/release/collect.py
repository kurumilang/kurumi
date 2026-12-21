"""Collect each private run on the host. TSV fields: role, linker absolute output, staged file."""
import hashlib
import sys
from pathlib import Path


def digest(path):
    if path.is_symlink() or not path.is_file() or not path.stat().st_size:
        raise ValueError(path)
    return hashlib.sha256(path.read_bytes()).hexdigest()


def collect(root, spec, required):
    roles = set(required)
    if len(required) != len(roles) or not {'kurumi', 'kurumiup', 'kurumi-manual', 'kurumi-launch'} <= roles:
        raise ValueError('invalid frozen scope')
    records = []
    tools = set()
    for d in sorted(root.iterdir()):
        if d.is_symlink() or not d.name.startswith('link.'):
            raise ValueError(d)
        tools.add(digest(d / 'tools'))
        if (d / 'status').read_bytes() != b'0\n':
            raise ValueError(d)
        if (d / 'kind').read_bytes() == b'nonlink\n':
            if (d / 'raw.map').exists():
                raise ValueError(d)
            continue
        files = 'argv cwd tools kind path status raw.map elf.sha256'.split()
        expected = ''.join(f'{digest(d / f)}  {f}\n' for f in files)
        if (d / 'record').read_text() != expected or (d / 'kind').read_bytes() != b'link\n':
            raise ValueError(d)
        path, = (d / 'path').read_text().splitlines()
        output = [line for line in (d / 'raw.map').read_bytes().splitlines() if line.startswith(b'OUTPUT(')]
        if len(output) != 1 or not output[0].endswith(b')'):
            raise ValueError(d)
        argv = (d / 'argv').read_bytes().split(b'\0')
        name = argv[argv.index(b'-o') + 1] if b'-o' in argv else b'a.out'
        if not output[0].startswith(b'OUTPUT(' + name + b' '):
            raise ValueError('map output mismatch')
        records.append((path, d))
    if len(tools) != 1:
        raise ValueError('inconsistent driver records')
    rows = []
    used = set()
    for line in spec.read_text().splitlines():
        role, path, file = line.split('\t')
        roles.remove(role)
        h = digest(Path(file))
        matches = [d for p, d in records if p == path]
        if not Path(path).is_absolute() or len(matches) != 1 or path in used:
            raise ValueError(f'missing or ambiguous map for {role}')
        used.add(path)
        d = matches[0]
        if (d / 'elf.sha256').read_text() != f'{h}  -\n':
            raise ValueError(f'changed executable for {role}')
        rows.append(f"{role}\t{h}\t{digest(d / 'raw.map')}\t{d.name}\t{digest(d / 'record')}")
    if roles:
        raise ValueError(f'missing {roles}')
    return sorted(rows)


if __name__ == '__main__':
    print(*collect(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:]), sep='\n')
