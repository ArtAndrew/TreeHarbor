#!/usr/bin/env python3
"""Reproduce the 13-batch comparisons from raw preparation reports."""
import json
from pathlib import Path
from statistics import median
import sys


def rows(path):
    report = json.loads(path.read_text())
    revisions = report["wave_revisions"]
    parent, child = revisions[0], revisions[6]
    systems = ["treeharbor", "git-worktree"]
    assert parent != child and revisions == [parent] * 6 + [child] * 6 + [parent]
    fixtures = {
        ("d2784632f690f8e2a226f0f4e084f7bd9f44bcc1", "43c4be83b4145f8d1dee7fbd1b6f195162d5162f"): 8195,
        ("d170e13a3236e025dbddb0c6deed8d708a02e0e1", "20fa5ec3442c44c94100816867fb5dc394a91868"): 1414,
    }
    assert report["tracked_files"] == fixtures[parent, child] and report["git_import_layout"] == "packed-v4"
    assert report["git_checkout_workers"] == 2 and report["concurrency"] == 4
    expected = {(s, w, lane) for s in systems for w in range(13) for lane in range(4)}
    observations = report["observations"]
    assert len(observations) == 104 and expected == {(o["system"], o["wave"], o["lane"]) for o in observations}
    assert all(o["verified_bytes_modes_paths"] and o["source_revision"] == revisions[o["wave"]] for o in observations)
    assert all(o["verified_git_head_and_history"] for o in observations if o["system"] == "git-worktree")
    assert len(report["batches"]) == 26

    for system in systems:
        batches = sorted((b for b in report["batches"] if b["system"] == system), key=lambda b: b["wave"])
        assert [b["wave"] for b in batches] == list(range(13))
        assert [b["source_revision"] for b in batches] == revisions
        assert [b["wave"] for b in batches if b["first_batch_for_revision"]] == [0, 6]
        wave = [b["all_first_reads_seconds"] for b in batches]
        setup = report["setup"]["git_mirror_seconds"]
        child_setup = 0
        parent_capture = parent_import = 0
        if system == "treeharbor":
            imports = report["revision_imports"]
            parent_capture = imports[parent]["git_capture_seconds"]
            parent_import = imports[parent]["native_import_seconds"]
            setup += report["setup"]["git_bundle_seconds"] + parent_capture + parent_import
            child_setup = imports[child]["git_capture_seconds"] + imports[child]["native_import_seconds"]
        repeat = median(b["all_first_reads_seconds"] for b in batches if not b["first_batch_for_revision"])
        yield (system, parent_capture, parent_import, setup + wave[0], child_setup + wave[6],
               repeat, setup + child_setup + sum(wave))


def main(args):
    print("Elapsed seconds until all four tasks read a file, across two pinned source revisions.\n")
    print("| Run | System | Parent Git conversion | Parent admission | First batch + setup | Child first + setup | Median repeat | Total, 13 batches + setup |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for arg in args:
        path = Path(arg)
        for system, capture, admission, *timings in rows(path):
            stages = [f"{sec:.3f}" for sec in (capture, admission)] if system == "treeharbor" else ["—", "—"]
            print("| " + " | ".join([path.stem, system, *stages, *(f"{sec:.3f}" for sec in timings)]) + " |")
    print("\nGit includes its worktree metadata. TreeHarbor uses file-only workspaces. "
          "Filesystem caches are uncontrolled. Raw reports record cleanup separately. "
          "These timings end before agent execution, CI and pull request publication.")


if __name__ == "__main__":
    main(sys.argv[1:])
