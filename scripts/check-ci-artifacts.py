#!/usr/bin/env python3
"""Fail if CI uploads the symbol archive to an Actions artifact.

The repository is public: an Actions artifact is readable by anyone who can
read the repo. "It is not on the Release page" is not access control, so the
dSYMs and unstripped binaries must stay on the machine that built them while CI
keeps *verifying* them (scripts/verify-symbols.sh) and logs only the manifest.

This check exists because the honest failure mode is silent: someone adds an
upload step back for convenience, the run stays green, and the symbols quietly
become public again.

Usage: python3 scripts/check-ci-artifacts.py [workflow...]
Exit:  0 clean, 1 violation.
"""

import glob
import re
import sys

FORBIDDEN_PATHS = ("dist/symbols", "dist/bridge-build", ".dSYM", ".unstripped")
BROAD_DIST = re.compile(r"""(?m)^\s*(?:path:\s*)?[\'"]?(?:\./)?dist/?\**/?\**[\'"]?\s*$""")
UPLOAD_ACTION = re.compile(r"^( *)(- +)?uses:\s*['\"]?actions/upload-artifact@")


def step_block(lines, index, property_indent):
    """Return the step from its sequence item through the next YAML dedent."""
    start = index
    while start > 0 and len(lines[start]) - len(lines[start].lstrip()) >= property_indent:
        start -= 1
    end = index + 1
    while end < len(lines) and len(lines[end]) - len(lines[end].lstrip()) >= property_indent:
        end += 1
    return "\n".join(lines[start:end])


def main(argv):
    paths = argv[1:] or sorted(glob.glob(".github/workflows/*.yml"))
    if not paths:
        print("no workflow files found", file=sys.stderr)
        return 1

    problems = 0
    for path in paths:
        with open(path, encoding="utf-8") as handle:
            numbered = [
                (line_number, line)
                for line_number, line in enumerate(handle.read().splitlines(), start=1)
                if line.strip() and not line.lstrip().startswith("#")
            ]
        lines = [line for _, line in numbered]
        for index, (line_number, line) in enumerate(numbered):
            action = UPLOAD_ACTION.match(line)
            if not action:
                continue
            indent, sequence_item = action.groups()
            block = step_block(lines, index, len(indent) + len(sequence_item or ""))
            matched = [token for token in FORBIDDEN_PATHS if token in block]
            if BROAD_DIST.search(block):
                matched.append("dist (whole tree)")
            for token in matched:
                problems += 1
                print(
                    "%s:%d: 这个 upload-artifact 步骤包含了 %s\n"
                    "  公开仓库的 artifact 不是私有存储；符号只允许留在构建机，"
                    "CI 里请用 scripts/verify-symbols.sh 校验并在日志打印 manifest。"
                    % (path, line_number, token),
                    file=sys.stderr,
                )

    if problems:
        return 1
    print("ok: CI 没有上传符号归档（检查了 %d 个 workflow）" % len(paths))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
