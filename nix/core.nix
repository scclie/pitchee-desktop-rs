{ lib, stdenv, fetchzip, cmake, onnxruntime }:

stdenv.mkDerivation {
  pname = "pitchee-core";
  version = "0.5.0-cbee33f";

  # this archive has the actual ONNX weights, not Git LFS pointers.
  src = fetchzip {
    url = "https://codeload.github.com/Project-Pitchee/Core/tar.gz/cbee33f53f9730171d191dc377b4db03cec94071";
    extension = "tar.gz";
    hash = "sha256-u4Mtd3hJY0Mw5tlFp4hvTaqbIfH3Kr9Zd+5NTrwd7EY=";
  };

  nativeBuildInputs = [ cmake ];
  buildInputs = [ onnxruntime ];
  patches = [ ./core-shared-tests.patch ];
  cmakeFlags = [
    "-DPITCHEE_BUILD_SHARED=ON"
    "-DPITCHEE_BUILD_CLI=OFF"
    "-DPITCHEE_BUILD_TESTS=ON"
    "-DPITCHEE_ENABLE_ORT=ON"
    "-DPITCHEE_ENABLE_NCNN=OFF"
    "-DPITCHEE_ORT_INCLUDE_DIR=${lib.getDev onnxruntime}/include"
    "-DPITCHEE_ORT_LIBRARY=${lib.getLib onnxruntime}/lib/libonnxruntime.so"
  ];

  # without ORT, upstream silently builds a library that can't run inference.
  postConfigure = ''
    grep -q 'PITCHEE_ENABLE_ORT=1' CMakeFiles/pitchee_core.dir/flags.make
  '';

  doCheck = true;
  checkPhase = ''
    runHook preCheck
    set -o pipefail
    ctest --verbose --output-on-failure | tee ctest.log
    # upstream's model test reports success even if initialization failed.
    # catch that hidden skip rather than shipping a broken package.
    if grep -qi 'skipped' ctest.log; then
      echo "Unexpected upstream model-test skip" >&2
      exit 1
    fi
    runHook postCheck
  '';

  postInstall = ''
    # leave out the unused NCNN weights; keep the manifest and original notices.
    rm "$out"/share/pitchee/models/*.ncnn.*
    mkdir -p "$out/share/doc/pitchee-core"
    cp ../README.md ../docs/ECAPA_FP16_VALIDATION.md "$out/share/doc/pitchee-core/"
    cd "$out/share/pitchee/models"
    sha256sum -c ${./models.sha256}
    for model in *.onnx; do
      if head -c 128 "$model" | grep -q 'version https://git-lfs.github.com/spec'; then
        echo "Git LFS pointer installed instead of model: $model" >&2
        exit 1
      fi
    done
  '';

  meta = {
    description = "Pinned Pitchee Core with ONNX Runtime and offline model weights";
    homepage = "https://github.com/Project-Pitchee/Core";
    license = lib.licenses.gpl3Only;
    platforms = [ "x86_64-linux" ];
  };
}
