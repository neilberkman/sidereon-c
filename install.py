"""Build and install the Sidereon C package."""

import argparse
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile
from typing import NamedTuple

from bindings.c.subjects import SUBJECTS, export_groups, subject_exports


ROOT = Path(__file__).resolve().parent
BINDING = ROOT / "bindings/c"
ALL_SUBJECTS = (*SUBJECTS, "full")


class Package(NamedTuple):
    target: str
    version: str
    library: str
    shared: str
    artifacts: dict
    native: list


def parse_subjects(value):
    names = value.split(",")
    if any(name not in SUBJECTS for name in names) or len(set(names)) != len(names):
        raise argparse.ArgumentTypeError("expected orbits, positioning or orbits,positioning")
    return tuple(name for name in SUBJECTS if name in names)


def library_names(target, major):
    if "apple-darwin" in target:
        return "libsidereon.dylib", f"libsidereon.{major}.dylib"
    if "linux" in target:
        return "libsidereon.so", f"libsidereon.so.{major}"
    if "windows" in target:
        return "sidereon.dll", "sidereon.dll"
    raise SystemExit(f"Unsupported target {target}")


def build(target):
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--format-version=1", "--no-deps", "--locked"], cwd=ROOT
    )
    metadata = json.loads(metadata)
    package = next(p for p in metadata["packages"] if p["name"] == "sidereon-c")
    version = package["version"]
    major = version.split(".")[0]
    command = [
        "cargo", "rustc", "--locked", "--release", "-p", package["name"],
        "--lib", "--message-format=json",
    ]
    if target:
        command.extend(["--target", target])

    info = subprocess.check_output(["rustc", "-vV"], cwd=ROOT, text=True)
    host = next(line.split()[1] for line in info.splitlines() if line.startswith("host:"))
    _, shared = library_names(target or host, major)
    command.extend(["--", "--print=native-static-libs"])
    if shared.endswith(".dylib"):
        command.append(f"-Clink-arg=-Wl,-install_name,@rpath/{shared}")
    elif ".so." in shared:
        command.append(f"-Clink-arg=-Wl,-soname,{shared}")

    # Cargo also replays the compiler's notes when the library is up to date.
    artifacts = {}
    native = None
    result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE)
    for line in result.stdout.splitlines():
        record = json.loads(line)
        if record["reason"] == "compiler-message":
            sys.stderr.write(record["message"]["rendered"])
        if record.get("package_id") != package["id"]:
            continue
        if record["reason"] == "compiler-message":
            message = record["message"]["message"]
            if message.startswith("native-static-libs:"):
                native = message.split(":", 1)[1].split()
        elif record["reason"] == "compiler-artifact":
            if artifacts:
                raise SystemExit("Cargo built more than one target. Select one with --target.")
            artifacts = {Path(path).name: Path(path) for path in record["filenames"]}
    result.check_returncode()
    if not artifacts:
        raise SystemExit("Cargo did not report any library artifacts")
    # Cargo also honors build.target from configuration files. Its output is
    # either <target-dir>/<triple>/release or <target-dir>/release.
    directory = next(iter(artifacts.values())).parent.parent
    target = host if directory == Path(metadata["target_directory"]) else directory.name
    library, shared = library_names(target, major)
    if native is None:
        raise SystemExit("rustc did not report the static library dependencies")
    # CMake takes /defaultlib:msvcrt for the path of a file. link.exe reads both forms.
    native = ["-" + lib[1:] if lib.startswith("/") else lib for lib in native]
    # Static CRT targets such as musl can drop cdylib. Never pick up an old
    # shared object left in the same directory by a previous build.
    if library not in artifacts and "musl" not in target:
        raise SystemExit(f"Cargo did not produce {library} for {target}")
    return Package(target, version, library, shared, artifacts, native)


def linker(target):
    key = target.replace("-", "_")
    cargo_linker = os.getenv(f"CARGO_TARGET_{key.upper()}_LINKER")
    if "msvc" in target:
        command = [cargo_linker or "link.exe"]
        hint = "Run from a Visual Studio developer prompt."
    else:
        cc = (os.getenv(f"CC_{target}") or os.getenv(f"CC_{key}") or cargo_linker
              or os.getenv("CC") or ("gcc" if "windows" in target else "cc"))
        command = [cc] if shutil.which(cc) else shlex.split(cc)
        hint = f"Set CC_{key} or CC to the target C compiler."
    if not command or not shutil.which(command[0]):
        raise SystemExit(f"--subjects needs a linker for {target} ({' '.join(command)}). {hint}")
    return command


