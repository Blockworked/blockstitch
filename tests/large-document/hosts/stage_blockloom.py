"""Stage the source editor with the host's existing native GameView fixture."""
import json
from pathlib import Path
import shutil
import sys

shared, host, imports = map(Path, sys.argv[1:])
modules = imports / "com" / "blockworked"
shared_module = modules / "Blockstitch"
shared_manifest = json.loads((shared / "qml" / "module.json").read_text())
shutil.copytree(shared / "qml" / shared_manifest["dir"], shared_module)
singletons = set(shared_manifest["singletons"])
entries = [f"module {shared_manifest['uri']}"]
for file in shared_manifest["files"]:
    prefix = "singleton " if file in singletons else ""
    entries.append(f"{prefix}{Path(file).stem} {shared_manifest['version']} {file}")
(shared_module / "qmldir").write_text("\n".join(entries) + "\n")

host_module = modules / "Blockloom"
qt = host / "blockloom-qt"
shutil.copytree(qt / "qml", host_module)
shutil.copyfile(qt / "tests/qml/fixtures/Blockloom/GameView.qml", host_module / "GameView.qml")
entries = ["module com.blockworked.Blockloom"]
for file in sorted(host_module.glob("*.qml")):
    prefix = "singleton " if file.read_text().startswith("pragma Singleton") else ""
    entries.append(f"{prefix}{file.stem} 1.0 {file.name}")
(host_module / "qmldir").write_text("\n".join(entries) + "\n")
