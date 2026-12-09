"""Run geometry or detached hopper insertion through the pinned vanilla JARs."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZipFile


SOURCE = Path(__file__).resolve().parent
DEVELOPMENT = SOURCE.parent.parent
REFERENCES = DEVELOPMENT.parent / "references"
ECJ_SHA256 = "01f5a92ac19bb2b3bf85e295a68f2c73c264369109158b566ce9b490af982948"
ECJ_URL = "https://repo.maven.apache.org/maven2/org/eclipse/jdt/ecj/3.39.0/ecj-3.39.0.jar"


def digest(path, algorithm):
    with path.open("rb") as source:
        return hashlib.file_digest(source, algorithm).hexdigest()


def java(target, major, explicit):
    if explicit:
        return explicit.resolve(strict=True)
    candidates = list((target / f"reference-java-{major}/extracted").glob("*/bin/java.exe"))
    if len(candidates) != 1:
        raise ValueError(f"Supply --java{major} with the verified Java {major} executable")
    return candidates[0]


def official_server(version):
    directory = REFERENCES / f"minecraft-{version}"
    metadata = json.loads((directory / f"{version}.json").read_text(encoding="utf-8"))
    expected = metadata["downloads"]["server"]
    server = directory / "server.jar"
    if server.stat().st_size != expected["size"] or digest(server, "sha1") != expected["sha1"]:
        raise ValueError(f"{version} server.jar disagrees with its Mojang version metadata")
    return server, expected["sha1"]


def vanilla_263_classpath(server, work):
    with ZipFile(server) as bundle:
        folders = (("versions", work), ("libraries", work / "libraries"))
        for name, destination in folders:
            destination.mkdir(exist_ok=True)
            entries = bundle.read(f"META-INF/{name}.list").decode("utf-8").splitlines()
            for entry in entries:
                sha256, entry_id, relative = entry.split("\t")
                data = bundle.read(f"META-INF/{name}/{relative}")
                if hashlib.sha256(data).hexdigest() != sha256:
                    raise ValueError(f"Bundled file failed the SHA-256 check: {entry_id}")
                with (destination / PurePosixPath(relative).name).open("xb") as output:
                    output.write(data)
    return [work / "server-26.3.jar", work / "libraries/*"]


def run(arguments, work):
    result = subprocess.run(
        list(map(str, arguments)), cwd=work, text=True, encoding="utf-8",
        capture_output=True, timeout=30,
    )
    if result.returncode:
        raise RuntimeError(f"Java exited {result.returncode}\n{result.stdout}{result.stderr}")
    return result.stdout.strip()


def expected(result):
    collision = result["collision"]
    return (
        result["block_position"] == [-1, 15, 16]
        and math.isclose(collision["stopped_center_x"], 4.72, rel_tol=0, abs_tol=1e-9)
        and collision["touching_intersects"] is False
        and collision["overlapping_intersects"] is True
        and result["ray_face"] == "SOUTH"
    )


def expected_hopper(result):
    return (
        result["empty"]["moved"] == 1
        and result["empty"]["remaining"] == 0
        and result["one_open"]["moved"] == 1
        and result["one_open"]["remaining"] == 0
        and result["full"]["moved"] == 0
        and result["full"]["remaining"] == 1
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--java8", type=Path, help="Java 8 executable")
    parser.add_argument("--java25", type=Path, help="Java 25 executable")
    parser.add_argument("--ecj", type=Path, help=f"ECJ 3.39.0 JAR from {ECJ_URL}")
    parser.add_argument("--suite", choices=["geometry", "hopper"], default="geometry")
    args = parser.parse_args()
    target = DEVELOPMENT / "target"
    target.mkdir(exist_ok=True)
    target = target.resolve(strict=True)
    if target.parent != DEVELOPMENT:
        raise ValueError("The temporary reference work area must be inside development/target")
    java8 = java(target, 8, args.java8)
    java25 = java(target, 25, args.java25)
    ecj = (args.ecj or (target / "vanilla-reference-ecj-3.39.0.jar")).resolve()
    if not ecj.is_file() or digest(ecj, "sha256") != ECJ_SHA256:
        raise ValueError(f"Supply the verified ECJ 3.39.0 JAR with --ecj. Source: {ECJ_URL}")
    java8_home = java8.parent.parent
    stdlib = java8_home / "lib/rt.jar"
    if not stdlib.is_file():
        stdlib = java8_home / "jre/lib/rt.jar"
    server1122, sha1122 = official_server("1.12.2")
    server263, sha263 = official_server("26.3")

    work = Path(tempfile.mkdtemp(dir=target, prefix="vanilla-reference-")).resolve(strict=True)
    if work.parent != target:
        raise ValueError("The temporary reference directory resolved outside development/target")
    try:
        probe, matches = (
            ("HopperProbe", expected_hopper) if args.suite == "hopper"
            else ("GeometryProbe", expected)
        )
        run([
            java25, "-jar", ecj, "-1.8", "-proc:none", "-encoding", "UTF-8",
            "-bootclasspath", stdlib, "-d", work, SOURCE / f"{probe}.java",
        ], work)
        cases = [
            ("1.12.2", java8, [server1122], sha1122),
            ("26.3", java25, vanilla_263_classpath(server263, work), sha263),
        ]
        report = {}
        for version, runtime, dependencies, sha1 in cases:
            classpath = os.pathsep.join(map(str, [work, *dependencies]))
            output = run([runtime, "-cp", classpath, probe, version], work)
            observed = json.loads(output.splitlines()[-1])
            report[version] = {"server_sha1": sha1, "observed": observed, "matches_fixture": matches(observed)}
        print(json.dumps(report, indent=2))
        return 0 if all(case["matches_fixture"] for case in report.values()) else 1
    finally:
        shutil.rmtree(work)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