def link_shared(directory, target, archive, shared, implib, native, subjects):
    """Root the exported functions in the full archive and discard unused sections."""
    command = linker(target)
    expected = subject_exports(export_groups(), subjects)
    names = sorted(expected)
    output = directory / shared
    if "msvc" not in target:
        # Match the release profile's debug stripping, retaining unwind tables.
        command.append("-Wl,-S")
    if "windows" in target:
        definition = directory / "sidereon.def"
        definition.write_text("EXPORTS\n" + "\n".join(names) + "\n", encoding="ascii")
        if "msvc" in target:
            # There is no standalone object file to identify the target machine.
            machine = {"x86_64": "X64", "i686": "X86", "aarch64": "ARM64"}
            arch = target.split("-")[0]
            if arch in machine:
                command.append(f"/MACHINE:{machine[arch]}")
            command += ["/NOLOGO", "/DLL", "/OPT:REF", f"/DEF:{definition}",
                        f"/OUT:{output}", f"/IMPLIB:{directory / implib}", archive, *native]
        else:
            command += ["-shared", "-Wl,--gc-sections", "-Xlinker", "--out-implib",
                        "-Xlinker", directory / implib, definition, archive, *native, "-o", output]
    else:
        # A visibility list alone does not pull objects out of an archive.
        # Keep thousands of -u options out of the process argument list.
        exports = directory / "exports"
        roots = directory / "roots.rsp"
        if "apple-darwin" in target:
            names = ["_" + name for name in names]
            exports.write_text("\n".join(names) + "\n", encoding="ascii")
            arch = target.split("-")[0].replace("aarch64", "arm64")
            command += ["-arch", arch, "-dynamiclib", "-Wl,-dead_strip", "-install_name",
                        f"@rpath/{shared}", "-Xlinker", "-exported_symbols_list", "-Xlinker", exports]
        else:
            exports.write_text("{ global:\n" + ";\n".join(names) + ";\nlocal: *; };\n", encoding="ascii")
            command += ["-shared", "-Wl,--gc-sections,-z,defs", f"-Wl,-soname,{shared}",
                        "-Xlinker", "--version-script", "-Xlinker", exports]
        roots.write_text("".join(f"-Wl,-u,{name}\n" for name in names), encoding="ascii")
        command += [f"@{roots}", archive, *native, "-o", output]
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, errors="replace")
    sys.stderr.write(result.stdout)
    result.check_returncode()
    if re.search(r"warning.*(architecture|machine type|ignoring file|LNK4272)", result.stdout, re.I):
        raise SystemExit(f"Linker reported an architecture mismatch for {target}")
    check_exports(output, target, expected)
    return output


def check_exports(library, target, expected):
    if not library.stat().st_size:
        raise SystemExit(f"Empty library for {target}")
    if "windows" in target:
        # nm on a DLL lists internal symbols too. Read the PE export table.
        if shutil.which("dumpbin"):
            command = ["dumpbin", "/exports"]
            pattern = r"^\s*\d+\s+[\da-f]+\s+[\da-f]+\s+(\S+)"
        elif shutil.which("objdump"):
            command = ["objdump", "-p"]
            pattern = r"^\s*\[\s*\d+\]\s+(\w+)\s*$"
        else:
            return
        listing = subprocess.check_output([*command, library], text=True, errors="replace")
        actual = set(re.findall(pattern, listing, re.I | re.M))
        if not actual and command[0] == "objdump":
            # Some versions print the ordinal, address and name together.
            actual = set(re.findall(r"\bsidereon_\w+\b", listing))
    else:
        nm = shutil.which(target + "-nm") or shutil.which("nm")
        if not nm:
            return
        mac = "apple-darwin" in target
        flags = ["-gjU"] if mac else ["-D", "-g", "--defined-only", "-j"]
        listing = subprocess.check_output([nm, *flags, library], text=True)
        actual = {name[1:] if mac and name.startswith("_") else name for name in listing.split()}
    if not actual or actual != expected:
        raise SystemExit(f"{library.name} for {target}: expected {len(expected)} exports, "
                         f"found {len(actual)}. Missing {sorted(expected - actual)[:5]}, "
                         f"unexpected {sorted(actual - expected)[:5]}")


