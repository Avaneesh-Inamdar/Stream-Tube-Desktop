"""Generate and validate the native Android string catalog (stdlib only)."""

import argparse
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
MAIN = Path('Android/StreamTube-Android/app/src/main')
ANDROID_NAME = '{http://schemas.android.com/apk/res/android}name'
TEMPLATE_MARKER = 'TRANSLATION TEMPLATE: replace the English text and remove this comment.'


def folder(tag):
    m = re.fullmatch(r'([a-z]{2,3})(?:-([A-Z][a-z]{3}))?(?:-([A-Z]{2}|[0-9]{3}))?', tag)
    if not m:
        raise ValueError(f'unsupported locale {tag!r}: use language[-Script][-REGION]')
    lang, script, region = m.groups()
    if script or lang == 'car' or (region and region.isdigit()):
        return 'values-b+' + tag.replace('-', '+')
    return 'values-' + lang + ('-r' + region if region else '')


# Only MCC/MNC may precede the locale. 'car' is a UI mode, not a language
# qualifier (use b+car for the language). Other qualifiers can follow it.
LOCALE_DIR = re.compile(
    r'^values-(?:mcc\d{3}-)?(?:mnc\d{1,3}-)?'
    r'(?:b\+([A-Za-z0-9+]+)|(?!car(?:-|$))([a-z]{2,3})(?:-r([A-Z]{2}))?)(?:-|$)'
)


def directory_locale(name):
    match = LOCALE_DIR.match(name)
    if match:
        bcp47, language, region = match.groups()
        return bcp47.replace('+', '-') if bcp47 else '-'.join(filter(None, (language, region)))
    return None


def strings(directory):
    result = {}
    for path in sorted(directory.glob('*.xml')):
        for node in ET.parse(path).getroot():
            if node.tag not in ('string', 'plurals'):
                continue
            if node.get('translatable') == 'false' and directory.name == 'values':
                continue
            name = node.get('name')
            if not name:
                raise ValueError(f'{path}: <{node.tag}> is missing a name attribute')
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
    root.append(ET.Comment(f' {TEMPLATE_MARKER} '))
    root.extend(strings(res / 'values').values())
    # Indent only between resources; markup inside a string can be significant.
    root.text = '\n    '
    for node in root:
        node.tail = '\n    '
    if len(root):
        root[-1].tail = '\n'
    data = ET.tostring(root, encoding='utf-8', xml_declaration=True) + b'\n'
    try:
        dest.mkdir()  # Never mix a new template with an existing translator's work.
    except FileExistsError:
        raise FileExistsError(f'{dest.name} already exists; refusing to overwrite') from None
    path = dest / 'strings.xml'
    with path.open('xb') as f:
        f.write(data)
    return path


# Java Formatter argument index, flags, width, precision and conversion.
FORMAT = re.compile(r'%(?:([1-9]\d*)\$)?([-#+ 0,(<]*)(?:\d+)?(?:\.\d+)?([tT][a-zA-Z]|[bBhHsScCdoxXeEfgGaA%n])')


def signature(text):
    # Java Formatter allows an indexed argument to appear more than once, so
    # compare the distinct (argument, conversion) pairs rather than counts.
    args = set()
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
        args.add((previous, conversion))
    return args


def forms(node):
    if node.tag == 'string':
        return {'': ''.join(node.itertext())}
    result = {}
    for item in node.findall('item'):
        quantity = item.get('quantity')
        if quantity is None:
            raise ValueError(f"{node.attrib['name']}: plural item is missing its quantity")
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
    for directory in sorted([res / 'values', *res.glob('values-*')]):
        for path in sorted(directory.glob('*/**/*.xml')):
            errors.append(f'{path.relative_to(res).as_posix()}: nested XML is not a values resource; '
                          'place it directly in values/ (default) or values-<locale>/')
    for directory in sorted(res.glob('values-*')):
        locale = directory_locale(directory.name) if directory.is_dir() else None
        if locale == 'en':
            errors.append(f'{directory.name}: keep default English resources in values/')
        elif locale and locale not in tags:
            errors.append(f'{directory.name}: register {locale} in locales_config.xml')
    for tag in tags:
        if tag == 'en':
            continue  # English is supplied by values/, not values-en/.
        directory = res / folder(tag)
        if not directory.is_dir():
            errors.append(f'{directory.name}: directory missing')
            continue
        for path in sorted(directory.glob('*.xml')):
            if TEMPLATE_MARKER in path.read_text(encoding='utf-8'):
                errors.append(
                    f'{path.relative_to(res).as_posix()}: translation template marker remains; '
                    'replace the English text and remove the comment'
                )
        translated = strings(directory)
        if not translated:
            errors.append(f'{directory.name}: no translatable strings')
            continue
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


