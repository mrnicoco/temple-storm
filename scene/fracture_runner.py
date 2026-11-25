import sys, os, json, traceback
args = sys.argv[sys.argv.index("--") + 1:]
REPO, OUTS, PROG = args[0], args[1].split(","), args[2]
sys.path.insert(0, os.path.join(REPO, "scene"))
try:
    import fracture
    fracture.run(list("ABCDE"), OUTS, PROG)
except Exception:
    tmp = PROG + ".tmp"; json.dump({"stage": "error", "trace": traceback.format_exc()[-1500:]}, open(tmp, "w")); os.replace(tmp, PROG)
