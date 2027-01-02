"""Refresh public SDK declarations and the expanded offline guide."""
import json
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[1]
sources = {f"std.{p.stem}": p for p in (root / "crates/compiler/stdlib").glob("*.krm")}
sources["std.iter"] = root / "packages/collections/src/iter.krm"
for path in (root / "packages").glob("*/src/**/*.krm"):
    if not (root / "packages" / path.relative_to(root / "packages").parts[0] / "package.toml").is_file():
        continue
    name = ".".join(path.relative_to(root / "packages").with_suffix("").parts[2:])
    sources[name] = path
records = []
for module, path in sorted(sources.items()):
    text = path.read_text()
    owner = ""
    for match in re.finditer(r"^impl (\w+)|^}|^[ \t]*pub (?:async )?(fn|struct|enum|protocol|const|type) (\w+)", text, re.M):
        target, kind, name = match.groups()
        if not kind:
            owner = target or ""
            continue
        if kind == "type":
            end = text.find("\n", match.end())
            if end < 0:
                end = len(text)
        else:
            end = text.index("=" if kind == "const" else "{", match.end())
        signature = " ".join(text[match.start():end].split())
        records.append(dict(module=module, owner=owner, kind=kind, name=name, signature=signature,
                            path=path.relative_to(root).as_posix(), line=text.count("\n", 0, match.start()) + 1))
guide = "\n\n".join((root / file).read_text().strip() for file in (
    "llms.txt", "docs/AI.md", "skills/kurumi/SKILL.md", "docs/PACKAGES.md",
    "docs/STANDARD-MODULES.md", "packages/discord/README.md"))
guide += "\n\n## Source API\n\n" + "\n".join(
    ".".join(filter(None, [item["module"], item["owner"]])) + "  " + item["signature"] for item in records)
for file, body in [("docs/api.json", json.dumps(records, indent=2)), ("llms-full.txt", guide)]:
    target = root / file
    if "--check" in sys.argv:
        if target.read_text() != body + "\n":
            sys.exit(f"Refresh {file} with python3 tools/api_index.py")
    else:
        target.write_text(body + "\n")