# Keep quoted strings and comments opaque so their punctuation cannot look
# like call arguments. Only inspect arguments that begin on this added line.
TOKENS = re.compile(r'''//.*|/\*.*?(?:\*/|$)|"(?:\\.|[^"\\])*"?| '(?:\\.|[^'\\])*'? |\w+|[^\s]''', re.X)
PREF_ITEMS = {'Group', 'Toggle', 'Choice', 'Action', 'Custom', 'Input'}


def direct_ui_literals(line):
    """The string literals on this line that reach the user as they are written."""
    tokens = [t for t in TOKENS.findall(line) if not t.startswith(('//', '/*'))]
    stack = []
    found = []
    for i, token in enumerate(tokens):
        if token in ('(', '[', '{'):
            call = tokens[i - 1] if i and token == '(' else None
            if call in PREF_ITEMS and i >= 3 and tokens[i - 3:i - 1] == ['PrefItem', '.']:
                call = 'pref-title'
            stack.append((call, 0, i + 1))
        elif token in (')', ']', '}') and stack:
            stack.pop()
        elif token == ',' and stack:
            call, index, _ = stack[-1]
            stack[-1] = (call, index + 1, i + 1)
        elif token.startswith('"'):
            if i >= 2 and tokens[i - 2:i] == ['contentDescription', '=']:
                found.append(token)
            if stack:
                call, index, start = stack[-1]
                if call in ('Text', 'pref-title'):
                    name = 'text' if call == 'Text' else 'title'
                    if (index == 0 and i == start) or (i == start + 2 and tokens[start:i] == [name, '=']):
                        found.append(token)
                if call == 'Icon' and index == 1 and i == start:
                    found.append(token)
    return found


def ui_errors(diff, known=None):
    """Literals shown to the user on added lines. `known` maps a path to the
    literals its version at the merge base already had: a line that only changes
    around one of those adds no text, so it is not flagged."""
    known = known or {}
    errors = []
    for line in diff.splitlines():
        if line.startswith('+++ '):
            path = line[4:].removeprefix('b/').rstrip()
        elif line.startswith('@@ '):
            number = int(re.match(r'@@ -[\d,]+ \+(\d+)', line)[1])
        elif line.startswith('+'):
            code = line[1:].lstrip()
            if not code.startswith(('//', '/*', '*')) and any(literal not in known.get(path, ()) for literal in direct_ui_literals(code)):
                errors.append(f'{path}:{number}: use a string resource for this UI literal')
            number += 1
        elif line.startswith(' '):
            number += 1
    return errors


def added_ui_errors(base):
    # Compare with the branch point, not the base tip: a stale branch would
    # otherwise look like it re-added lines that the base has since fixed.
    merge_base = subprocess.check_output(['git', 'merge-base', base, 'HEAD'], cwd=ROOT, text=True).strip()
    diff = subprocess.check_output(['git', 'diff', '--no-ext-diff', '--no-color', '--unified=0',
                                    '--dst-prefix=b/', '--end-of-options', merge_base, '--',
                                    f'{MAIN}/**/*.kt'], cwd=ROOT, text=True)
    known = {}
    for path in dict.fromkeys(line[4:].removeprefix('b/').rstrip() for line in diff.splitlines() if line.startswith('+++ ')):
        before = subprocess.run(['git', 'show', f'{merge_base}:{path}'], cwd=ROOT, capture_output=True, text=True)
        if before.returncode == 0:
            known[path] = {token for token in TOKENS.findall(before.stdout) if token.startswith('"')}
    return ui_errors(diff, known)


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
        errors.extend(added_ui_errors(args.base))
    for error in errors:
        print(error, file=sys.stderr)
    return bool(errors)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, ET.ParseError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc))
