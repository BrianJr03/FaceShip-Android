"""Writes the app's third-party notices (Settings, Open source licenses) from pinned sources.

Run by make-notices.sh; see there for the inputs. Output: <out>/index.tsv (one component per line:
kind, name, version, license, notice file; kind is app, native, rust or android) and the notice files it names. Same inputs, same bytes.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

ANDROID_TARGET = "aarch64-linux-android"
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)", re.IGNORECASE)

# Maven groups (or group:artifact) in the release runtime classpath, all published under
# Apache-2.0 (their POMs say so). One not listed here fails the script, so a new library's
# license gets looked at before it ships.
APACHE_GROUPS = (
    "androidx.",
    "com.google.accompanist",
    "com.google.code.findbugs:jsr305",
    "com.google.dagger",
    "com.google.guava",
    "com.squareup.okhttp3",
    "com.squareup.okio",
    "io.coil-kt.coil3",
    "jakarta.inject",
    "javax.inject",
    "org.jetbrains",
    "org.jspecify",
)


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def script_var(path, name):
    match = re.search(rf"^{name}=(\S+)$", read(path), re.MULTILINE)
    if not match:
        sys.exit(f"{path}: no {name}=")
    return match.group(1)


def normalize(text):
    return text.replace("\r\n", "\n").replace("\r", "\n").strip("\n") + "\n"


class Notices:
    def __init__(self, out):
        self.out = out
        self.rows = []
        self.files = {}

    def add(self, kind, name, version, license_name, text, file_name):
        """One component; identical texts share the first file written for them."""
        text = normalize(text)
        digest = hashlib.sha256(text.encode()).hexdigest()
        if digest not in self.files:
            taken = {name for name, _ in self.files.values()}
            stem, ext = os.path.splitext(file_name)
            n = 2
            while file_name in taken:
                file_name = f"{stem}-{n}{ext}"
                n += 1
            self.files[digest] = (file_name, text)
        self.rows.append((kind, name, version, license_name, self.files[digest][0]))

    def write(self):
        os.makedirs(self.out, exist_ok=True)
        keep = {"index.tsv"} | {name for name, _ in self.files.values()}
        for name in os.listdir(self.out):
            if name not in keep:
                os.remove(os.path.join(self.out, name))
        for name, text in self.files.values():
            with open(os.path.join(self.out, name), "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        with open(os.path.join(self.out, "index.tsv"), "w", encoding="utf-8", newline="\n") as f:
            for row in self.rows:
                if any("\t" in field or "\n" in field for field in row):
                    sys.exit(f"tab or newline in {row}")
                f.write("\t".join(row) + "\n")


def shipped_crates(front):
    """Crates linked into libfaceship_front.so: normal dependencies for Android, no proc-macros."""
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", ANDROID_TARGET],
            cwd=front,
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen = set()
    todo = [meta["resolve"]["root"]]
    while todo:
        node = nodes[todo.pop()]
        for dep in node["deps"]:
            if not any(kind["kind"] is None for kind in dep["dep_kinds"]):
                continue
            package = packages[dep["pkg"]]
            if any("proc-macro" in target["kind"] for target in package["targets"]):
                continue
            if dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                todo.append(dep["pkg"])
    crates = [packages[i] for i in seen if packages[i]["source"] is not None]
    return sorted(crates, key=lambda p: (p["name"], p["version"]))


def crate_text(package):
    root = os.path.dirname(package["manifest_path"])
    names = sorted(n for n in os.listdir(root) if LICENSE_FILE.match(n) and os.path.isfile(os.path.join(root, n)))
    if package.get("license_file"):
        names = sorted(set(names) | {package["license_file"]})
    if not names:
        return None
    parts = []
    for name in names:
        parts.append(f"--- {name} ---\n\n{read(os.path.join(root, name)).strip()}\n")
    return "\n".join(parts)


def gradle_artifacts(android):
    tree = subprocess.run(
        ["./gradlew", "-q", ":app:dependencies", "--configuration", "releaseRuntimeClasspath"],
        cwd=android,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    found = set()
    for line in tree.splitlines():
        match = re.search(r"--- ([\w.\-]+):([\w.\-]+)(?::([^\s:]+))?(?: -> (\S+))?", line)
        # (c) marks a version constraint, not a library on the classpath.
        if not match or line.endswith("(c)"):
            continue
        group, artifact, declared, resolved = match.groups()
        version = resolved or declared
        # BOMs only pin versions; nothing of theirs is in the APK.
        if version is None or artifact.endswith("-bom"):
            continue
        found.add((group, artifact, version))
    return sorted(found)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--android", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--texts", required=True, help="committed license texts (Apache-2.0, Nunito)")
    args = parser.parse_args()
    android = args.android
    notices = Notices(args.out)

    notices.add(
        "app",
        "FaceShip Android", "", "GPL-3.0-or-later", read(os.path.join(android, "..", "LICENSE")), "faceship-GPL-3.0.txt"
    )
    notices.add(
        "native",
        "SDL",
        script_var(os.path.join(android, "fetch-sdl.sh"), "VERSION"),
        "Zlib",
        read(os.path.join(android, "app", "libs", "SDL-LICENSE.txt")),
        "sdl-LICENSE.txt",
    )
    adrenotools = os.path.join(android, "adrenotools", "libadrenotools")
    commit = script_var(os.path.join(android, "build-adrenotools.sh"), "COMMIT")[:12]
    notices.add("native", "libadrenotools", commit, "BSD-2-Clause", read(os.path.join(adrenotools, "LICENSE")), "libadrenotools-LICENSE.txt")
    notices.add(
        "native",
        "liblinkernsbypass",
        "",
        "BSD-2-Clause",
        read(os.path.join(adrenotools, "lib", "linkernsbypass", "LICENSE")),
        "liblinkernsbypass-LICENSE.txt",
    )
    notices.add(
        "native",
        "libarchive",
        script_var(os.path.join(android, "build-libarchive.sh"), "VERSION"),
        "BSD-2-Clause",
        read(os.path.join(android, "libarchive", "out", "android", "COPYING")),
        "libarchive-COPYING.txt",
    )
    notices.add("native", "Nunito", "", "OFL-1.1", read(os.path.join(args.texts, "nunito-OFL.txt")), "nunito-OFL.txt")

    missing = []
    for crate in shipped_crates(os.path.join(android, "front")):
        text = crate_text(crate)
        # A crate published without a license file gets one written by hand in license-texts.
        stand_in = os.path.join(args.texts, f"rust-{crate['name']}.txt")
        if text is None and os.path.isfile(stand_in):
            text = read(stand_in)
        if text is None:
            missing.append(f"{crate['name']} {crate['version']}")
            continue
        notices.add("rust", crate["name"], crate["version"], crate.get("license") or "", text, f"rust-{crate['name']}.txt")
    if missing:
        sys.exit("crates with no license file: " + ", ".join(missing))

    apache = read(os.path.join(args.texts, "apache-2.0.txt"))
    for group, artifact, version in gradle_artifacts(android):
        if not f"{group}:{artifact}".startswith(APACHE_GROUPS):
            sys.exit(f"{group}:{artifact}:{version}: license not checked (add its group to APACHE_GROUPS once it is)")
        notices.add("android", f"{group}:{artifact}", version, "Apache-2.0", apache, "apache-2.0.txt")

    notices.write()


if __name__ == "__main__":
    main()
