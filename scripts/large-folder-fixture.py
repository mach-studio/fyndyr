#!/usr/bin/env python3
"""Create a disposable icon-view fixture; Enter removes only this temporary tree."""

import argparse
import json
import struct
import tempfile
import zlib
from pathlib import Path


def png(seed):
    def chunk(kind, data):
        return struct.pack('!I', len(data)) + kind + data + struct.pack('!I', zlib.crc32(kind + data))

    width, height = 96, 64
    pixels = (b'\0' + bytes((seed % 256, (seed * 7) % 256, (seed * 13) % 256)) * width) * height

    return (
        b'\x89PNG\r\n\x1a\n'
        + chunk(b'IHDR', struct.pack('!2I5B', width, height, 8, 2, 0, 0, 0))
        + chunk(b'IDAT', zlib.compress(pixels))
        + chunk(b'IEND', b'')
    )


def fill_entries(items, count):
    kinds = {'folders': 0, 'images': 0, 'text': 0, 'other': 0}

    for index in range(count):
        name = f'Item {index:05d}'
        if index % 100 == 0:
            name = '.' + name
        if index % 20 == 0:
            folder = items / name
            folder.mkdir()
            (folder / 'Read me.txt').write_text('Disposable Fyndyr fixture.\n', encoding='utf-8')
            kinds['folders'] += 1
        elif index % 4 == 1:
            (items / (name + '.png')).write_bytes(png(index))
            kinds['images'] += 1
        elif index % 4 == 2:
            (items / (name + ' Résumé 日本語.txt')).write_text('Preview line\n' * 80, encoding='utf-8')
            kinds['text'] += 1
        else:
            (items / (name + '.bin')).write_bytes(bytes(range(32)))
            kinds['other'] += 1

    assert sum(kinds.values()) == count
    assert sum(1 for _ in items.iterdir()) == count
    return kinds


def create_fixture(root, count, columns=1):
    items = root / 'items'
    items.mkdir()
    current = items
    kinds = None

    for level in range(columns):
        kinds = fill_entries(current, count)
        if level + 1 < columns:
            # This branch and its Read me.txt were created above, inside our
            # temporary directory. Populate it with another complete grid.
            current = current / 'Item 00020'
            (current / 'Read me.txt').unlink()

    return items, kinds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--count', type=int, default=10000)
    parser.add_argument('--columns', type=int, default=1, help='Dense directory columns linked through Item 00020.')
    parser.add_argument('--verify-only', action='store_true', help='Create, verify, and clean up without waiting.')
    args = parser.parse_args()

    if not 1 <= args.count <= 100000:
        parser.error('--count must be between 1 and 100000')
    if not 1 <= args.columns <= 10 or (args.columns > 1 and args.count < 21):
        parser.error('--columns must be 1..10; multiple columns require --count >= 21')

    # No user-supplied output path: cleanup can only remove our temporary tree.
    with tempfile.TemporaryDirectory(prefix='fyndyr-large-folder-') as temporary:
        items, kinds = create_fixture(Path(temporary), args.count, args.columns)
        print(
            json.dumps(
                {
                    'path': str(items),
                    'entries_per_column': args.count,
                    'columns': args.columns,
                    'per_column_counts': kinds,
                },
                ensure_ascii=False,
            ),
            flush=True,
        )
        if args.verify_only:
            print('Fixture verified; temporary data will be removed.')
        else:
            print('Open this folder in Fyndyr; keep this terminal running for both builds.')
            try:
                input('Press Enter when finished to remove the temporary fixture: ')
            except (EOFError, KeyboardInterrupt):
                pass


if __name__ == '__main__':
    main()
