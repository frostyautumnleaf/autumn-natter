"""Compiles the Strata engine for the q4_lite model shape (Qwen4-35B-A3B), beside the main one.

An engine is compiled for one shape of model and refuses a model of another. The flags are those
of Strata's own guide for this shape (docs/QWEN4_35B.md); the compiler and the CUDA toolkit are
found by Strata's setup, which is asked nothing and fetches no model.

Usage: strata_build_q4.py <the terminal folder of the Strata sources>
"""

import shutil
import subprocess
import sys

SHAPE = "q4_lite"


def main():
    sys.path.insert(0, sys.argv[1])
    import setup

    gpu = setup.gpu_info()
    if not gpu:
        sys.exit("The q4_lite engine is compiled for NVIDIA cards only")
    archs = sorted({int(x) for x in gpu.get("archs", [gpu["arch"]])})
    archs = setup.local_build_archs(archs, setup.gpus())
    toolkit = 12 if min(archs) < setup.CUDA13_MIN_ARCH else 13
    nvcc, vcvars = setup.install_build_tools({**gpu, "archs": archs, "toolkit": toolkit}, False)
    build = setup.ROOT / ("build-" + SHAPE)
    flags = [
        "-DSTRATA_ENABLE_CUDA=ON",
        "-DSTRATA_NATIVE_EXPERTS=ON",
        "-DSTRATA_BUILD_TESTS=OFF",
        "-DSTRATA_GEOMETRY=" + SHAPE,
        "-DCMAKE_CUDA_ARCHITECTURES=" + ";".join(str(x) for x in archs),
        "-DCMAKE_CUDA_COMPILER=" + str(nvcc),
        *setup.toolkit_root_defs(nvcc),
        *setup.host_compiler_defs(True),
        *setup.engine_defs(archs, toolkit),
    ]
    setup.cmake_build(setup.engine_src(), build, "strata", flags, vcvars, "build-q4.bat")
    out = setup.ROOT / ("engine-" + SHAPE)
    out.mkdir(exist_ok=True)
    shutil.copy2(build / setup.EXE, out / setup.EXE)
    if (build / setup.KQ_LIB).exists():
        shutil.copy2(build / setup.KQ_LIB, out / setup.KQ_LIB)
    said = subprocess.run([str(out / setup.EXE), "--geometry"], capture_output=True, text=True,
                          errors="replace", timeout=120, env=setup.engine_env(out)).stdout
    if SHAPE not in said:
        sys.exit("The engine that was compiled does not say it is for " + SHAPE + ": " + said.strip()[:200])
    # Pictures are read by a program of their own, which every engine has beside it. It does not
    # depend on the shape, so the one compiled with the main engine is taken.
    reader = setup.ROOT / "engine" / setup.VEXE
    if not reader.is_file():
        sys.exit("The picture reader (" + setup.VEXE + ") was not compiled with the main engine")
    shutil.copy2(reader, out / setup.VEXE)
    print("NATTER_SHAPE=" + SHAPE, flush=True)


if __name__ == "__main__":
    main()
