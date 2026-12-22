"""Use the same signed apps for the scroll and timing tests."""
import gzip
import json
import os
from visit import HERE, read, tree, unpack_sealed

ID = "org.example.presscost"


def open_build(packages):
    apps, inputs = {}, {}
    for side, package in packages.items():
        source = HERE / side
        assert tree(source) == package["sha"], side
        assert json.loads((source / "fresh.json").read_bytes())["tree"] == packages["before"]["product"][1]
        sdk = gzip.decompress((source / "tools/sdk.stdout.gz").read_bytes()).decode().split()
        assert sdk == package["product"], side
        assert json.loads((source / "unverified.json").read_bytes()) == []
        for folder, case in (("presses", "plain"), ("windowed", "windowed")):
            name = side + "-" + case
            receipt = source / folder / "receipt.json"
            seal = json.loads(receipt.read_bytes())
            assert seal["sdk"] == package["product"] and seal["platform"] == "simulator"
            assert inputs.setdefault(case, seal["inputs"]) == seal["inputs"]

            path = HERE / ("signed-" + name)
            path.mkdir()
            os.link(receipt, path / "sealed.json")
            os.link(source / folder / "app.tar.gz", path / "app.tar.gz")
            apps[name] = unpack_sealed(path, path, ID)
            read("codesign", "--verify", "--strict", apps[name])
    return apps
