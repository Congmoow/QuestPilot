"""发布资格与附件一致性，不向 GitHub 写入数据。"""

import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "packaging"))

import release


class ReleaseTests(unittest.TestCase):
    def plan(self, **options):
        parameters = dict(event="push", ref="refs/tags/v2.0.0", requested="", version="2.0.0",
                          on_main=True, windows_pfx=False, azure=True, apple=True)
        return release.plan(**(parameters | options))

    def test_stable_requires_main_and_defaults_to_both_signers(self):
        for invalid in [
            {"on_main": False}, {"apple": False}, {"azure": False},
            {"ref": "refs/heads/main"}, {"version": "2.0.0-rc.1"},
            {"event": "workflow_dispatch", "ref": "refs/heads/feature"},
            {"event": "workflow_dispatch", "ref": "refs/heads/main", "requested": "v2.0.0\nmode=none"},
        ]:
            with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                self.plan(**invalid)
        self.assertEqual(self.plan(), ("v2.0.0", "azure"))
        self.assertEqual(self.plan(azure=False, windows_pfx=True), ("v2.0.0", "pfx"))

    def test_explicit_unsigned_version_still_requires_main_and_an_exact_match(self):
        selected = dict(unsigned_stable_tag="v2.0.0", apple=False, azure=False)
        self.assertEqual(self.plan(**selected), ("v2.0.0", "none"))
        self.assertEqual(self.plan(event="workflow_dispatch", ref="refs/heads/main", **selected), ("", "none"))
        for invalid in [
            {"on_main": False}, {"ref": "refs/tags/v2.0.1"},
            {"version": "2.0.1", "ref": "refs/tags/v2.0.1"},
            {"unsigned_stable_tag": "v2.*"},
        ]:
            with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                self.plan(**(selected | invalid))

    def test_dry_run_signs_but_does_not_publish_and_preview_stays_a_preview(self):
        self.assertEqual(self.plan(event="workflow_dispatch", ref="refs/heads/main"), ("", "azure"))
        self.assertEqual(self.plan(ref="refs/tags/v2.0.0-rc.1", version="2.0.0-rc.1", on_main=False,
                                   apple=False, azure=False), ("v2.0.0-rc.1", "none"))

    def test_manifests_must_match(self):
        self.assertEqual(release.version_from_manifests(), json.loads((ROOT / "package.json").read_text(encoding="utf-8"))["version"])
        original = release.read_json
        with patch.object(release, "read_json", side_effect=lambda name: {"version": "9.9.9"} if name == "apps/desktop/package.json" else original(name)):
            with self.assertRaises(RuntimeError):
                release.version_from_manifests()

    def test_draft_must_contain_the_exact_verified_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for name in ["QuestPilot_2.0.0_x64-setup.exe", "QuestPilot_2.0.0_aarch64.dmg"]:
                (folder / name).write_bytes(name.encode())
            release.write_checksums(folder, "2.0.0")
            draft = dict(tag_name="v2.0.0", draft=True, prerelease=False, assets=[
                dict(name=p.name, size=p.stat().st_size, state="uploaded", digest="sha256:" + release.digest(p))
                for p in folder.iterdir()
            ])
            release.verify_draft(draft, folder, "v2.0.0")
            for invalid in [
                {"prerelease": True}, {"draft": False}, {"tag_name": "v1.9.1"},
                {"assets": draft["assets"][:-1]}, {"assets": draft["assets"] + draft["assets"][:1]},
            ]:
                with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                    release.verify_draft(draft | invalid, folder, "v2.0.0")
            draft["assets"][0]["digest"] = "sha256:" + "0" * 64
            with self.assertRaises(RuntimeError):
                release.verify_draft(draft, folder, "v2.0.0")

    def test_unauthorized_unsigned_or_tampered_stable_release_never_reaches_publication(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(release, "version_from_manifests", return_value="2.0.0"), \
             patch.object(release, "git_sha", return_value="a" * 40), \
             patch.object(release, "verify_remote_ref"), \
             patch.object(release.subprocess, "run") as create, \
             patch.object(release, "gh_json") as api:
            folder = Path(tmp)
            for name in ["QuestPilot_2.0.0_x64-setup.exe", "QuestPilot_2.0.0_aarch64.dmg"]:
                (folder / name).write_bytes(b"candidate")
            env = {"RELEASE_TAG": "v2.0.0", "RELEASE_SHA": "a" * 40, "SIGNING_MODE": "none"}
            with self.assertRaisesRegex(RuntimeError, "未签名"):
                release.publish(folder, env)
            create.assert_not_called()
            api.assert_not_called()

            with self.assertRaisesRegex(RuntimeError, "未签名"):
                release.publish(folder, env | {"UNSIGNED_STABLE_TAG": "v2.0.1"})
            create.assert_not_called()

            env["SIGNING_MODE"] = "azure"
            api.side_effect = [{"databaseId": 123}, dict(
                draft=True, tag_name="v2.0.0", prerelease=False, assets=[],
            )]
            with self.assertRaisesRegex(RuntimeError, "附件|安装包"):
                release.publish(folder, env)
            self.assertIn("--draft", create.call_args.args[0])
            self.assertFalse(any("PATCH" in call.args for call in api.call_args_list))

    def test_changed_tag_or_main_stops_publication(self):
        tag = dict(object={"type": "tag", "sha": "tag-id"})
        correct = dict(object={"type": "commit", "sha": "a" * 40})
        moved = dict(object={"type": "commit", "sha": "b" * 40})
        with patch.object(release, "gh_json", side_effect=[tag, correct, correct]):
            release.verify_remote_ref("v2.0.0", "a" * 40)
        for calls in [[moved], [tag, moved], [correct, moved]]:
            with self.subTest(calls=calls), patch.object(release, "gh_json", side_effect=calls):
                with self.assertRaises(RuntimeError):
                    release.verify_remote_ref("v2.0.0", "a" * 40)

    def test_manual_rehearsal_has_no_publish_target(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(release, "git_sha", return_value="c" * 40):
            output = Path(tmp) / "plan.txt"
            env = dict(GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF="refs/heads/main",
                       GITHUB_OUTPUT=str(output), AZURE_READY="true")
            with self.assertRaisesRegex(RuntimeError, "Apple"):
                release.prepare(env)
            self.assertFalse(output.exists())
            with redirect_stdout(io.StringIO()):
                release.prepare(env | {"APPLE_READY": "true"})
            self.assertEqual(output.read_text(encoding="utf-8").splitlines(), [
                "tag=", "signing=azure", "sha=" + "c" * 40,
            ])

    def test_validated_release_publishes_only_the_matching_draft_id(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(release, "version_from_manifests", return_value="2.0.0"), \
             patch.object(release, "git_sha", return_value="a" * 40), \
             patch.object(release, "verify_remote_ref") as verify_ref, \
             patch.object(release.subprocess, "run") as create, \
             patch.object(release, "gh_json") as api:
            folder = Path(tmp)
            for name in ["QuestPilot_2.0.0_x64-setup.exe", "QuestPilot_2.0.0_aarch64.dmg"]:
                (folder / name).write_bytes(b"test-only signed package")
            release.write_checksums(folder, "2.0.0")
            assets = [dict(name=p.name, size=p.stat().st_size, state="uploaded",
                           digest="sha256:" + release.digest(p)) for p in folder.iterdir()]
            api.side_effect = [
                {"databaseId": 456},
                dict(tag_name="v2.0.0", draft=True, prerelease=False, assets=assets),
                dict(draft=False, prerelease=False, html_url="https://example.test/release"),
            ]
            with redirect_stdout(io.StringIO()):
                release.publish(folder, dict(RELEASE_TAG="v2.0.0", RELEASE_SHA="a" * 40, SIGNING_MODE="pfx"))
            self.assertEqual(verify_ref.call_count, 2)
            self.assertIn("--verify-tag", create.call_args.args[0])
            self.assertIn("repos/{owner}/{repo}/releases/456", api.call_args.args)
            self.assertIn("draft=false", api.call_args.args)
            self.assertIn("make_latest=true", api.call_args.args)

    def test_unsigned_release_is_stable_but_discloses_signing_and_validates_attachments(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(release, "version_from_manifests", return_value="2.0.0"), \
             patch.object(release, "git_sha", return_value="b" * 40), \
             patch.object(release, "verify_remote_ref"), \
             patch.object(release.subprocess, "run") as create, \
             patch.object(release, "gh_json") as api:
            folder = Path(tmp)
            for name in ["QuestPilot_2.0.0_x64-setup.exe", "QuestPilot_2.0.0_aarch64.dmg"]:
                (folder / name).write_bytes(b"unsigned candidate")
            env = dict(RELEASE_TAG="v2.0.0", UNSIGNED_STABLE_TAG="v2.0.0",
                       RELEASE_SHA="b" * 40, SIGNING_MODE="none")
            api.side_effect = [{"databaseId": 7}, dict(
                draft=True, tag_name="v2.0.0", prerelease=False, assets=[],
            )]
            with self.assertRaisesRegex(RuntimeError, "安装包"):
                release.publish(folder, env)
            command = create.call_args.args[0]
            notes = command[command.index("--notes") + 1]
            self.assertIn("--prerelease=false", command)
            self.assertIn("--verify-tag", command)
            self.assertIn("未签名", notes)
            self.assertIn("未公证", notes)
            self.assertIn("SHA256SUMS.txt", notes)
            self.assertNotIn("预览版本，", notes)
            self.assertFalse(any("PATCH" in call.args for call in api.call_args_list))


if __name__ == "__main__":
    unittest.main()
