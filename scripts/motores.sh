#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa para motores/ o que não fica no repositório, conferindo o SHA-256 de cada arquivo:
# os modelos PP-OCRv6 (Apache-2.0), do pacote rapidocr, e a biblioteca ONNX Runtime da Microsoft (MIT).
# Funciona no Linux e no Git Bash do Windows.
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DESTINO="$RAIZ/motores"
ORT="1.32.0"
RAPIDOCR="3.10.1"
DET_SHA="090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f"
REC_SHA="6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884"
case "$(uname -s)" in
  Linux) LIB="libonnxruntime.so"; PLAT="manylinux_2_28_x86_64"; LIB_SHA="6c1585d1bbf45b0712ea4a21b705c5fcb4ba04ff2e30f1fbf81a49faf658638f" ;;
  MINGW*|MSYS*) LIB="onnxruntime.dll"; PLAT="win_amd64"; LIB_SHA="443c0065fcdba17618ddef05050308f4b471893c5c7da0337d6957c9073ad8a7" ;;
  *) echo "Sistema sem suporte: $(uname -s)"; exit 1 ;;
esac
PY="$(command -v python3 || command -v python)"
confere() { [ -s "$1" ] && echo "$2 *$1" | sha256sum -c --status; }
if confere "$DESTINO/deteccao.onnx" "$DET_SHA" && confere "$DESTINO/leitura.onnx" "$REC_SHA" && confere "$DESTINO/$LIB" "$LIB_SHA"; then
  echo "Os motores já estão aqui"; exit 0
fi
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
mkdir -p "$DESTINO"
"$PY" -m pip download -q --no-deps --only-binary=:all: -d "$TMP" "rapidocr==$RAPIDOCR"
"$PY" -m pip download -q --no-deps --only-binary=:all: --python-version 3.12 --platform "$PLAT" -d "$TMP" "onnxruntime==$ORT"
# O bash do GitHub Actions no Windows não tem o unzip, por isso o Python extrai.
# Uso: extrai pacote.whl pasta arquivo... (sem as pastas de dentro do pacote)
extrai() {
  "$PY" -c 'import os, shutil, sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    for nome in sys.argv[3:]:
        with z.open(nome) as de, open(os.path.join(sys.argv[2], os.path.basename(nome)), "wb") as para:
            shutil.copyfileobj(de, para)' "$@"
}
extrai "$TMP"/rapidocr-*.whl "$TMP" "rapidocr/models/PP-OCRv6_det_small.onnx" "rapidocr/models/PP-OCRv6_rec_small.onnx"
if [ "$LIB" = "onnxruntime.dll" ]; then DENTRO="onnxruntime/capi/onnxruntime.dll"; else DENTRO="onnxruntime/capi/libonnxruntime.so.$ORT"; fi
extrai "$TMP"/onnxruntime-*.whl "$TMP" "$DENTRO"
extrai "$TMP"/onnxruntime-*.whl "$DESTINO" "onnxruntime/LICENSE" "onnxruntime/ThirdPartyNotices.txt"
mv "$TMP/PP-OCRv6_det_small.onnx" "$DESTINO/deteccao.onnx"
mv "$TMP/PP-OCRv6_rec_small.onnx" "$DESTINO/leitura.onnx"
mv "$TMP/$(basename "$DENTRO")" "$DESTINO/$LIB"
confere "$DESTINO/deteccao.onnx" "$DET_SHA" || { echo "SHA-256 diferente do esperado: deteccao.onnx"; exit 1; }
confere "$DESTINO/leitura.onnx" "$REC_SHA" || { echo "SHA-256 diferente do esperado: leitura.onnx"; exit 1; }
confere "$DESTINO/$LIB" "$LIB_SHA" || { echo "SHA-256 diferente do esperado: $LIB ($(sha256sum "$DESTINO/$LIB"))"; exit 1; }
ls -l "$DESTINO"
