"""LP6-18: the language product's real release build and its check --record.

Runs test_language_package.py's RealBuildRecordTests with C600_PACKAGE_REAL_BUILD=1. A release build of the product
is over the fast tier's per-check budget, so tools/ci/run_headless.py records its time and the full tier runs it.
"""
import os
import sys
import unittest
from pathlib import Path

os.environ["C600_PACKAGE_REAL_BUILD"] = "1"
sys.path.insert(0, str(Path(__file__).resolve().parent))

from test_language_package import RealBuildRecordTests  # noqa: E402

__all__ = ["RealBuildRecordTests"]

if __name__ == "__main__":
    unittest.main()
