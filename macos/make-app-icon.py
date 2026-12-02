#!/usr/bin/env python3
"""Generate a macOS icon from the bundled AICC Prism PNG."""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


SOURCE = Path(__file__).resolve().parent / "branding" / "AICC-Prism.png"
ICONSET_SIZES = (16, 32, 128, 256, 512)


def make_iconset(iconset: Path) -> None:
    iconset.mkdir(parents=True, exist_ok=True)
    for point_size in ICONSET_SIZES:
        for scale, suffix in ((1, ""), (2, "@2x")):
            pixels = str(point_size * scale)
            target = iconset / f"icon_{point_size}x{point_size}{suffix}.png"
            subprocess.run(
                ["sips", "-z", pixels, pixels, str(SOURCE), "--out", str(target)],
                check=True,
                stdout=subprocess.DEVNULL,
            )


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: make-app-icon.py OUTPUT_ICONSET_OR_ICNS", file=sys.stderr)
        return 2

    output = Path(sys.argv[1]).absolute()
    make_icns = output.suffix == ".icns"
    for tool in ("sips", "iconutil") if make_icns else ("sips",):
        if shutil.which(tool) is None:
            print(f"错误：找不到 macOS 系统工具 {tool}，无法生成 AICC 图标。", file=sys.stderr)
            return 1

    try:
        if make_icns:
            with tempfile.TemporaryDirectory(prefix="aicc-icon-") as temp_dir:
                iconset = Path(temp_dir) / "AppIcon.iconset"
                icns = Path(temp_dir) / "AppIcon.icns"
                make_iconset(iconset)
                subprocess.run(
                    ["iconutil", "-c", "icns", "-o", str(icns), str(iconset)],
                    check=True,
                )
                output.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(icns, output)
        else:
            make_iconset(output)
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"错误：生成 AICC 图标失败：{error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
