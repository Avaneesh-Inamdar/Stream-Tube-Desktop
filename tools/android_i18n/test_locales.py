import subprocess
import tempfile
import unittest
import unittest.mock
import xml.etree.ElementTree as ET
from pathlib import Path

import locales


class CatalogTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.res = Path(tmp.name)
        self.source = '<string name="title">%1$s: %2$d%%</string>'
        self.write_values('values', self.source + '<string name="brand" translatable="false">App</string><color name="red">#f00</color>')
        self.write_values('values-ru', '<string name="title">%2$d%%: %1$s</string>')
        (self.res / 'xml').mkdir()
        self.config = self.res / 'xml/locales_config.xml'
        self.config.write_text('<locale-config xmlns:android="http://schemas.android.com/apk/res/android"><locale android:name="en"/><locale android:name="ru"/><locale android:name="de"/></locale-config>')

    def write_values(self, folder, contents, file='labels.xml'):
        directory = self.res / folder
        directory.mkdir(exist_ok=True)
        (directory / file).write_text('<resources>' + contents + '</resources>')

    def finish_template(self, locale):
        path = locales.template(self.res, locale)
        path.write_text(path.read_text(encoding='utf-8').replace(locales.TEMPLATE_MARKER, ''), encoding='utf-8')
        return path

    def test_fill_in_template_and_no_overwrite(self):
        path = locales.template(self.res, 'de')
        nodes = list(ET.parse(path).getroot())
        self.assertEqual([(n.get('name'), n.text) for n in nodes], [('title', '%1$s: %2$d%%')])
        self.assertIn(locales.TEMPLATE_MARKER, path.read_text(encoding='utf-8'))
        self.assertEqual(locales.check(self.res), [
            'values-de/strings.xml: translation template marker remains; replace the English text and remove the comment',
        ])
        path.write_text(path.read_text(encoding='utf-8').replace(locales.TEMPLATE_MARKER, ''), encoding='utf-8')
        self.assertEqual(locales.check(self.res), [])
        path.write_text('work in progress')
        with self.assertRaisesRegex(FileExistsError, 'values-de already exists; refusing to overwrite'):
            locales.template(self.res, 'de')
        self.assertEqual(path.read_text(), 'work in progress')

    def test_nested_locale_files_are_not_silently_ignored(self):
        self.finish_template('de')
        for path in ('values/en', 'values/ru'):
            self.write_values(path, self.source)
        errors = locales.check(self.res)
        for path in ('values/en/labels.xml', 'values/ru/labels.xml'):
            self.assertTrue(any(path in e for e in errors), errors)

    def test_missing_declared_locale(self):
        self.assertEqual(locales.check(self.res), ['values-de: directory missing'])

    def test_registered_locale_without_strings(self):
        (self.res / 'values-de').mkdir()
        self.assertEqual(locales.check(self.res), ['values-de: no translatable strings'])

    def test_locale_directories_must_be_registered(self):
        self.finish_template('de')
        for name in ('values-fr', 'values-pt-rBR', 'values-b+zh+Hant-night'):
            self.write_values(name, self.source)
        for name in ('values-night', 'values-v31', 'values-car', 'values-mcc310', 'values-ru-land'):
            self.write_values(name, self.source)
        self.assertEqual(locales.check(self.res), [
            f'{name}: register {tag} in locales_config.xml' for name, tag in
            [('values-b+zh+Hant-night', 'zh-Hant'), ('values-fr', 'fr'), ('values-pt-rBR', 'pt-BR')]
        ])

    def test_english_override(self):
        self.finish_template('de')
        self.write_values('values-en', self.source)
        self.assertEqual(locales.check(self.res), ['values-en: keep default English resources in values/'])

    def test_bad_catalog(self):
        for value in ('%1$s', '%1$d: %2$s', '%1$s %1$s %2$s', ''):
            with self.subTest(value=value):
                self.write_values('values-de', f'<string name="extra">OK</string><string name="title">{value}</string>')
                errors = locales.check(self.res)
                self.assertIn('values-de: extra extra', errors)
                self.assertTrue(any('title' in e for e in errors))

    def test_repeated_indexed_argument_is_allowed(self):
        self.write_values('values-de', '<string name="title">%1$s — %1$s: %2$d%%</string>')
        self.assertEqual(locales.check(self.res), [])

    def test_missing_string_name_raises_value_error(self):
        self.write_values('values-de', '<string>Missing name</string>')
        with self.assertRaisesRegex(ValueError, r'<string> is missing a name attribute'):
            locales.check(self.res)

    def test_plural_item_without_quantity_raises_value_error(self):
        node = ET.fromstring('<plurals name="count"><item>one</item></plurals>')
        with self.assertRaisesRegex(ValueError, 'count: plural item is missing its quantity'):
            locales.forms(node)

    def test_duplicate_across_files(self):
        self.write_values('values-ru', self.source, 'more.xml')
        with self.assertRaisesRegex(ValueError, 'duplicate title'):
            locales.check(self.res)

    def test_plural_template_and_locale_specific_quantities(self):
        def forms(quantities):
            items = ''.join(f'<item quantity="{q}">{v}</item>' for q, v in quantities)
            return f'<plurals name="views">{items}</plurals>'

        self.write_values('values', forms([('one', 'one view'), ('other', '%d views')]), 'counts.xml')
        self.write_values('values-ru', forms([('other', '%d'), ('few', '%d')]), 'counts.xml')
        result = ET.parse(self.finish_template('de')).getroot()
        self.assertEqual(len(result.findall('plurals/item')), 2)
        self.assertEqual(locales.check(self.res), [])
        self.write_values('values-ru', forms([('few', '%s')]), 'counts.xml')
        errors = locales.check(self.res)
        self.assertTrue(any('other' in e for e in errors))
        self.assertTrue(any('few' in e for e in errors))

    def test_locale_folder(self):
        self.assertEqual(locales.folder('pt-BR'), 'values-pt-rBR')
        self.assertEqual(locales.folder('car'), 'values-b+car')
        self.assertEqual(locales.folder('zh-Hant'), 'values-b+zh+Hant')
        with self.assertRaises(ValueError):
            locales.template(self.res, '../elsewhere')

    def test_added_ui_only(self):
        diff = '\n'.join(['+++ b/App.kt', '@@ -4,1 +4,5 @@', '-Text("old")', '+Text(stringResource(R.string.label))', '+// Text("example")', '+Text(text = "New")', '+PrefItem.Group("Settings")', '+    contentDescription = "Play"'])
        errors = locales.ui_errors(diff)
        self.assertEqual([e.split(': ')[0] for e in errors], ['App.kt:6', 'App.kt:7', 'App.kt:8'])

    def test_literal_the_base_already_had_is_not_new_text(self):
        line = '+++ b/App.kt\n@@ -9,1 +9,1 @@\n+PrefItem.Choice("Hide controls after", list, list.indexOf(v).coerceAtLeast(0)) {}'
        self.assertEqual(locales.ui_errors(line, {'App.kt': {'"Hide controls after"'}}), [])
        errors = locales.ui_errors(line)
        self.assertEqual(errors, ['App.kt:9: use a string resource for this UI literal'])
        # only the known literal is excused; a new one on the same line still counts
        both = '+++ b/App.kt\n@@ -9,1 +9,1 @@\n+Text("Hide controls after"); Icon(i, "New")'
        self.assertEqual(locales.ui_errors(both, {'App.kt': {'"Hide controls after"'}}),
                         ['App.kt:9: use a string resource for this UI literal'])

    def test_direct_ui_arguments(self):
        for line in (
            'PrefItem.Group("Settings")', 'PrefItem.Toggle("New setting", "On", "Off", false) {}',
            'PrefItem.Choice("New choice", listOf("A"), 0) {}', 'PrefItem.Action(title = "Open")',
            'PrefItem.Custom("Custom", search) {}', 'PrefItem.Input("Name", value, summary) {}',
            'Text(modifier = Modifier.padding(4.dp), text = "Named literal")',
            'Icon(Icons.Outlined.Search, "Search filters")',
            'Icon(painterResource(R.drawable.play), "Play")',
            'save(text = "value"); Text("Real")',
            'foo("a"); Icon(i, "b")',
            r'foo("a \"quoted\" value"); Text("Real")',
        ):
            with self.subTest(line=line):
                self.assertEqual(len(locales.ui_errors('+++ b/App.kt\n@@ -0,0 +1 @@\n+' + line)), 1)

    def test_not_direct_ui_arguments(self):
        for line in (
            'Icon(getIcon(id, "fallback"), null)', 'Other(icon, "Search")',
            'Text(modifier = Modifier.testTag("tag"), text = label)',
            'Text(label); save(text = "value")', 'PrefItem.Custom(title, "search keywords")',
            'Icon(icon, stringResource(R.string.search)) // Text("Example")',
        ):
            with self.subTest(line=line):
                self.assertEqual(locales.ui_errors('+++ b/App.kt\n@@ -0,0 +1 @@\n+' + line), [])


class AddedUiErrorsTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)
        self.main = 'Android/StreamTube-Android/app/src/main'
        old = self.repo / self.main / 'java/Old.kt'
        old.parent.mkdir(parents=True)
        old.write_text('Text("Old")\n')
        self.git('init', '-q')
        self.git('add', '.')
        self.git('commit', '-qm', 'base')
        self.git('branch', '-M', 'base')
        self.git('checkout', '-qb', 'feature')
        (old.parent / 'Added.kt').write_text('Text("Added")\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'feature')
        self.git('checkout', '-q', 'base')
        old.write_text('Text(stringResource(R.string.old))\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'fix old literal on base')
        self.git('checkout', '-q', 'feature')

    def git(self, *args):
        subprocess.run(['git', '-c', 'user.name=Test', '-c', 'user.email=test@example.com', *args],
                       cwd=self.repo, check=True, capture_output=True)

    def test_line_changed_around_an_old_literal_is_not_new_text(self):
        old = self.repo / self.main / 'java/Old.kt'
        old.write_text('Text("Old", color = Red)\nPrefItem.Toggle("New", "On", "Off", false) {}\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'change around an old literal')
        with unittest.mock.patch.object(locales, 'ROOT', self.repo), \
                unittest.mock.patch.object(locales, 'MAIN', self.main):
            errors = locales.added_ui_errors('base')
        self.assertEqual(errors, [
            f'{self.main}/java/Added.kt:1: use a string resource for this UI literal',
            f'{self.main}/java/Old.kt:2: use a string resource for this UI literal',
        ])

    def test_stale_branch_ignores_literals_fixed_on_base(self):
        with unittest.mock.patch.object(locales, 'ROOT', self.repo), \
                unittest.mock.patch.object(locales, 'MAIN', self.main):
            errors = locales.added_ui_errors('base')
        self.assertEqual(errors, [
            f'{self.main}/java/Added.kt:1: use a string resource for this UI literal',
        ])
