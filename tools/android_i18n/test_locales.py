import tempfile
import unittest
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

    def test_fill_in_template_and_no_overwrite(self):
        path = locales.template(self.res, 'de')
        nodes = list(ET.parse(path).getroot())
        self.assertEqual([(n.get('name'), n.text) for n in nodes], [('title', '%1$s: %2$d%%')])
        self.assertEqual(locales.check(self.res), [])
        path.write_text('work in progress')
        with self.assertRaises(FileExistsError):
            locales.template(self.res, 'de')
        self.assertEqual(path.read_text(), 'work in progress')

    def test_missing_declared_locale(self):
        self.assertIn('values-de: missing title', locales.check(self.res))

    def test_bad_catalog(self):
        for value in ('%1$s', '%1$d: %2$s', '%1$s %1$s %2$d', ''):
            with self.subTest(value=value):
                self.write_values('values-de', f'<string name="extra">OK</string><string name="title">{value}</string>')
                errors = locales.check(self.res)
                self.assertIn('values-de: extra extra', errors)
                self.assertTrue(any('title' in e for e in errors))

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
        result = ET.parse(locales.template(self.res, 'de')).getroot()
        self.assertEqual(len(result.findall('plurals/item')), 2)
        self.assertEqual(locales.check(self.res), [])
        self.write_values('values-ru', forms([('few', '%s')]), 'counts.xml')
        errors = locales.check(self.res)
        self.assertTrue(any('other' in e for e in errors))
        self.assertTrue(any('few' in e for e in errors))

    def test_locale_folder(self):
        self.assertEqual(locales.folder('pt-BR'), 'values-pt-rBR')
        self.assertEqual(locales.folder('zh-Hant'), 'values-b+zh+Hant')
        with self.assertRaises(ValueError):
            locales.template(self.res, '../elsewhere')

    def test_added_ui_only(self):
        diff = '\n'.join(['+++ b/App.kt', '@@ -4,1 +4,5 @@', '-Text("old")', '+Text(stringResource(R.string.label))', '+// Text("example")', '+Text(text = "New")', '+PrefItem.Group("Settings")', '+    contentDescription = "Play"'])
        errors = locales.ui_errors(diff)
        self.assertEqual([e.split(': ')[0] for e in errors], ['App.kt:6', 'App.kt:7', 'App.kt:8'])
