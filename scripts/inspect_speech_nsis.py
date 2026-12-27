"""Inspect this product's NSIS payload bytes. Never execute an installer or a child."""
from __future__ import annotations

import argparse
import hashlib
import json
import lzma
from pathlib import Path, PureWindowsPath
import re
import struct
import zlib

PAYLOAD_NAMES = (
    'speech-production-desktop.exe', 'nw-speech.exe',
    'speech-sapi-worker.exe', 'native-runtime.json',
)
MARKER = b'__TAURI_BUNDLE_TYPE_VAR_UNK'
NSIS_MARKER = b'__TAURI_BUNDLE_TYPE_VAR_NSS'
NSIS_MAGIC = bytes.fromhex('efbeadde') + b'NullsoftInst'


def require(condition: bool, code: str) -> None:
    if not condition:
        raise ValueError(code)


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def members(listing: str) -> list[str]:
    """Use 7-Zip -slt's member section, rejecting ambiguous or unsafe payloads."""
    require('\nType = Nsis\n' in listing.replace('\r\n', '\n'), 'NSIS_ARCHIVE_TYPE_REQUIRED')
    require('\n----------\n' in listing.replace('\r\n', '\n'), 'NSIS_LISTING_MEMBER_SECTION_MISSING')
    text = listing.replace('\r\n', '\n').split('\n----------\n', 1)[1]
    selected: dict[str, str] = {}
    seen: set[str] = set()
    for block in re.split(r'\n\s*\n', text):
        fields = dict(line.split(' = ', 1) for line in block.splitlines() if ' = ' in line)
        if 'Path' not in fields:
            continue
        member = fields['Path']
        path = PureWindowsPath(member)
        require(bool(member) and not path.is_absolute() and not path.drive and
                ':' not in member and all(p not in ('..', '.') for p in member.replace('\\', '/').split('/')) and
                not any(c in member for c in ('\0', '\r', '\n')), 'NSIS_UNSAFE_MEMBER')
        require(not any(k in fields for k in ('Symbolic Link', 'Hard Link')), 'NSIS_LINK_MEMBER')
        require(member.casefold() not in seen, 'NSIS_DUPLICATE_MEMBER')
        seen.add(member.casefold())
        if path.name in PAYLOAD_NAMES:
            require(path.name not in selected, 'NSIS_AMBIGUOUS_PAYLOAD')
            require(fields.get('Folder', '-') != '+', 'NSIS_PAYLOAD_IS_DIRECTORY')
            selected[path.name] = member
    require(set(selected) == set(PAYLOAD_NAMES), 'NSIS_REQUIRED_PAYLOAD_MISSING')
    return [selected[name] for name in PAYLOAD_NAMES]


def pe(path: Path, machine: int) -> dict:
    data = path.read_bytes()
    require(len(data) >= 64 and data[:2] == b'MZ', 'INVALID_PE_DOS_HEADER')
    offset = struct.unpack_from('<I', data, 60)[0]
    require(offset + 24 <= len(data) and data[offset:offset + 4] == b'PE\0\0', 'INVALID_PE_HEADER')
    actual = struct.unpack_from('<H', data, offset + 4)[0]
    require(actual == machine, 'PE_MACHINE_MISMATCH')
    return {'machine': hex(actual), 'size': len(data), 'sha256': hashlib.sha256(data).hexdigest()}


def desktop_match(loose: bytes, packaged: bytes) -> dict:
    if loose == packaged:
        require(NSIS_MARKER in packaged, 'NSIS_DESKTOP_MARKER_MISSING')
        return {'kind': 'byte_identical', 'changed_offsets': []}
    require(loose.count(MARKER) == 1 and len(loose) == len(packaged), 'DESKTOP_MARKER_OR_SIZE_MISMATCH')
    offset = loose.index(MARKER)
    require(loose[:offset] + NSIS_MARKER + loose[offset + len(MARKER):] == packaged,
            'DESKTOP_NON_MARKER_BYTES_CHANGED')
    return {'kind': 'tauri_bundle_marker_UNK_to_NSS',
            'changed_offsets': list(range(offset + len(MARKER) - 3, offset + len(MARKER)))}


