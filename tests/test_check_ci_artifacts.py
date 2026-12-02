import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path


CHECKER = Path(__file__).resolve().parents[1] / "scripts/check-ci-artifacts.py"


class CheckCIArtifactsTests(unittest.TestCase):
    def run_checker(self, workflow):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ci.yml"
            path.write_text(textwrap.dedent(workflow), encoding="utf-8")
            return subprocess.run(
                [sys.executable, str(CHECKER), str(path)], capture_output=True, text=True
            )

    def test_symbol_path_in_later_steps_and_jobs_is_allowed(self):
        result = self.run_checker("""
            jobs:
              build:
                steps:
                  - name: Upload DMG
                    uses: actions/upload-artifact@v4
                    with:
                      path: dist/*.dmg
                  - name: Verify symbols
                    run: ls dist/symbols
                  - uses: actions/upload-artifact@v4
                    with:
                      path: dist/*.dmg
                  - run: ls dist/symbols
                  - uses: actions/upload-artifact@v4
                    with:
                      path: dist/*.dmg
              verify:
                steps:
                  - run: ls dist/symbols
        """)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_symbol_upload_remains_forbidden_after_eight_lines(self):
        padding = "\n".join(f"          ARTIFACT_SETTING_{index}: value" for index in range(10))
        result = self.run_checker(
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            "      - uses: actions/upload-artifact@v4\n"
            "        env:\n"
            f"{padding}\n"
            "        with:\n"
            "          path: dist/symbols\n"
        )
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn("dist/symbols", result.stderr)

    def test_symbol_upload_is_forbidden_if_uses_follows_path(self):
        result = self.run_checker("""
            jobs:
              build:
                steps:
                  - name: Upload archives
                    with:
                      path: dist/App.dSYM
                    uses: 'actions/upload-artifact@v4'
        """)
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn(".dSYM", result.stderr)

    def test_private_bridge_build_and_full_dist_are_rejected(self):
        for path in ("dist/bridge-build/release", "dist", "'dist/**'", "|\n                                ./dist/*"):
            with self.subTest(path=path):
                result = self.run_checker(f"""
                    jobs:
                      build:
                        steps:
                          - uses: actions/upload-artifact@v4
                            with:
                              path: {path}
                """)
                self.assertEqual(result.returncode, 1, result.stdout)
