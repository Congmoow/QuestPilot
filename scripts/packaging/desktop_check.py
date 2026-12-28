"""核对本地构建和发布附件，并且仅在 GitHub 托管的全新桌面上执行安装验收。"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import plistlib
import sqlite3
import subprocess
import sys
import tempfile
from contextlib import closing
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUNDLE_ID = "com.questpilot.desktop"
SUFFIX = {"win32": "x64-setup.exe", "darwin": "aarch64.dmg"}
PREVIOUS = {
    "QuestPilot_1.9.1_x64-setup.exe": "babf4c932a6267974a3c41a2613bceb914e7b0bfaa170020683b13fd24e32128",
    "QuestPilot_1.9.1_aarch64.dmg": "6b0b1fe18dde68c4bc38231169de0c7de89e4cee10bc5b02c40a7944fd961f4b",
    "QuestPilot_2.0.0-beta.4_x64-setup.exe": "012de4e04211788f970f58ba2cab5d851415c5a2f089b2ab43dbd4250ffce636",
}


def require(condition: bool, message: str):
    if not condition:
        raise RuntimeError(message)


def require_hosted_runner(env):
    require(
        env.get("GITHUB_ACTIONS") == "true" and env.get("RUNNER_ENVIRONMENT") == "github-hosted",
        "安装验收仅允许在 GitHub 托管的临时系统上运行",
    )


def digest(path: Path) -> str:
    result = hashlib.sha256()
    with path.open("rb") as src:
        for chunk in iter(lambda: src.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def verify_previous(path: Path):
    require(path.name in PREVIOUS and digest(path) == PREVIOUS[path.name], "历史安装包 SHA-256 不符")


def write_checksums(folder: Path, version: str):
    names = {f"QuestPilot_{version}_{suffix}" for suffix in SUFFIX.values()}
    actual = {p.name for p in folder.iterdir() if p.name != "SHA256SUMS.txt"}
    require(actual == names, f"发布目录必须包含两个同版本安装包，实际为 {sorted(actual)}")
    lines = []
    for name in sorted(names):
        path = folder / name
        require(path.is_file() and not path.is_symlink() and path.stat().st_size > 0, f"无效安装包 {name}")
        lines.append(f"{digest(path)} *{name}\n")
    (folder / "SHA256SUMS.txt").write_bytes("".join(lines).encode("utf-8"))


def seed_legacy(path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.touch(exist_ok=False)
    with closing(sqlite3.connect(path)) as db:
        db.executescript((ROOT / "crates/qp-store/tests/fixtures/v1_9_1.sql").read_text(encoding="utf-8"))


def read_db(path: Path):
    # 只读打开，避免路径错误时静默创建空库。
    return closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True))


def check_legacy(path: Path):
    with read_db(path) as db:
        require(db.execute("PRAGMA quick_check").fetchone() == ("ok",), "旧库完整性异常")
        require(db.execute("SELECT name FROM question_banks WHERE id=10").fetchone() == ("升级验收题库",), "旧题库不符")
        require(db.execute("SELECT answer FROM questions WHERE id=101").fetchone() == ("42",), "旧题目不符")
        require(db.execute("SELECT wrong FROM practice_records WHERE id=20").fetchone() == (1,), "旧练习记录不符")


def check_current(path: Path, migrated: bool):
    with read_db(path) as db:
        require(db.execute("PRAGMA quick_check").fetchone() == ("ok",), "升级后数据库完整性异常")
        require(not db.execute("PRAGMA foreign_key_check").fetchall(), "升级后出现外键冲突")
        require(db.execute("SELECT count(*) FROM _sqlx_migrations WHERE success=1").fetchone()[0] >= 5, "未完成建表")
        require(not db.execute("SELECT name FROM sqlite_master WHERE name GLOB '_v1_*'").fetchall(), "存在未完成的升级")
        if not migrated:
            require(db.execute("SELECT count(*) FROM banks").fetchone() == (0,), "新装时出现意外题库")
            return
        expected = [
            ("SELECT name FROM banks WHERE id=10", "升级验收题库"),
            ("SELECT stem_md FROM questions WHERE id=101 AND bank_id=10", "六乘七等于多少？"),
            ("SELECT wrong FROM practice_sessions WHERE id=20", 1),
            ("SELECT in_wrong_book FROM review_states WHERE question_id=101", 1),
            ("SELECT count(*) FROM attempts WHERE question_id=101", 1),
            ("SELECT title FROM chat_threads WHERE id=30", "升级验收对话"),
            ("SELECT count(*) FROM operation_logs WHERE action='数据库升级'", 1),
        ]
        for sql, value in expected:
            require(db.execute(sql).fetchall() == [(value,)], f"数据验收失败，检查 {sql}")
    backups = list((path.parent / "backups").glob("pre-v2-*.db"))
    require(len(backups) == 1, f"应只生成一次升级前备份，实际为 {len(backups)}")
    check_legacy(backups[0])


def run(*args, timeout=150):
    subprocess.run([str(arg) for arg in args], check=True, timeout=timeout)


def previous_package(work: Path, version: str) -> Path:
    name = f"QuestPilot_{version}_{SUFFIX[sys.platform]}"
    require(name in PREVIOUS, "未登记的历史安装包")
    dest = work / name
    url = f"https://github.com/Congmoow/QuestPilot/releases/download/v{version}/{name}"
    run("curl", "--fail", "--silent", "--show-error", "--location", "--proto", "=https",
        "--retry", "3", "--output", dest, url)
    verify_previous(dest)
    return dest


def install_windows(package: Path, work: Path, version: str, upgrade: bool, signed: bool) -> Path:
    app_dir = work / "QuestPilot"
    # NSIS 的 /D 参数必须放在最后。升级保留首次安装的目录和同一用户的数据。
    if upgrade:
        run(package, "/S", "/UPDATE")
    else:
        run(package, "/S", f"/D={app_dir}")
    binary = app_dir / "questpilot-tauri.exe"
    require(binary.is_file(), "找不到已安装的 QuestPilot 主程序")
    run("pwsh", "-NoProfile", "-NonInteractive", "-File", ROOT / "scripts/packaging/windows_check.ps1",
        "-Program", binary, "-Version", version, "-Signature", str(signed))
    return binary


def install_mac(package: Path, work: Path, version: str, upgrade: bool, signed: bool) -> Path:
    require(platform.machine() == "arm64", "需要 Apple 芯片执行器")
    mount = work / "image"
    mount.mkdir(exist_ok=True)
    output = work / "QuestPilot.app"
    run("hdiutil", "verify", package)
    run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, package)
    try:
        if upgrade:
            # 在临时工作目录保留旧副本，模拟 Finder 替换应用包，不混用两个版本的文件。
            output.rename(work / "Previous.app")
        run("ditto", mount / "QuestPilot.app", output)
    finally:
        run("hdiutil", "detach", mount)
    info = plistlib.loads((output / "Contents/Info.plist").read_bytes())
    require(info["CFBundleIdentifier"] == BUNDLE_ID, "Bundle ID 不匹配")
    require(info["CFBundleShortVersionString"] == version, f"应用版本不符：{info['CFBundleShortVersionString']}")
    binary = output / "Contents/MacOS" / info["CFBundleExecutable"]
    run("lipo", binary, "-verify_arch", "arm64")
    if version != "1.9.1":
        run("codesign", "--verify", "--deep", "--strict", output)
    if signed:
        run("xcrun", "stapler", "validate", output)
        run("spctl", "--assess", "--type", "execute", "--verbose=2", output)
    return binary


def launch_and_close(binary: Path):
    # 只操作本次启动的进程。必须实际看到主窗口，并能正常退出。
    process = subprocess.Popen([str(binary)], cwd=binary.parent)
    try:
        if sys.platform == "win32":
            run("pwsh", "-NoProfile", "-NonInteractive", "-File",
                ROOT / "scripts/packaging/windows_check.ps1", "-ProcessId", process.pid)
        else:
            run("swift", ROOT / "scripts/packaging/window.swift", process.pid)
        require(process.wait(timeout=30) == 0, "桌面程序异常退出")
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=15)


def exercise(folder: Path, version: str, previous: str, signed: bool):
    require_hosted_runner(os.environ)
    require(sys.platform in SUFFIX, "不支持的验收平台")
    windows = sys.platform == "win32"
    base = Path(os.environ["APPDATA"]) if windows else Path.home() / "Library/Application Support"
    data = base / BUNDLE_ID
    require(not data.exists(), "验收需要全新的用户目录，拒绝接触已有应用数据")
    path = data / "questpilot.db"
    work = Path(tempfile.mkdtemp(prefix="questpilot-check-", dir=os.environ["RUNNER_TEMP"]))
    install = install_windows if windows else install_mac
    package = folder / f"QuestPilot_{version}_{SUFFIX[sys.platform]}"
    require(package.is_file(), f"找不到本平台验收安装包 {package.name}")
    upgrading = previous != "clean"

    if upgrading:
        prior = previous_package(work, previous)
        seed_legacy(path)
        old = install(prior, work, previous, False, False)
        launch_and_close(old)
        if previous == "1.9.1":
            check_legacy(path)
        else:
            check_current(path, migrated=True)
        print(f"{previous} 已安装并打开，历史数据可读", flush=True)

    app = install(package, work, version, upgrading, signed)
    for attempt in (1, 2):
        launch_and_close(app)
        check_current(path, migrated=upgrading)
        print(f"{previous} -> {version} 第 {attempt} 次启动、主窗口、退出与数据校验通过", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("operation", choices=["install", "checksums"])
    parser.add_argument("--folder", type=Path, required=True)
    parser.add_argument("--previous", choices=["clean", "1.9.1", "2.0.0-beta.4"], default="clean")
    parser.add_argument("--signed", action="store_true")
    args = parser.parse_args()
    current = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))["version"]
    if args.operation == "checksums":
        write_checksums(args.folder, current)
    else:
        exercise(args.folder, current, args.previous, args.signed)
