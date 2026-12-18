"""Issue #4. Never reuse an untrusted build or publish a partial release."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from release import trusted, verify


class Release(unittest.TestCase):
    def test_only_the_successful_main_push_for_this_commit(self):
        repo, sha = "example/project", "a" * 40
        run = dict(event="push", head_branch="main", head_sha=sha,
                   head_repository={"full_name": repo}, status="completed", conclusion="success")
        self.assertTrue(trusted(run, repo, sha))
        for change in (
            dict(event="pull_request"), dict(head_branch="other"), dict(head_sha="b" * 40),
            dict(head_repository={"full_name": "another/project"}),
            dict(status="in_progress"), dict(conclusion="failure"),
        ):
            with self.subTest(change=change):
                self.assertFalse(trusted(run | change, repo, sha))

    def test_release_requires_every_platform_and_its_own_checksum(self):
        # A missing target left a new installation with no download in v0.4.17.
        with TemporaryDirectory() as tmp:
            dist = Path(tmp)
            tag = "v1.2.3-rc1"
            for suffix in ("x86_64-apple-darwin.tar.gz", "aarch64-apple-darwin.tar.gz",
                           "x86_64-unknown-linux-gnu.tar.gz", "x86_64-pc-windows-msvc.zip",
                           "aarch64-unknown-linux-gnu.tar.gz"):
                archive = dist / f"spandeck-{tag}-{suffix}"
                archive.write_bytes(b"abc")
                checksum = dist / (archive.name + ".sha256")
                checksum.write_text(
                    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                    f"  {archive.name}\n"
                )
            verify(dist, tag)
            with self.assertRaises(SystemExit):
                verify(dist, "v1.2.3")
            archive.write_bytes(b"changed")
            with self.assertRaisesRegex(SystemExit, "Invalid checksum"):
                verify(dist, tag)
            archive.unlink()
            with self.assertRaisesRegex(SystemExit, "Missing"):
                verify(dist, tag)


if __name__ == "__main__":
    unittest.main()
