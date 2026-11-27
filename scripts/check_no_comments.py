import pathlib
import re
import sys

SKIP_DIRS = {"target", "vendor", "context", ".git", "node_modules"}
RAW_STRING = re.compile(r'b?r(#*)"')
LIFETIME = re.compile(r"'[A-Za-z_][A-Za-z0-9_]*(?!')")


def rust_comment_lines(text):
    found = []
    i = 0
    line = 1
    length = len(text)
    while i < length:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if text.startswith("//", i) or text.startswith("/*", i):
            found.append(line)
            if text.startswith("//", i):
                while i < length and text[i] != "\n":
                    i += 1
            else:
                depth = 0
                while i < length:
                    if text.startswith("/*", i):
                        depth += 1
                        i += 2
                    elif text.startswith("*/", i):
                        depth -= 1
                        i += 2
                        if depth == 0:
                            break
                    else:
                        if text[i] == "\n":
                            line += 1
                        i += 1
            continue
        raw = RAW_STRING.match(text, i)
        if raw and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            terminator = '"' + raw.group(1)
            end = text.find(terminator, raw.end())
            end = length if end == -1 else end + len(terminator)
            line += text.count("\n", i, end)
            i = end
            continue
        if ch == '"':
            i += 1
            while i < length and text[i] != '"':
                if text[i] == "\\":
                    i += 1
                if i < length and text[i] == "\n":
                    line += 1
                i += 1
            i += 1
            continue
        if ch == "'":
            if LIFETIME.match(text, i):
                i += 1
                continue
            end = i + 1
            if end < length and text[end] == "\\":
                end += 1
            end = text.find("'", end + 1)
            i = length if end == -1 else end + 1
            continue
        i += 1
    return found


def hash_comment_lines(text):
    found = []
    for number, content in enumerate(text.splitlines(), start=1):
        in_string = None
        for index, ch in enumerate(content):
            if in_string:
                if ch == "\\" and in_string == '"':
                    continue
                if ch == in_string:
                    in_string = None
            elif ch in "\"'":
                in_string = ch
            elif ch == "#":
                if number == 1 and content.startswith("#!"):
                    break
                found.append(number)
                break
    return found


CHECKERS = {".rs": rust_comment_lines, ".toml": hash_comment_lines, ".sh": hash_comment_lines, ".py": hash_comment_lines}


def main():
    root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    failures = []
    for path in sorted(root.rglob("*")):
        if not path.is_file() or path.suffix not in CHECKERS:
            continue
        if any(part in SKIP_DIRS for part in path.relative_to(root).parts):
            continue
        for number in CHECKERS[path.suffix](path.read_text(encoding="utf-8")):
            failures.append(f"{path.relative_to(root)}:{number}")
    if failures:
        print("Comments are not allowed in code:")
        print("\n".join(failures))
        return 1
    print("No comments found.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
