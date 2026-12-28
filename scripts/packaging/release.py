"""发布计划和草稿核验。正式版须使用 main 的已签名安装包。"""

import argparse
import json
import os
import re
import subprocess
import tomllib
from pathlib import Path

from desktop_check import ROOT, digest, require, write_checksums


def read_json(name):
    return json.loads((ROOT / name).read_text(encoding="utf-8"))


def version_from_manifests():
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    require(re.fullmatch(r"\d+\.\d+\.\d+(?:-[a-zA-Z0-9]+(?:[.-][a-zA-Z0-9]+)*)?", version), "版本格式无效")
    for name in ("package.json", "apps/desktop/package.json", "packages/bindings/package.json",
                 "apps/desktop/src-tauri/tauri.conf.json"):
        require(read_json(name)["version"] == version, f"版本不一致：{name}")
    return version


def plan(*, event, ref, requested, version, on_main, windows_pfx, azure, apple):
    if event == "workflow_dispatch":
        require(ref == "refs/heads/main" and on_main, "手动发布和签名演练仅允许在 main 上运行")
        tag = requested
    else:
        require(event == "push" and ref.startswith("refs/tags/v"), "只能通过版本标签触发发布")
        tag = ref.removeprefix("refs/tags/")
    require(not tag or tag == f"v{version}", "标签与发布清单版本不一致")
    if tag and "-" in version:
        return tag, "none"

    require(on_main, "正式版的标签必须指向 main 当前提交")
    require(apple, "缺少 Apple Developer ID 签名或公证配置，已停止发布")
    require(azure or windows_pfx, "缺少 Windows 代码签名配置，已停止发布")
    return tag, "azure" if azure else "pfx"


def git_sha(ref):
    return subprocess.check_output(["git", "rev-parse", "--verify", f"{ref}^{{commit}}"], text=True).strip()


def prepare(env):
    sha = git_sha("HEAD")
    tag, mode = plan(
        event=env["GITHUB_EVENT_NAME"], ref=env["GITHUB_REF"], requested=env.get("REQUESTED_TAG", ""),
        version=version_from_manifests(), on_main=sha == git_sha("refs/remotes/origin/main"),
        windows_pfx=env.get("WINDOWS_PFX_READY") == "true", azure=env.get("AZURE_READY") == "true",
        apple=env.get("APPLE_READY") == "true",
    )
    if tag:
        require(git_sha(f"refs/tags/{tag}") == sha, "标签与当前工作流提交不一致")
    with Path(env["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as out:
        print(f"tag={tag}\nsigning={mode}\nsha={sha}", file=out)
    print(f"提交 {sha}，签名模式 {mode}，目标 {tag or '仅签名验收，不发布'}")


def verify_draft(draft, folder, tag):
    require(draft["draft"] and draft["tag_name"] == tag and draft["prerelease"] == ("-" in tag),
            "远端草稿的版本或发布类型不匹配")
    assets = draft["assets"]
    require(len(assets) == 3 and {a["name"] for a in assets} == {p.name for p in folder.iterdir()},
            "草稿中的安装包与校验清单不完整或有重复")
    for asset in assets:
        path = folder / asset["name"]
        require(asset["state"] == "uploaded" and asset["size"] == path.stat().st_size
                and asset.get("digest") == "sha256:" + digest(path), f"附件校验失败：{path.name}")


def gh_json(*args):
    return json.loads(subprocess.check_output(["gh", *args], text=True))


def verify_remote_ref(tag, sha):
    # 发布前再次检查远端附注标签和轻量标签，防止构建期间版本指向变化。
    endpoint = "repos/{owner}/{repo}"
    target = gh_json("api", f"{endpoint}/git/ref/tags/{tag}")["object"]
    if target["type"] == "tag":
        target = gh_json("api", f"{endpoint}/git/tags/{target['sha']}")["object"]
    require(target["type"] == "commit" and target["sha"] == sha, "发布标签已变化")
    if "-" not in tag:
        require(gh_json("api", f"{endpoint}/git/ref/heads/main")["object"]["sha"] == sha,
                "main 已变化，停止正式发布")


def publish(folder, env):
    version = version_from_manifests()
    tag = env["RELEASE_TAG"]
    require(tag == f"v{version}" and git_sha("HEAD") == env["RELEASE_SHA"], "发布提交或标签不匹配")
    prerelease = "-" in version
    require(prerelease or env["SIGNING_MODE"] in ("azure", "pfx"), "禁止使用未签名候选包发布正式版")
    write_checksums(folder, version)
    verify_remote_ref(tag, env["RELEASE_SHA"])
    notes = (
        "提供 Windows x64 和 Apple 芯片 Mac 安装包。升级前请先备份题库。\n\n"
        "1.9.1 用户请下载对应平台的安装包升级。2.0 预览版用户可在「系统设置 → 外观」手动检查更新。"
        "首次从 1.9.1 启动时将创建数据库备份。"
    )
    if prerelease:
        notes = "预览版本，安装包未做正式代码签名和 Apple 公证。\n\n" + notes
    files = [str(p) for p in sorted(folder.iterdir())]
    subprocess.run(["gh", "release", "create", tag, "--draft", "--verify-tag", "--title", f"QuestPilot {tag}",
                    "--generate-notes", "--notes", notes, f"--prerelease={str(prerelease).lower()}", *files], check=True)
    release_id = gh_json("release", "view", tag, "--json", "databaseId")["databaseId"]
    endpoint = "repos/{owner}/{repo}/releases/" + str(release_id)
    verify_draft(gh_json("api", endpoint), folder, tag)
    verify_remote_ref(tag, env["RELEASE_SHA"])
    # 精确发布刚核对过的草稿；中途失败时保留草稿供排查，绝不自动覆盖已有版本。
    published = gh_json("api", "--method", "PATCH", endpoint, "-F", "draft=false",
                        "-f", f"make_latest={str(not prerelease).lower()}")
    require(not published["draft"] and published["prerelease"] == prerelease, "发布状态异常")
    print(published["html_url"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("operation", choices=["plan", "publish"])
    args = parser.parse_args()
    if args.operation == "plan":
        prepare(os.environ)
    else:
        publish(ROOT / "artifacts", os.environ)