def decode_nsis(data: bytes) -> tuple[list[bytes], dict]:
    """Only this product's unsigned, CRC-bearing solid-LZMA NSIS form is supported.

    This is an inert payload inspection, not a generic installer implementation.
    Unknown flags, compression or block boundaries fail closed without a fallback.
    """
    require(512 < len(data) <= 128 * 1024 * 1024 and data.count(NSIS_MAGIC) == 1, 'NSIS_FORMAT_UNSUPPORTED')
    offset = data.index(NSIS_MAGIC) - 4
    require(offset >= 512 and offset + 33 < len(data) - 4, 'NSIS_FIRST_HEADER_INVALID')
    header = struct.unpack_from('<7I', data, offset)
    require(header[0] == 0 and 0 < header[5] < 4 * 1024 * 1024 and header[6] == len(data) - offset, 'NSIS_FLAGS_OR_LENGTH_UNSUPPORTED')
    require(zlib.crc32(data[512:-4]) == struct.unpack_from('<I', data, len(data) - 4)[0], 'NSIS_CRC_MISMATCH')
    properties = data[offset + 28]
    filters = {'id': lzma.FILTER_LZMA1, 'dict_size': struct.unpack_from('<I', data, offset + 29)[0],
               'lc': properties % 9, 'lp': (properties // 9) % 5, 'pb': (properties // 9) // 5}
    require(filters == {'id': lzma.FILTER_LZMA1, 'dict_size': 8388608, 'lc': 3, 'lp': 0, 'pb': 2}, 'NSIS_LZMA_FORMAT_UNSUPPORTED')
    decoder = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=[filters])
    stream = decoder.decompress(data[offset + 33:-4], max_length=128 * 1024 * 1024)
    require(decoder.eof and not decoder.unused_data, 'NSIS_DECODE_INCOMPLETE_OR_OVERSIZE')
    cursor = 0
    blocks = []
    inventory = []
    while cursor < len(stream):
        require(cursor + 4 <= len(stream) and len(blocks) < 256, 'NSIS_BLOCK_BOUND_EXCEEDED')
        length = struct.unpack_from('<I', stream, cursor)[0]
        end = cursor + 4 + length
        require(end <= len(stream), 'NSIS_BLOCK_TRUNCATED')
        block = stream[cursor + 4:end]
        inventory.append({'index': len(blocks), 'offset': cursor + 4, 'size': length,
                          'sha256': hashlib.sha256(block).hexdigest()})
        blocks.append(block)
        cursor = end
    require(blocks and len(blocks[0]) == header[5], 'NSIS_FIRST_BLOCK_MISMATCH')
    return blocks, {'format': 'NSIS solid LZMA; no execution', 'first_header_offset': offset,
                    'first_header_words': header, 'lzma_properties': filters, 'crc32': 'PASS',
                    'stream_size': len(stream), 'stream_sha256': hashlib.sha256(stream).hexdigest(),
                    'blocks': inventory}


def extract(repo: Path, installer: Path, payload: Path) -> dict:
    require(not payload.exists(), 'NSIS_FRESH_PAYLOAD_REQUIRED')
    blocks, report = decode_nsis(installer.read_bytes())
    loose = (repo / 'src-tauri/target/release/speech-production-desktop.exe').read_bytes()
    require(loose.count(MARKER) == 1, 'NSIS_LOOSE_MARKER_MISMATCH')
    wanted = {'speech-production-desktop.exe': loose.replace(MARKER, NSIS_MARKER)}
    wanted.update({name: (repo / 'build/native-runtime' / name).read_bytes() for name in PAYLOAD_NAMES[1:]})
    selected = []
    for name, data in wanted.items():
        matches = [index for index, block in enumerate(blocks) if block == data]
        require(len(matches) == 1, 'NSIS_PAYLOAD_ABSENT_OR_AMBIGUOUS:' + name)
        selected.append({'name': name, 'block_index': matches[0], 'sha256': hashlib.sha256(data).hexdigest()})
    payload.mkdir()
    for item in selected:
        with (payload / item['name']).open('xb') as handle:
            handle.write(blocks[item['block_index']])
    report['selected'] = selected
    return report


def process_guard(repo: Path, config: dict, script: str, installer: Path) -> dict:
    """Bind the app hook to generated include order and actual compiled strings.

    This is bounded source/artifact inspection, not native lock-holder acceptance.
    """
    hook_name = config['bundle']['windows']['nsis'].get('installerHooks')
    if hook_name is None:
        return {'policy': 'legacy-force-shutdown', 'native_busy_behavior': 'NOT_RUN'}
    require(hook_name == 'nsis/speech-process-guard.nsh', 'NSIS_PROCESS_GUARD_PATH')
    hook = repo / 'src-tauri' / hook_name
    includes = re.findall(r'^!include "([^"]+)"\s*$', script, re.M)
    matching = [name for name in includes if Path(name).is_absolute() and Path(name).resolve() == hook.resolve()]
    require(len(matching) == 1 and script.index('!include "utils.nsh"') < script.index('!include "' + matching[0] + '"')
            < script.index('!insertmacro CheckIfAppIsRunning'), 'NSIS_PROCESS_GUARD_INCLUDE_ORDER')
    blocks, _ = decode_nsis(installer.read_bytes())
    program = blocks[0]
    for forbidden in ('RmShutdown', 'TerminateProcess', 'taskkill'):
        require(forbidden.encode('utf-16le') not in program, 'NSIS_PROCESS_SHUTDOWN_COMPILED')
    for required in ('RmGetList', 'RmEndSession', 'SPEECH_PROCESS_GUARD:START_FAILED',
                     'SPEECH_PROCESS_GUARD:REGISTER_FAILED', 'SPEECH_PROCESS_GUARD:RESOURCE_BUSY_OR_UNKNOWN',
                     'SPEECH_PROCESS_GUARD:END_FAILED'):
        require(required.encode('utf-16le') in program, 'NSIS_PROCESS_GUARD_NOT_COMPILED')
    return {'policy': 'abort-without-shutdown', 'hook_sha256': digest(hook),
            'compiled_program_sha256': hashlib.sha256(program).hexdigest(), 'native_busy_behavior': 'NOT_RUN'}


def verify(repo: Path, payload: Path, installer: Path, head: str, build_evidence: Path) -> dict:
    result = json.loads((build_evidence / 'package-result.json').read_text(encoding='utf-8-sig'))
    require(result['Status'] == 'PASS' and result['SourceHead'] == head, 'PACKAGE_RECEIPT_SOURCE_MISMATCH')
    stages = sorted(build_evidence.glob('stage-*.json'))
    require(len(stages) == 6, 'PACKAGE_STAGE_RECEIPTS_MISSING')
    for stage in stages:
        receipt = json.loads(stage.read_text(encoding='utf-8-sig'))
        require(receipt['Succeeded'] and receipt['ExitCode'] == 0, 'PACKAGE_STAGE_NOT_SUCCESSFUL')
    for item in result['Locks'] + result['Artifacts']:
        relative = PureWindowsPath(item['Path'])
        require(not relative.drive and '..' not in relative.parts, 'PACKAGE_RECEIPT_UNSAFE_PATH')
        require(digest(repo / item['Path']) == item['Sha256'].lower(), 'PACKAGE_ARTIFACT_CHANGED')
    config = json.loads((repo / 'src-tauri/tauri.conf.json').read_text())
    require(config['identifier'] == 'com.nobodyworld.speech-production' and
            config['productName'] == 'Speech Production' and
            config['bundle']['windows']['nsis']['installMode'] == 'currentUser', 'NSIS_PRODUCT_IDENTITY_CHANGED')
    expected_installer = repo / 'src-tauri/target/release/bundle/nsis' / f'Speech Production_{config["version"]}_x64-setup.exe'
    require(installer.resolve() == expected_installer.resolve(), 'NSIS_INSTALLER_PATH_MISMATCH')
    script_path = repo / 'src-tauri/target/release/nsis/x64/installer.nsi'
    script = script_path.read_text(encoding='utf-8-sig')
    definitions = dict(re.findall(r'^!define (\w+) "([^"]*)"\s*$', script, re.M))
    for name, expected in {'PRODUCTNAME': config['productName'], 'VERSION': config['version'], 'MANUFACTURER': 'nobodyworld',
                           'BUNDLEID': config['identifier'], 'INSTALLMODE': 'currentUser',
                           'MAINBINARYNAME': 'speech-production-desktop', 'ARCH': 'x64',
                           'UNINSTKEY': r'Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCTNAME}',
                           'MANUPRODUCTKEY': r'${MANUKEY}\${PRODUCTNAME}'}.items():
        require(definitions.get(name) == expected, 'NSIS_GENERATED_IDENTITY_MISMATCH:' + name)
    require(Path(definitions['MAINBINARYSRCPATH']).resolve() == (repo / 'src-tauri/target/release/speech-production-desktop.exe').resolve(), 'NSIS_DESKTOP_SOURCE_PATH_MISMATCH')
    require('File "${MAINBINARYSRCPATH}"' in script, 'NSIS_DESKTOP_MAPPING_MISSING')
    for name in PAYLOAD_NAMES[1:]:
        pattern = r'File /a "/oname=native-runtime\\' + re.escape(name) + r'" "([^"]+)"'
        matches = re.findall(pattern, script)
        require(len(matches) == 1 and Path(matches[0]).resolve() == (repo / 'build/native-runtime' / name).resolve(), 'NSIS_RUNTIME_MAPPING_MISMATCH:' + name)
    require({p.name for p in payload.iterdir()} == set(PAYLOAD_NAMES), 'NSIS_EXTRACTED_PAYLOAD_SET_MISMATCH')
    for path in payload.iterdir():
        require(path.is_file() and not path.is_symlink(), 'NSIS_EXTRACTED_LINK_OR_DIRECTORY')
    identities = {name: pe(payload / name, 0x8664) for name in PAYLOAD_NAMES if name.endswith('.exe')}
    for name in PAYLOAD_NAMES[1:]:
        require(digest(payload / name) == digest(repo / 'build/native-runtime' / name), 'NSIS_RUNTIME_MISMATCH:' + name)
    manifest = json.loads((payload / 'native-runtime.json').read_text())
    require(manifest['schema_version'] == 'speech-native-runtime/0.1', 'NSIS_RUNTIME_SCHEMA_MISMATCH')
    require(manifest['worker_sha256'] == digest(payload / 'speech-sapi-worker.exe'), 'NSIS_WORKER_MANIFEST_MISMATCH')
    comparison = desktop_match((repo / 'src-tauri/target/release/speech-production-desktop.exe').read_bytes(),
                               (payload / 'speech-production-desktop.exe').read_bytes())
    # Recompute exactly the source identity owned by prepare-native-runtime.py.
    source_files = sorted([*repo.glob('crates/**/*.rs'), *repo.glob('crates/**/*.cpp'),
                           *repo.glob('crates/**/Cargo.toml'), repo / 'Cargo.toml', repo / 'Cargo.lock'])
    source_hash = hashlib.sha256('\n'.join(p.relative_to(repo).as_posix() + ':' + digest(p) for p in source_files).encode()).hexdigest()
    require(manifest['source_sha256'] == source_hash and manifest['product_version'] == config['version'], 'NSIS_RUNTIME_SOURCE_MISMATCH')
    return {'status': 'PASS', 'source_head': head, 'installer': {'path': str(installer), **pe(installer, 0x14c)},
            'build_evidence': str(build_evidence), 'package_result_sha256': digest(build_evidence / 'package-result.json'),
            'locks': result['Locks'],
            'payload': [{'name': name, 'path': str(payload / name), 'sha256': digest(payload / name),
                         **identities.get(name, {})} for name in PAYLOAD_NAMES],
            'runtime_manifest_sha256': digest(payload / 'native-runtime.json'),
            'runtime_source_sha256': source_hash, 'desktop_comparison': comparison,
            'generated_nsis_sha256': digest(script_path), 'nsis_definitions': definitions,
            'process_guard': process_guard(repo, config, script, installer),
            'product_identifier': config['identifier'], 'install_mode': 'currentUser',
            'registration_collision': 'Existing same-name current-user registration is not isolated by /D',
            'installer_execution': 'NOT_RUN', 'installed_lifecycle_acceptance': 'NOT_RUN'}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    listing = sub.add_parser('members')
    listing.add_argument('--listing', type=Path, required=True)
    extraction = sub.add_parser('extract')
    for name in ('repo', 'installer', 'payload'):
        extraction.add_argument('--' + name, type=Path, required=True)
    check = sub.add_parser('verify')
    for name in ('repo', 'payload', 'installer', 'build-evidence'):
        check.add_argument('--' + name, type=Path, required=True)
    check.add_argument('--head', required=True)
    args = parser.parse_args()
    if args.command == 'members':
        report = members(args.listing.read_text(encoding='utf-8-sig'))
    elif args.command == 'extract':
        report = extract(args.repo, args.installer, args.payload)
    else:
        report = verify(args.repo, args.payload, args.installer, args.head, args.build_evidence)
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
