"""Generate and validate the native Android string catalog (stdlib only)."""

import argparse
from collections import Counter
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
MAIN = Path('Android/StreamTube-Android/app/src/main')
ANDROID_NAME = '{http://schemas.android.com/apk/res/android}name'


def folder(tag):
    m = re.fullmatch(r'([a-z]{2,3})(?:-([A-Z][a-z]{3}))?(?:-([A-Z]{2}|[0-9]{3}))?', tag)
    if not m:
        raise ValueError(f'unsupported locale {tag!r}: use language[-Script][-REGION]')
    lang, script, region = m.groups()
    if script or (region and region.isdigit()):
        return 'values-b+' + tag.replace('-', '+')
    return 'values-' + lang + ('-r' + region if region else '')


def strings(directory):
    result = {}
    for path in sorted(directory.glob('*.xml')):
        for node in ET.parse(path).getroot():
            if node.tag not in ('string', 'plurals'):
                continue
            if node.get('translatable') == 'false' and directory.name == 'values':
                continue
            name = node.attrib['name']
            if node.tag == 'plurals':
                name = 'plurals/' + name
            if name in result:
                raise ValueError(f'{path}: duplicate {name}')
            result[name] = node
    return result


def template(res, tag):
    if tag == 'en':
        raise ValueError('English is the default in values/')
    dest = res / folder(tag)
    root = ET.Element('resources')
    root.extend(strings(res / 'values').values())
    # Indent only between resources; markup inside a string can be significant.
    root.text = '\n    '
    for node in root:
        node.tail = '\n    '
    if len(root):
        root[-1].tail = '\n'
    data = ET.tostring(root, encoding='utf-8', xml_declaration=True) + b'\n'
    dest.mkdir()  # Never mix a new template with an existing translator's work.
    path = dest / 'strings.xml'
    with path.open('xb') as f:
        f.write(data)
    return path


# Java Formatter argument index, flags, width, precision and conversion.
FORMAT = re.compile(r'%(?:([1-9]\d*)\$)?([-#+ 0,(<]*)(?:\d+)?(?:\.\d+)?([tT][a-zA-Z]|[bBhHsScCdoxXeEfgGaA%n])')


def signature(text):
    args = Counter()
    implicit = 0
    previous = None
    for index, flags, conversion in FORMAT.findall(text):
        if conversion in ('%', 'n'):
            continue
        if index:
            previous = int(index)
        elif '<' not in flags:
            implicit += 1
            previous = implicit
        args[previous, conversion] += 1
    return args


def forms(node):
    if node.tag == 'string':
        return {'': ''.join(node.itertext())}
    result = {}
    for item in node.findall('item'):
        quantity = item.attrib['quantity']
        if quantity in result or quantity not in ('zero', 'one', 'two', 'few', 'many', 'other'):
            raise ValueError(f"{node.attrib['name']}: unexpected or repeated quantity {quantity}")
        result[quantity] = ''.join(item.itertext())
    return result


def check(res):
    base = strings(res / 'values')
    if not base:
        raise ValueError(f'{res}/values: no translatable strings')
    config = ET.parse(res / 'xml/locales_config.xml').getroot()
    tags = [entry.attrib[ANDROID_NAME] for entry in config.findall('locale')]
    if 'en' not in tags or len(tags) != len(set(tags)):
        raise ValueError('locales_config.xml: expected en and no repeated locales')
    errors = []
    for tag in tags:
        if tag == 'en':
            continue  # English is supplied by values/, not values-en/.
        directory = res / folder(tag)
        translated = strings(directory)
        for name in sorted(base.keys() - translated.keys()):
            errors.append(f'{directory.name}: missing {name}')
        for name in sorted(translated.keys() - base.keys()):
            errors.append(f'{directory.name}: extra {name}')
        for name in sorted(base.keys() & translated.keys()):
            source = forms(base[name])
            target = forms(translated[name])
            if base[name].tag == 'plurals':
                if 'other' not in source:
                    raise ValueError(f'values: {name} needs quantity other')
                if 'other' not in target:
                    errors.append(f'{directory.name}: {name} needs quantity other')
            for quantity, value in target.items():
                label = f'{directory.name}: {name} {quantity}'.rstrip()
                if not value.strip():
                    errors.append(f'{label}: empty')
                elif base[name].get('formatted') != 'false':
                    expected = source[quantity] if quantity in source else source['other']
                    if signature(expected) != signature(value):
                        errors.append(f'{label}: placeholders differ from values/')
    return errors


DIRECT_UI = re.compile(r'\b(?:Text\(\s*(?:text\s*=\s*)?|PrefItem\.Group\(\s*|contentDescription\s*=\s*)"')


def ui_errors(diff):
    errors = []
    for line in diff.splitlines():
        if line.startswith('+++ '):
            path = line[4:].removeprefix('b/').rstrip()
        elif line.startswith('@@ '):
            number = int(re.match(r'@@ -[\d,]+ \+(\d+)', line)[1])
        elif line.startswith('+'):
            code = line[1:].lstrip()
            if not code.startswith(('//', '/*', '*')) and DIRECT_UI.search(code):
                errors.append(f'{path}:{number}: use a string resource for this UI literal')
            number += 1
        elif line.startswith(' '):
            number += 1
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('template').add_argument('locale', help='e.g. de or pt-BR')
    commands.add_parser('check').add_argument('--base', help='also check Kotlin lines added since this Git revision')
    args = parser.parse_args()
    res = ROOT / MAIN / 'res'
    if args.command == 'template':
        print(template(res, args.locale))
        return 0
    errors = check(res)
    if args.base:
        diff = subprocess.check_output(['git', 'diff', '--no-ext-diff', '--no-color', '--unified=0',
                                        '--dst-prefix=b/', '--end-of-options', args.base, '--',
                                        f'{MAIN}/**/*.kt'], cwd=ROOT, text=True)
        errors.extend(ui_errors(diff))
    for error in errors:
        print(error, file=sys.stderr)
    return bool(errors)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, ET.ParseError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc))
