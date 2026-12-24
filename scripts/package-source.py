#!/usr/bin/env python3
"""Make a source release without local state, generated dependencies or build products."""
import gzip
import hashlib
import os
from pathlib import Path
import re
import sys
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[1]
INPUTS = (
    ".gitattributes", ".gitignore", ".github/workflows/*.yml", "AGENTS.md",
    "LICENSE", "Makefile", "README.md", "CONTRIBUTING.md", "SECURITY.md", "mise.toml", "package.lock",
    "demo/launch/*.sql", "demo/launch/README.md", "docs/releases/*.md", "packaging/mise.example.toml",
    "desktop/*.c", "desktop/*.m", "native/*.c",
    "pkg/*/*.blood", "pkg/*/*.h", "pkg/*/*.c", "scripts/*.py", "scripts/*.sh",
    "scripts/*.c", "scripts/*.m", "scripts/*.patch", "packaging/*.desktop", "packaging/*.svg",
    "packaging/*.sh", "packaging/*.Containerfile", "packaging/macos/*.plist",
    "share/rowboat/fonts/*.ttf", "share/rowboat/fonts/*-OFL.txt",
    "docs/*.md", "docs/*.txt", "docs/captures/*.png",
    "docs/examples/*.json", "docs/examples/*.sql", "docs/licenses/**/*",
)


def application_sources():
    """Shared inventory for checks, Apple objects and releases."""
    for pattern in ("*.blood", "src/**/*.blood", "ctl/**/*.blood", "desktop/**/*.blood"):
        files = sorted(p.relative_to(ROOT) for p in ROOT.glob(pattern)
                       if p.is_file() and ".blood" not in p.relative_to(ROOT).parts)
        if not files:
            raise ValueError(f"Missing application sources: {pattern}")
        yield from files


def sources():
    paths = set(application_sources())
    for pattern in INPUTS:
        files = {p.relative_to(ROOT) for p in ROOT.glob(pattern) if p.is_file()}
        if not files:
            raise ValueError(f"No source files for {pattern}")
        paths.update(files)
    for path in paths:
        if (ROOT / path).resolve(strict=True) != ROOT / path:
            raise ValueError(f"Unexpected link in source tree: {path}")
    return sorted(paths)


def release_version():
    versions = set()
    for folder in (ROOT, ROOT / "desktop", ROOT / "ctl"):
        text = (folder / "package.blood").read_text()
        version, = re.findall(r'^ +version: "(\d+\.\d+\.\d+)"$', text, re.M)
        versions.add(version)
    version, = versions
    return version


def main():
    if sys.argv[1:] == ["--files0"]:
        for path in sources():
            sys.stdout.buffer.write(os.fsencode(path) + b"\0")
        return
    if sys.argv[1:]:
        raise SystemExit("Usage: package-source.py [--files0]")
    name = f"rowboat-{release_version()}-source"
    out = ROOT / "dist/source"
    out.mkdir(parents=True, exist_ok=True)
    epoch = int(os.environ.get("SOURCE_DATE_EPOCH", "0"))
    files = sources()
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        archive = Path(tmp) / (name + ".tar.gz")
        with archive.open("wb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb", mtime=epoch) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as tar:
                for path in files:
                    with (ROOT / path).open("rb") as f:
                        st = os.fstat(f.fileno())
                        item = tarfile.TarInfo(f"{name}/{path.as_posix()}")
                        item.size = st.st_size
                        item.mode = 0o755 if st.st_mode & 0o111 else 0o644
                        item.mtime = epoch
                        tar.addfile(item, f)
        checksum = archive.with_suffix(".gz.sha256")
        checksum.write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
        os.replace(archive, out / archive.name)
        os.replace(checksum, out / checksum.name)
    print(f"Packaged {len(files)} source files in {out / archive.name}")


if __name__ == "__main__":
    main()
