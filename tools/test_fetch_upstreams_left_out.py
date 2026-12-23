import unittest

import fetch_upstreams


class LeftOutTests(unittest.TestCase):
    def test_a_listed_file_is_not_pinned_and_its_neighbours_are(self):
        for repository, left_out in fetch_upstreams.LEFT_OUT_FILES.items():
            paths = [*left_out, 'main.jai', 'docs/' + left_out[0]]
            self.assertEqual(fetch_upstreams.select_paths(repository, paths), sorted(['main.jai', 'docs/' + left_out[0]]))

    def test_the_same_name_in_another_repository_is_pinned(self):
        self.assertEqual(fetch_upstreams.select_paths('someone/else', ['tags']), ['tags'])

    def test_the_official_api_listings_are_listed(self):
        self.assertIn('jai_modules_api.txt', fetch_upstreams.LEFT_OUT_FILES['jai-toolbox/jaidoc'])
        self.assertIn('jai_core_api.txt', fetch_upstreams.LEFT_OUT_FILES['jai-toolbox/jaidoc'])
        self.assertIn('tags', fetch_upstreams.LEFT_OUT_FILES['cbouwense/dwarfs-clone'])


if __name__ == '__main__':
    unittest.main()
