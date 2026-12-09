"""Generate a CycloneDX 1.6 SBOM from the exact Windows Cargo resolve graph."""
import json
import subprocess
from pathlib import Path

target = "x86_64-pc-windows-gnullvm"
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1",
    "--filter-platform", target,
]))
packages = {package["id"]: package for package in metadata["packages"]}
root = metadata["resolve"]["root"]
nodes = metadata["resolve"]["nodes"]
# Components linked outside Cargo's package graph.
runtime = [
    {"type": "library", "name": "Rust standard library", "version": "1.94.0",
     "bom-ref": "rust-std:1.94.0:x86_64-pc-windows-gnullvm"},
    {"type": "library", "name": "LLVM-MinGW runtime objects", "version": "20261202",
     "bom-ref": "llvm-mingw:20261202:ucrt"},
]


def ref(package_id):
    package = packages[package_id]
    return f'pkg:cargo/{package["name"]}@{package["version"]}'


def component(package, kind):
    result = {
        "type": kind, "name": package["name"], "version": package["version"],
        "bom-ref": ref(package["id"]), "purl": ref(package["id"]),
    }
    if package["license"]:
        result["licenses"] = [{"expression": package["license"]}]
    return result


sbom = {
    "$schema": "https://cyclonedx.org/schema/bom-1.6.schema.json",
    "bomFormat": "CycloneDX",
    "specVersion": "1.6",
    "version": 1,
    "metadata": {"component": component(packages[root], "application")},
    "components": [
        component(packages[node["id"]], "library")
        for node in sorted(nodes, key=lambda node: ref(node["id"]))
        if node["id"] != root
    ] + runtime,
    "dependencies": [
        {
            "ref": ref(node["id"]),
            "dependsOn": sorted(
                list(map(ref, node["dependencies"]))
                + ([part["bom-ref"] for part in runtime] if node["id"] == root else [])
            ),
        }
        for node in sorted(nodes, key=lambda node: ref(node["id"]))
    ] + [{"ref": part["bom-ref"], "dependsOn": []} for part in runtime],
}
Path("dist/sbom.cdx.json").write_text(json.dumps(sbom, indent=2) + "\n", encoding="utf-8")
