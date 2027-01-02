"""Exercise a staged and relocated installation with C and C++ consumers."""

import argparse
import filecmp
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
WINDOWS = sys.platform == "win32"
MSVC = WINDOWS and os.environ.get("CC", "cl") == "cl"
SELECTIONS = ("orbits", "positioning", "orbits,positioning")


def output(*command):
    return subprocess.check_output(command, text=True).strip()


def run_program(path, shared, *args):
    if WINDOWS:
        path = path.with_suffix(".exe")
        command = ["dumpbin", "/dependents"] if MSVC else ["objdump", "-p"]
        dependency = "sidereon.dll"
    elif sys.platform == "darwin":
        command = ["otool", "-L"]
        dependency = "@rpath/libsidereon."
    else:
        command = ["readelf", "-d"]
        dependency = "libsidereon.so."
    print(f"Checking {'shared' if shared else 'static'} linkage of {path.name}", flush=True)
    dependencies = output(*command, path)
    if (dependency in dependencies) != shared:
        raise SystemExit(f"Unexpected linkage for {path}:\n{dependencies}")
    print(f"Running {path.name}", flush=True)
    subprocess.run([path, *args], check=True, cwd=HERE.parent / "fixtures/sp3")


def pkg_config(work, shared, native, source_name, static_source):
    pcdir = Path(os.environ["PKG_CONFIG_PATH"])
    companion = "prefix=${pcfiledir}/../..\nlibdir=${prefix}/lib\n" \
                "Name: companion\nDescription: Same library directory\nVersion: 1\n" \
                "Libs: -L${libdir} " + ("-lkernel32" if MSVC else "-lm") + "\n"
    (pcdir / "companion.pc").write_text(companion, encoding="utf-8")
    base = ["pkg-config", "--define-prefix"]
    # Check both Libs.private on the default module and the explicit archive.
    for flags in [("--static", "sidereon"), ("sidereon-static",)]:
        libs = shlex.split(output(*base, *flags, "--libs"))
        expected = {"-l" + lib[:-4] if lib.endswith(".lib") else lib for lib in native}
        actual = {flag for flag in libs if flag.startswith(("-l", "-defaultlib:"))}
        if flags[0] == "--static" and shared:
            expected.add("-lsidereon")
        elif MSVC:
            actual = {flag for flag in actual if not flag.endswith("/static/sidereon")}
        if actual != expected:
            raise SystemExit(f"{flags}: expected {expected}, got {libs}")

    for mode, modules in [("default", ["sidereon"]), ("static", ["sidereon-static"]),
                          ("first", ["--static", "sidereon-static", "companion"]),
                          ("last", ["--static", "companion", "sidereon-static"])]:
        print(f"Compiling with pkg-config {' '.join(modules)}", flush=True)
        static = mode != "default"
        pkg = base + modules
        if MSVC:
            pkg.append("--msvc-syntax")
        # Keep escaped spaces together in both Unix and Windows command lines.
        if WINDOWS:
            for flag in ["cflags", "libs"]:
                (work / flag).write_text(output(*pkg, "--" + flag), encoding="utf-8")
            flags = ["@cflags", "@libs"]
        else:
            flags = shlex.split(output(*pkg, "--cflags", "--libs"))
        for language in ["c", "cpp"]:
            source = HERE / ((static_source if static else source_name) + "." + language)
            name = f"pc_{language}_{mode}"
            if MSVC:
                # cl does not expand a response file after /link, so link separately.
                standard = "/std:c11" if language == "c" else "/std:c++14"
                subprocess.run(["cl", "/nologo", "/c", "/MD", "/utf-8", standard, source,
                                "@cflags", "/Fo:" + name + ".obj"], cwd=work, check=True)
                command = ["link", "/nologo", "/OUT:" + name + ".exe", name + ".obj", "@libs"]
            else:
                compiler = os.getenv("CC", "cc") if language == "c" else os.getenv("CXX", "c++")
                command = [*shlex.split(compiler), source, *flags, "-o", name]
            subprocess.run(command, cwd=work, check=True)
            run_program(work / name, shared and not static)