def stage(prefix, package, static_only, subjects):
    target, version, library, shared, artifacts, native = package
    windows = shared.endswith(".dll")
    msvc = "msvc" in target
    archive = "sidereon.lib" if msvc else "libsidereon.a"
    archive_path = f"lib/static/{archive}" if msvc else f"lib/{archive}"
    if static_only or library not in artifacts:
        shared = ""
        if subjects:
            raise SystemExit(f"--subjects requires a shared library for {target}")
    implib = ("sidereon.lib" if msvc else "libsidereon.dll.a") if windows and shared else ""

    def copy(source, relative):
        destination = prefix / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(source, destination)

    def link(name, destination):
        path = prefix / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.symlink_to(destination)

    def copy_shared(source, import_name):
        if windows:
            copy(source, f"bin/{shared}")
            copy(source.with_name(import_name), f"lib/{implib}")
        else:
            copy(source, f"lib/{shared}")
            link(f"lib/{library}", shared)

    if subjects:
        with tempfile.TemporaryDirectory(dir=prefix) as directory:
            source = link_shared(Path(directory), target, artifacts[archive], shared, implib,
                                 native, subjects)
            copy_shared(source, implib)
    elif shared:
        check_exports(artifacts[library], target, subject_exports(export_groups(), None))
        copy_shared(artifacts[library], "sidereon.dll.lib" if msvc else implib)
    copy(BINDING / "include/sidereon.h", "include/sidereon.h")
    copy(artifacts[archive], archive_path)

    licenses = "share/licenses/sidereon"
    for source in [ROOT / "LICENSE", ROOT / "THIRD-PARTY-NOTICES.md", ROOT / "APACHE-2.0.txt",
                   *ROOT.glob("*-LICENSE.txt"), *ROOT.glob("*-NOTICE.txt")]:
        copy(source, f"{licenses}/{source.name}")
    for source in (ROOT / "third_party_source").rglob("*"):
        if source.is_file():
            copy(source, Path(licenses) / source.relative_to(ROOT))

    variant = ",".join(subjects) if subjects else ("full" if shared else "static-only")
    subjects = (subjects or ALL_SUBJECTS) if shared else ()
    write_pkg_config(prefix, version, shared, windows, archive_path, native, subjects)
    values = {
        "version": version,
        "subjects": ";".join(subjects),
        "all_subjects": ";".join(ALL_SUBJECTS),
        "major": version.split(".")[0],
        "archive": archive_path,
        "native": ";".join(native),
        "shared": (("bin/" if windows else "lib/") + shared) if shared else "",
        "implib": f"lib/{implib}" if implib else "",
    }
    cmake = prefix / "lib/cmake/Sidereon"
    cmake.mkdir(parents=True, exist_ok=True)
    for name in ["SidereonConfig.cmake", "SidereonConfigVersion.cmake"]:
        content = (BINDING / "cmake" / (name + ".in")).read_text(encoding="utf-8")
        for key, value in values.items():
            content = content.replace(f"@{key}@", value)
        (cmake / name).write_text(content, encoding="utf-8")
    return variant


MANIFEST = Path("share/sidereon/files.json")


def install(prefix, package, static_only=False, subjects=None, replace=False):
    prefix.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=prefix) as directory:
        root = Path(directory)
        variant = stage(root, package, static_only, subjects)
        files = sorted(p.relative_to(root) for p in root.rglob("*") if p.is_symlink() or p.is_file())
        for path in files:
            source = root / path
            if not source.is_symlink():
                source.chmod(source.stat().st_mode | stat.S_IWUSR)
        info = {"version": package.version, "variant": variant, "files": [p.as_posix() for p in files]}
        (root / MANIFEST).parent.mkdir(parents=True, exist_ok=True)
        (root / MANIFEST).write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")
        replace_files(prefix, root, info, replace)
    print(f"Installed Sidereon {package.version} ({variant}) in {prefix}")


