#!/usr/bin/env python3
"""Prepare Blood 0.0.19 Mach-O objects for a Mac with no native Blood compiler.

The Intel Mach-O assembler needs trap-site differences in a single LLVM
module. Darwin's x86-64 filesystem calls also have distinct legacy symbols.
The C/Objective-C host, drivers and final link still require a native Mac.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shlex
import shutil
import subprocess as sp
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {"x64": ("x86_64", "x86_64"), "arm64": ("aarch64", "arm64")}
PROGRAMS = {"rowboatctl": "rowboatctl.main", "rowboat": "rowboat.main"}
STAT_CALLS = {"fstat", "lstat", "fstatat"}


def sources():
    # A second machine must use the same checkout, including the pinned UI
    # patch series. Omit materialized dependencies and build products.
    inventory = runpy.run_path(str(ROOT / "scripts/package-source.py"))
    files = {ROOT / p for p in inventory["application_sources"]()}
    for pattern in ("pkg/*/*.blood", "native/*.c",
                    "desktop/*.c", "desktop/*.m", "package.lock", "mise.toml", "scripts/*.patch", "scripts/upstream.sh",
                    "scripts/apple-objects.py", "scripts/package-source.py", "scripts/macos-intel.sh", "scripts/bundled-drivers.sh"):
        files.update(p for p in ROOT.glob(pattern) if p.is_file())
    digest = hashlib.sha256()
    for f in sorted(files):
        digest.update(f.relative_to(ROOT).as_posix().encode() + b"\0")
        digest.update(hashlib.sha256(f.read_bytes()).digest())
    return digest.hexdigest()


def tool(name):
    for exe in (name + "-23", name):
        if shutil.which(exe) and "version 23." in sp.check_output([exe, "--version"], text=True):
            return exe
    raise RuntimeError(f"LLVM 23 {name} is required to prepare Mach-O objects")


def prepare_ir(folder, target):
    parts = sorted(folder.glob("*.ll"))
    entry = next(p for p in parts if p.name.endswith("-entry.ll"))
    layout, triple = entry.read_bytes().splitlines()[1:3]
    if not layout.startswith(b"target datalayout = ") or triple != f'target triple = "{target}-apple-darwin"'.encode():
        raise ValueError("Unexpected Blood target or layout")
    stats = {}
    for path in parts:
        data = path.read_bytes()
        original = data
        if path.name.endswith("-rt.ll") and b"target datalayout" not in data:
            # The runtime shard omits both fields and otherwise inherits a
            # blank data layout when llvm-link reads it on the build host.
            first, rest = data.split(b"\n", 1)
            data = b"\n".join((first, layout, triple, rest))
        if layout not in data or triple not in data:
            raise ValueError(f"Mixed target layouts in {path.name}")
        if target == "x86_64":
            # std.sys.stat_layout() decodes Darwin's 144-byte struct stat.
            # On Intel the unsuffixed symbols write the old 120-byte struct.
            # Restrict edits to direct IR imports/calls and reject drift.
            def inode64(m):
                name = m[2].decode()
                if b"call " in m[1]:
                    stats[name] = stats.get(name, 0) + 1
                return m[1] + m[2] + b"$INODE64("
            data = re.sub(rb"(?m)^((?:declare i32 |  %\w+ = call i32 [^@\n]*)@)(f?stat(?:at)?|lstat)\(",
                          inode64, data)
        if data != original:
            path.write_bytes(data)
    if target == "x86_64" and stats != {s: 1 for s in STAT_CALLS}:
        raise ValueError(f"Review Darwin stat ABI before releasing: {stats}")
    return parts


def build(arch, program, entry, folder, env):
    target, cpu = TARGETS[arch]
    ir = folder / "ir"
    sp.run(["blood", "build", "--release", "--emit", "ir", "--target", "macos-" + arch,
            entry, "-o", ir], cwd=ROOT, env=env, check=True)
    manifest = (ir / "MANIFEST.txt").read_text().splitlines()
    if manifest[:3] != ["schema: b2.seed.ir.v1", "entry: " + entry, f"target: {target}-apple-darwin"]:
        raise ValueError("Unexpected Blood IR manifest")
    flags = shlex.split(next(s[8:] for s in manifest if s.startswith("cflags: ")))
    if f"--target={cpu}-apple-macosx15.0" not in flags:
        raise ValueError("Unexpected Apple deployment target")
    parts = prepare_ir(ir, target)
    bc = folder / "app.bc"
    obj = folder / f"{program}.o"
    sp.run([tool("llvm-link"), *parts, "-o", bc], check=True)
    # LLVM has already combined all Blood shards above. Match the native
    # desktop's size optimization while keeping the CLI's streaming policy.
    optimization = "-Oz" if program == "rowboat" else "-Os"
    sp.run([tool("clang"), *flags, optimization, "-c", bc, "-o", obj], check=True)
    undefined = set(sp.check_output([tool("llvm-nm"), "--undefined-only", "-j", obj], text=True).split())
    suffix = "$INODE64" if arch == "x64" else ""
    expected = {"_" + s + suffix for s in STAT_CALLS}
    actual = {s for s in undefined if re.fullmatch(r"_(?:f?stat(?:at)?|lstat)(?:\$INODE64)?", s)}
    if actual != expected:
        raise ValueError(f"Unexpected Darwin file metadata imports: {actual}")
    print(f"{entry}: {len(parts)} IR shards → {obj.stat().st_size:,} bytes; {', '.join(sorted(actual))}", flush=True)
    shutil.rmtree(ir)
    bc.unlink()


def identity(folder, arch):
    return {"target": "macos-" + arch, "sources": sources(),
            "objects": {name: hashlib.sha256((folder / f"{name}.o").read_bytes()).hexdigest()
                        for name in PROGRAMS}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=TARGETS, default="x64")
    parser.add_argument("--verify", action="store_true", help="Check the transferred objects against this checkout")
    args = parser.parse_args()
    out = ROOT / ".deps" / ("macos-" + args.arch)
    index = out / "objects.json"
    if args.verify:
        if json.loads(index.read_text()) != identity(out, args.arch):
            raise ValueError("Rebuild the Mach-O objects from this checkout")
        print("Verified object hashes and matching source tree:", out)
        return
    if not sp.check_output(["blood", "--version"], text=True).startswith("blood 0.0.19 "):
        raise RuntimeError("Expected Blood 0.0.19")
    env = dict(os.environ, BLOOD_PKG_CACHE=str(ROOT / ".deps/pkg-cache"))
    if args.arch == "x64":
        env["BLOOD_CPU"] = "generic"
    before = sources()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rowboat-apple-") as d:
        for name, entry in PROGRAMS.items():
            build(args.arch, name, entry, Path(d), env)
        report = identity(Path(d), args.arch)
        if report["sources"] != before:
            raise RuntimeError("Source tree changed while preparing Mach-O objects")
        for name in PROGRAMS:
            shutil.copyfile(Path(d) / f"{name}.o", out / f"{name}.o")
        index.write_text(json.dumps(report, indent=2) + "\n")
    print("Prepared", out)


if __name__ == "__main__":
    main()