def check_install(work, static_only, subjects):
    stage = work / "stage"
    requested = work / "original"
    command = [sys.executable, ROOT / "install.py", "--prefix", requested]
    if subjects:
        command.extend(["--subjects", subjects])
    if static_only:
        command.append("--static-only")
    print("Installing", *command, flush=True)
    result = subprocess.run(command, env=dict(os.environ, DESTDIR=str(stage)),
                            stderr=subprocess.PIPE, text=True)
    print(result.stderr, file=sys.stderr)
    result.check_returncode()
    match = re.search(r"native-static-libs: (.*)", result.stderr)
    if not match:
        raise SystemExit("Missing native-static-libs in installer output")
    native = match.group(1).split()
    native = [re.sub("^/", "-", lib) for lib in native]
    if requested.exists():
        raise SystemExit("Installed outside DESTDIR")
    staged = stage / requested.relative_to(requested.anchor)
    shared = not static_only and "musl" not in os.getenv("CARGO_BUILD_TARGET", "")
    check_consumers(work, staged, shared, subjects, native)
    if shared:
        check_replacement(work / "moved prefix")


def check_replacement(prefix):
    print("Checking replacement of a shared installation by the archive", flush=True)
    command = [sys.executable, ROOT / "install.py", "--prefix", prefix, "--static-only"]
    manifest = prefix / "share/sidereon/files.json"
    before = manifest.read_bytes()
    result = subprocess.run(command, stderr=subprocess.PIPE, text=True)
    if not result.returncode or "--replace" not in result.stderr or manifest.read_bytes() != before:
        raise SystemExit(f"Expected refusal of a conflicting installation. {result.stderr}")
    subprocess.run([*command, "--replace"], check=True)
    after = json.loads(manifest.read_text(encoding="utf-8"))
    removed = set(json.loads(before)["files"]) - set(after["files"])
    if not removed or any(os.path.lexists(prefix / name) for name in removed):
        raise SystemExit(f"Expected removal of the old shared library and links: {removed}")
    if not (prefix / "lib/pkgconfig/companion.pc").is_file():
        raise SystemExit("Replacement removed an unrelated package")


def check_subjects(work):
    # All three installations reuse the same release archive.
    sys.path.insert(0, str(ROOT))
    import install

    package = install.build(None)
    archive = package.artifacts["libsidereon.a"]
    subprocess.run([sys.executable, HERE.parent / "check_interface.py",
                    "--lib-dir", archive.parent], check=True)
    for selection in SELECTIONS:
        print(f"Testing {selection}", flush=True)
        folder = work / selection.replace(",", "-")
        prefix = folder / selection
        install.install(prefix, package, subjects=install.parse_subjects(selection))
        if not filecmp.cmp(archive, prefix / "lib/libsidereon.a", shallow=False):
            raise SystemExit(f"Changed archive for {selection}")
        subprocess.run([HERE.parent / "run_ci_smoke.sh", selection, prefix / "lib"], check=True)
        check_consumers(folder, prefix, True, selection, package.native)


