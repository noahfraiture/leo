"""Stage Leo's pinned native inference server or include it in a desktop release."""

import argparse
import fcntl
import hashlib
import os
import platform
import plistlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from pathlib import Path


# llama.cpp v1.1.0's release asset nightly-tag.txt points to this binary build.
BUILD = "b12774"
ARCHIVES = {
    ("Darwin", "arm64"): ("macos-arm64", "70311c4751ed3221e63f47769327dd088d7400f76dcfb81c66ec843db165814d"),
    ("Darwin", "x86_64"): ("macos-x64", "0368e3dbdae70065a928c130aa235efc84090bb7817c3267998f00df4e6ed862"),
    ("Linux", "aarch64"): ("ubuntu-vulkan-arm64", "e5023727501802ee7692396cf2a018790bb2f0acf989d8c8964bb44ea2b25c7b"),
    ("Linux", "x86_64"): ("ubuntu-vulkan-x64", "75b7044df1232bd5bc78ffc753f14a5a44d9f3b5c67228b6103705c57084d02d"),
}
ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()


def runtime_works(directory):
    command = [directory / "llama-server", "--version"]
    if platform.system() == "Linux" and Path("/etc/NIXOS").exists() and os.environ.get("NIX_LD"):
        command = [os.environ["NIX_LD"], "--library-path", os.environ.get("NIX_LD_LIBRARY_PATH", ""), *command]
    try:
        version = subprocess.run(command, capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return version.returncode == 0 and f"build {BUILD[1:]}" in version.stdout + version.stderr


def fetch_runtime(work, target, expected):
    name = f"llama-{BUILD}-bin-{target}.tar.gz"
    url = f"https://github.com/ggml-org/llama.cpp/releases/download/{BUILD}/{name}"
    archive = work / name
    print(f"Downloading {name}", flush=True)
    with urllib.request.urlopen(url, timeout=90) as source, archive.open("wb") as out:
        shutil.copyfileobj(source, out)
    with archive.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256")
    if digest.hexdigest() != expected:
        sys.exit(f"SHA-256 mismatch for {name}")
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar:
            file = Path(member.name)
            if file.parent != Path(f"llama-{BUILD}"):
                continue
            # Keep the backend libraries (including CPU variants), encoder and server.
            if file.name not in {"llama-server", "LICENSE"} and not file.name.startswith(
                ("libggml", "libmtmd", "libllama.", "libllama-common.", "libllama-server-impl.")
            ):
                continue
            tar.extract(member, work, filter="data")
    extracted = work / f"llama-{BUILD}"
    if not runtime_works(extracted):
        sys.exit(f"The verified {name} cannot start. Check the host runtime dependencies in README.md.")
    return extracted


def stage_runtime():
    platform_id = (platform.system(), platform.machine())
    if platform_id not in ARCHIVES:
        sys.exit(f"No Leo runtime is available for {' '.join(platform_id)}")
    target, expected = ARCHIVES[platform_id]
    cache = TARGET / "leo-runtime"
    cache.mkdir(parents=True, exist_ok=True)
    installed = cache / f"{BUILD}-{target}"
    with (cache / ".stage.lock").open("a") as lock, tempfile.TemporaryDirectory(dir=cache) as temporary:
        fcntl.flock(lock, fcntl.LOCK_EX)
        work = Path(temporary)
        if not installed.is_dir() or not runtime_works(installed):
            extracted = fetch_runtime(work, target, expected)
            if installed.exists():
                installed.rename(work / "previous")
            extracted.rename(installed)
        # Debug desktop and plain Cargo builds resolve this link from their target directory.
        link = work / "current"
        link.symlink_to(installed.name, target_is_directory=True)
        link.replace(cache / "current")
    return installed


def sign_macos_bundle(destination):
    contents = destination / "Contents"
    plist = contents / "Info.plist"
    with plist.open("rb") as file:
        metadata = plistlib.load(file)
    executable = contents / "MacOS" / metadata["CFBundleExecutable"]
    # Dioxus's default minimum predates the deployment targets of the native executables.
    minimums = [metadata.get("LSMinimumSystemVersion", "0")]
    for binary in (executable, contents / "Resources" / "leo-runtime" / "llama-server"):
        build = subprocess.check_output(["vtool", "-show-build", binary], text=True)
        minimums.extend(line.split()[1] for line in build.splitlines() if line.strip().startswith("minos "))
    metadata["LSMinimumSystemVersion"] = max(minimums, key=lambda v: tuple(map(int, v.split("."))))
    with plist.open("wb") as file:
        plistlib.dump(metadata, file)
    # The Nix Apple SDK links its copy of the system's iconv ABI by an absolute path.
    for line in subprocess.check_output(["otool", "-L", executable], text=True).splitlines()[1:]:
        dependency = line.strip().split(" (", 1)[0]
        if dependency.startswith("/nix/store/") and dependency.endswith("/lib/libiconv.2.dylib"):
            subprocess.run(["install_name_tool", "-change", dependency, "/usr/lib/libiconv.2.dylib", executable], check=True)
    subprocess.run(["codesign", "--force", "--sign", "-", destination], check=True)
    subprocess.run(["codesign", "--verify", "--strict", destination], check=True)


def verify_linux_bundle(destination):
    executable = destination / "app"
    # Copying a Nix-built GUI alone leaves the ELF interpreter and WebKit stack in the
    # builder's store. Build distribution archives on the native target distribution.
    for option in ("--print-interpreter", "--print-rpath", "--print-needed"):
        linked = subprocess.check_output(["patchelf", option, executable], text=True)
        if "/nix/store/" in linked:
            sys.exit("Leo links to this machine's Nix store. Run 'just bundle-native' with the target distribution's toolchain.")
    dependencies = subprocess.run(["ldd", executable], check=True, text=True, capture_output=True)
    if "not found" in dependencies.stdout or "/nix/store/" in dependencies.stdout:
        sys.exit("The release needs host libraries. Check 'ldd app' on the target distribution before packaging.")


def bundle(runtime):
    mac = platform.system() == "Darwin"
    platform_dir = "macos" if mac else "linux"
    build = TARGET / "dx" / "app" / "release" / platform_dir
    source = next(build.glob("*.app"), None) if mac else build / "app"
    if source is None or not source.is_dir():
        sys.exit(f"Build Leo first with dx build -p app --desktop --release (expected {build})")
    archive = TARGET / f"Leo-{platform_dir}-{platform.machine()}.tar.gz"
    with tempfile.TemporaryDirectory(dir=TARGET) as temporary:
        destination = Path(temporary) / ("Leo.app" if mac else "Leo")
        shutil.copytree(source, destination, symlinks=True)
        resources = destination / "Contents" / "Resources" if mac else destination
        shutil.copytree(runtime, resources / "leo-runtime", symlinks=True)
        if mac:
            sign_macos_bundle(destination)
        else:
            verify_linux_bundle(destination)
        output = Path(temporary) / archive.name
        with tarfile.open(output, "w:gz") as tar:
            tar.add(destination, arcname=destination.name)
        output.replace(archive)
    print(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", action="store_true", help="package the Dioxus release build")
    args = parser.parse_args()
    runtime = stage_runtime()
    if args.bundle:
        bundle(runtime)
    else:
        print(runtime)
