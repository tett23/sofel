#!/usr/bin/env python3
import hashlib
import json
from pathlib import Path

repo = Path(__file__).resolve().parents[3]
control = repo / '.worktrees/hb-ft-2x-gvar-ft-delta/target/paired-gvar/release/build'
trial = repo / '.worktrees/hb-ft-2x-gvar-header-scan/target/gvar-lto-matched/release/build'
name = {
    'bench': ('sofel-bench', 'bin-sofel-bench.json'),
    'outline': ('sofel-outline', 'lib-sofel_outline.json'),
    'read': ('sofel-read', 'lib-sofel_read.json'),
}
print('crate\tcontrol_profile\ttrial_profile\tmatch')
for label, (crate, file) in name.items():
    def profile(root):
        files = list((root / crate).glob(f'*/fingerprint/{file}'))
        assert len(files) == 1, (root, crate, files)
        return json.loads(files[0].read_text())['profile']
    a, b = profile(control), profile(trial)
    print(f'{label}\t{a}\t{b}\t{int(a == b)}')
    assert a == b, label
for label, root in [('control', repo / '.worktrees/hb-ft-2x-gvar-ft-delta'), ('trial', repo / '.worktrees/hb-ft-2x-gvar-header-scan')]:
    c = root / 'target/bench-c/aarch64-apple-darwin/libbenchshim.a'
    print(f'C_archive\t{label}\t{hashlib.sha256(c.read_bytes()).hexdigest()}')