def replace_files(prefix, root, info, replace):
    manifest = prefix / MANIFEST
    old = set()
    if manifest.is_file() and not manifest.is_symlink():
        previous = json.loads(manifest.read_text(encoding="utf-8"))
        if not replace and any(previous[k] != info[k] for k in ("version", "variant")):
            raise SystemExit(f"{prefix} contains Sidereon {previous['version']} "
                             f"({previous['variant']}). Choose another prefix or use --replace.")
        old = {Path(name) for name in previous["files"]} | {MANIFEST}

    # Also recognize installations made without a file list, including a
    # shared library left in the way of an archive-only install.
    new = [Path(name) for name in info["files"]] + [MANIFEST]
    paths = set(new) | old
    for name in ("lib/sidereon.lib", "lib/static/libsidereon.a", "lib/static/sidereon.lib",
                 "bin/sidereon.dll", "lib/pkgconfig/sidereon-link.pc"):
        if os.path.lexists(prefix / name):
            paths.add(Path(name))
    paths.update(p.relative_to(prefix) for p in (prefix / "lib").glob("libsidereon.*")
                 if re.fullmatch(r"libsidereon\.(a|dll\.a|so(\.\d+)*|(\d+\.)*dylib)", p.name))
    conflicts = []
    for path in sorted(paths):
        dest = prefix / path
        if path.anchor or ".." in path.parts or dest.parent.resolve() != prefix.resolve() / path.parent:
            raise SystemExit(f"Unsafe installation path: {dest}")
        if dest.is_dir() and not dest.is_symlink():
            raise SystemExit(f"Expected a file at {dest}")
        if path not in old and (dest.exists() or dest.is_symlink()):
            conflicts.append(str(dest))
    if conflicts and not replace:
        raise SystemExit("Existing files: " + ", ".join(conflicts) + ". Use --replace to take them over.")

    # Check the destination directories before removing anything. Install the
    # list last so --replace can take over a partially installed package.
    for path in new:
        (prefix / path).parent.mkdir(parents=True, exist_ok=True)
    for path in [*(paths - {MANIFEST}), MANIFEST]:
        dest = prefix / path
        if os.name == "nt" and dest.is_file() and not dest.is_symlink():
            dest.chmod(stat.S_IWRITE)
        dest.unlink(missing_ok=True)
    for path in new:
        (root / path).replace(prefix / path)


def write_pkg_config(prefix, version, shared, windows, archive_path, native, subjects):
    pcdir = prefix / "lib/pkgconfig"
    pcdir.mkdir(parents=True, exist_ok=True)
    pc = """prefix=${pcfiledir}/../..
libdir=${prefix}/lib
includedir=${prefix}/include

Name: Sidereon
Description: GNSS positioning and astrodynamics
Version: """ + version + "\n"
    pc = "subjects=" + " ".join(subjects) + "\n" + pc
    pc += "Cflags: -I${includedir}\n"
    native_flags = " ".join("-l" + lib[:-4] if lib.endswith(".lib") else lib for lib in native)
    path = "${prefix}/" + archive_path
    if path.endswith(".lib"):
        # --msvc-syntax drops bare paths and turns -l<path> into <path>.lib.
        path = "-l" + path[:-4]
    archive = f"Libs: {path} {native_flags}\n"
    default = archive
    if shared:
        flags = "-L${libdir} -lsidereon"
        if not windows:
            # Pass the path separately so a comma in it reaches the linker intact.
            flags += " -Wl,-rpath -Xlinker ${libdir}"
        default = f"Libs: {flags}\nLibs.private: {native_flags}\n"
    (pcdir / "sidereon.pc").write_text(pc + default, encoding="utf-8")
    (pcdir / "sidereon-static.pc").write_text(pc + archive, encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prefix", required=True, type=Path)
    parser.add_argument("--target", default=os.environ.get("CARGO_BUILD_TARGET"))
    parser.add_argument("--static-only", action="store_true", help="install only the archive")
    parser.add_argument("--replace", action="store_true", help="replace an existing installation")
    parser.add_argument("--subjects", type=parse_subjects, metavar="LIST", action="append",
                        help="orbits, positioning or orbits,positioning (default: full library)")
    args = parser.parse_args()
    if args.subjects and len(args.subjects) > 1:
        parser.error("give --subjects once with a comma-separated list")
    if args.subjects and args.static_only:
        parser.error("--subjects requires a shared library. The installed archive is always "
                     "the full one. The linker takes from it what a program uses.")
    prefix = Path(os.path.abspath(args.prefix))
    if os.environ.get("DESTDIR"):
        prefix = Path(os.environ["DESTDIR"]) / prefix.relative_to(prefix.anchor)
    install(prefix, build(args.target), args.static_only, args.subjects[0] if args.subjects else None,
            replace=args.replace)
