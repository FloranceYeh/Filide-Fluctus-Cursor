#!/usr/bin/env python3
"""Subset FilideFontSC-Regular.ttf down to only characters used in cursor-gui."""
from __future__ import annotations

import pathlib
import sys
import zipfile

from fontTools import subset

ROOT = pathlib.Path(__file__).resolve().parent.parent
GUI_SRC = ROOT / "crates" / "cursor-gui" / "src"
OUT_TTF = ROOT / "assets" / "fonts" / "FilideFontSC-GuiSubset.ttf"

EXTRA_CHARS = (
    "".join(chr(c) for c in range(0x20, 0x7F))
    + "×—–·•…、。，．！？：；（）【】「」『』《》“”‘’~±"
    + "恢复默认设置已恢复默认设置最小化关闭动态光标控制台外观与光标包惯性按键反馈寻针性能"
    + "浅色深色模式路径隐藏原生仅显示覆盖层系统界面备用在开始菜单任务栏输入法候选框自动切回静态"
    + "热点锚定甩动固定尾部随移动速度产生阻尼滞后强度响应最大拖拽位移"
    + "左键中键右键动效无收缩主动效次动效回弹势能"
    + "晃动寻找指针快速往返鼠标时临时放大倍率刷新率上限静止休眠延迟"
    + "全屏游戏视频避让管理员窗口高权限上方"
    + "已就绪自动保存并触发热重载保存失败"
)


def collect_text() -> str:
    chars = set(EXTRA_CHARS)
    for rs in GUI_SRC.rglob("*.rs"):
        for ch in rs.read_text(encoding="utf-8"):
            if ord(ch) >= 0x20:
                chars.add(ch)
    return "".join(sorted(chars))


def main() -> None:
    if len(sys.argv) < 2:
        print("usage: subset_gui_font.py <path-to-FilideFontSC-Regular.ttf-or-zip>")
        sys.exit(1)

    src = pathlib.Path(sys.argv[1])
    out_ttf = pathlib.Path(sys.argv[2]) if len(sys.argv) >= 3 else OUT_TTF
    if src.suffix.lower() == ".zip":
        tmp_ttf = pathlib.Path("/tmp/FilideFontSC-Regular.ttf")
        with zipfile.ZipFile(src) as zf:
            tmp_ttf.write_bytes(zf.read("FilideFontSC-Regular.ttf"))
        src = tmp_ttf

    text = collect_text()
    out_ttf.parent.mkdir(parents=True, exist_ok=True)

    options = subset.Options()
    options.layout_features = ["kern", "liga", "calt"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    font = subset.load_font(str(src), options)
    subsetter = subset.Subsetter(options=options)
    subsetter.populate(text=text)
    subsetter.subset(font)
    subset.save_font(font, str(out_ttf), options)
    print(f"Subsetted {len(text)} chars -> {out_ttf} ({out_ttf.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
