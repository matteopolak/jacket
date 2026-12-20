#!/usr/bin/env python3
"""Run the unittest files of one folder: `python3 tools/discover_tests.py -s tools/ci -p 'test_pins.py' [-v]`.

This is `python3 -m unittest discover` started from `tools/`, so the tests import `toolkit`, `repo_output` and the
other folders' packages as the scripts do, and their own folder's modules by bare name. `tools/run_tests.py`
starts one of these per folder.
"""

import sys
import unittest

if __name__ == "__main__":
    unittest.main(module=None, argv=[sys.argv[0], "discover", *sys.argv[1:]])
