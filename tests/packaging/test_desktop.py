"""双平台发布校验的离线回归。所有数据库、下载件和签名配置均为样本。"""

import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "packaging"))

import desktop_check as checks


class DesktopChecks(unittest.TestCase):
    def test_fixture_and_backup_checks_detect_an_empty_bank(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "questpilot.db"
            checks.seed_legacy(path)
            checks.check_legacy(path)
            with self.assertRaises(FileExistsError):
                checks.seed_legacy(path)
            with sqlite3.connect(path) as db:
                db.execute("DELETE FROM questions")
            db.close()
            with self.assertRaisesRegex(RuntimeError, "题目"):
                checks.check_legacy(path)

    def test_install_is_not_available_on_a_developer_machine(self):
        with self.assertRaisesRegex(RuntimeError, "托管"):
            checks.require_hosted_runner({"GITHUB_ACTIONS": "true"})
        with self.assertRaisesRegex(RuntimeError, "托管"):
            checks.require_hosted_runner({"RUNNER_ENVIRONMENT": "self-hosted"})
        checks.require_hosted_runner({"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted"})

    def test_old_packages_are_pinned_to_a_known_hash(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake = Path(tmp) / "QuestPilot_1.9.1_aarch64.dmg"
            fake.write_bytes(b"unexpected contents")
            with self.assertRaisesRegex(RuntimeError, "SHA-256"):
                checks.verify_previous(fake)

    def test_artifacts_must_match_both_architecture_and_version(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            win = folder / "QuestPilot_2.0.0_x64-setup.exe"
            mac = folder / "QuestPilot_2.0.0_aarch64.dmg"
            win.write_bytes(b"Windows test")
            with self.assertRaises(RuntimeError):
                checks.write_checksums(folder, "2.0.0")
            mac.write_bytes(b"macOS test")
            checks.write_checksums(folder, "2.0.0")
            lines = (folder / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines()
            self.assertEqual({line[66:] for line in lines}, {win.name, mac.name})
            with self.assertRaises(RuntimeError):
                checks.write_checksums(folder, "2.0.0-rc.1")
            (folder / "extra.exe").touch()
            with self.assertRaises(RuntimeError):
                checks.write_checksums(folder, "2.0.0")


if __name__ == "__main__":
    unittest.main()