def check_consumers(work, staged, shared, subjects, native):
    print("Relocating and checking installed files and metadata", flush=True)
    prefix = staged.rename(work / ("moved prefix" if WINDOWS else "moved, prefix"))
    expected = subjects.split(",") if subjects else ["orbits", "positioning", "full"]
    if not shared:
        expected = []
    if (prefix / "include/sidereon.h").read_bytes() != (ROOT / "bindings/c/include/sidereon.h").read_bytes():
        raise SystemExit("Changed header")
    licenses = prefix / "share/licenses/sidereon"
    for path in [ROOT / "LICENSE", ROOT / "THIRD-PARTY-NOTICES.md", ROOT / "APACHE-2.0.txt",
                 *ROOT.glob("*-LICENSE.txt"), *ROOT.glob("*-NOTICE.txt"),
                 *(ROOT / "third_party_source").rglob("*.rs")]:
        if (licenses / path.relative_to(ROOT)).read_bytes() != path.read_bytes():
            raise SystemExit(f"Missing or changed {path.name}")

    os.environ["PKG_CONFIG_PATH"] = str(prefix / "lib/pkgconfig")
    if WINDOWS:
        os.environ["PATH"] = str(prefix / "bin") + os.pathsep + os.environ["PATH"]
        if subjects:
            sys.path.insert(0, str(ROOT))
            from bindings.c.subjects import export_groups, subject_exports

            command = ["dumpbin", "/exports"] if MSVC else ["objdump", "-p"]
            listing = output(*command, prefix / "bin/sidereon.dll")
            actual = set(re.findall(r"\bsidereon_\w+\b", listing))
            wanted = subject_exports(export_groups(), expected)
            if actual != wanted:
                raise SystemExit(f"Missing {sorted(wanted - actual)}, unexpected {sorted(actual - wanted)}")
    metadata = json.loads(output("cargo", "metadata", "--format-version=1", "--no-deps",
                                 "--manifest-path", ROOT / "Cargo.toml", "--locked"))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "sidereon-c")
    for module in ["sidereon", "sidereon-static"]:
        if output("pkg-config", "--modversion", module) != version:
            raise SystemExit(f"Wrong pkg-config version for {module}")
    if output("pkg-config", "--variable=subjects", "sidereon").split() != expected:
        raise SystemExit("Wrong pkg-config subjects")
    major, minor, _ = map(int, version.split("."))
    # Exercise a function outside the shared selection through both static targets.
    source = "propagate" if subjects == "orbits" else "solve"
    static_source = "propagate" if subjects == "positioning" else "solve"
    pkg_config(work, shared, native, source, static_source)

    # CMake generates its own comma-separated -Wl,-rpath option on Unix.
    if not WINDOWS:
        prefix = prefix.rename(work / "moved prefix")
    print("Configuring CMake consumers and checking version requirements", flush=True)
    build = work / "build"
    configure = ["cmake", "-S", HERE, "-B", build, "-DCMAKE_BUILD_TYPE=Release",
                 f"-DCMAKE_PREFIX_PATH={prefix}", f"-DEXPECTED_VERSION={version}",
                 "-DEXPECTED_SUBJECTS=" + ";".join(expected), f"-DSOURCE_NAME={source}",
                 f"-DSTATIC_SOURCE={static_source}",
                 f"-DLOWER={major}.0", f"-DPREVIOUS={major}.{minor - 1}",
                 f"-DWRONG_MAJOR={major - 1}.0", f"-DNEWER_MINOR={major}.{minor + 1}",
                 f"-DWITH_SHARED={shared}", "-DEXPECTED_LIBS=" + ";".join(native)]
    subprocess.run(configure, check=True)
    print("Building CMake consumers", flush=True)
    subprocess.run(["cmake", "--build", build, "--config", "Release"], check=True)
    binaries = build / "Release" if (build / "Release").is_dir() else build
    for language in ["c", "cpp"]:
        run_program(binaries / f"sidereon_{language}", shared)
        run_program(binaries / f"sidereon_static_{language}", False)
        if shared:
            run_program(binaries / f"sidereon_shared_{language}", True)
    if shared:
        run_program(binaries / "runtime", True)
        if "positioning" in expected:
            with tempfile.TemporaryDirectory(dir=work) as cache:
                run_program(binaries / "cache", True, Path(cache) / "COD0MGXFIN_20261930000_01D_05M_ORB.SP3")
        print("Checking CMake static selection", flush=True)
        subprocess.run([*configure, "-DSidereon_USE_STATIC_LIBS=ON"], check=True)

    print("Checking CMake refusal for a missing archive", flush=True)
    archive = prefix / ("lib/static/sidereon.lib" if MSVC else "lib/libsidereon.a")
    moved = archive.rename(work / archive.name)
    subprocess.run([*configure, "-DEXPECT_MISSING=ON"], check=True)
    moved.rename(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--static-only", action="store_true")
    mode.add_argument("--subjects", choices=SELECTIONS)
    mode.add_argument("--all-subjects", action="store_true")
    args = parser.parse_args()
    if args.all_subjects:
        check_subjects(args.work.resolve())
    else:
        check_install(args.work.resolve(), args.static_only, args.subjects)
