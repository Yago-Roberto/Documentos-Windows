# Documentos para Windows

Leitor, editor e conversor de PDF para Windows, sem instalação e sem internet. É a versão para PC do
[Documentos](https://github.com/Yago-Roberto/Documentos), do Android, e cuida do PDF e dos arquivos que o Office e o AutoCAD
não abrem.

**Situação:** versão 0.1.1. Lê e edita: abas, busca, comentários, formas, medidas com escala, páginas, assinatura, formulários, tarja e impressão.
As ferramentas criam, juntam, dividem, organizam, comparam e comprimem PDFs, reconhecem texto, põem marca-d'água, cabeçalho e
senha, limpam dados ocultos e renomeiam em lote, e o conversor troca o formato de vários arquivos de uma vez. O que o programa faz
está no [desenho](docs/superpowers/specs/2026-12-30-documentos-windows-design.md) e nas
[ferramentas novas](docs/superpowers/specs/2026-12-31-ferramentas-novas-design.md).

## Baixar

Na página da [última versão](https://github.com/Yago-Roberto/Documentos-Windows/releases/latest), baixe o instalador, que
instala só para o seu usuário, sem pedir administrador, ou o zip portátil, uma pasta para extrair e abrir sem instalar.
Precisa do Windows 10 ou 11 de 64 bits. O Windows avisa que o programa não tem assinatura digital: clique em
"Mais informações" e em "Executar assim mesmo".

## Compilar

Precisa do Rust, do Python 3 e do LLVM (libclang). No Windows, também do Visual Studio com as ferramentas de C++.

```sh
./scripts/motores.sh          # modelos do OCR e ONNX Runtime, com SHA-256 conferido (no Windows, pelo Git Bash)
cargo test --release          # núcleo
cargo build --release -p documentos --features gui   # janela
```

O programa procura a pasta `motores` ao lado do executável.

## Estrutura

- `nucleo/`: tudo que não tem tela. `editor.rs`, `tarja.rs` e `ferramentas.rs` mudam PDFs; `comparar.rs` acha o que mudou entre
  dois; `escrita.rs` põe marca-d'água, cabeçalho e números; `conversor.rs` converte, com os
  formatos em `conv/`; `ocr.rs` e `reconhecer.rs` leem texto em digitalizações e fotos; `gravar.rs` protege os arquivos.
- `app/`: a janela, em FLTK. `janela.rs` guarda o estado e as ações, `pintura.rs` desenha as telas, `motor.rs` é a thread de
  cada documento, `bancada.rs` faz o trabalho das ferramentas e do conversor, `oficina.rs` desenha as telas deles e `guardado.rs` cuida dos recentes e das preferências.

Com `DOCUMENTOS_AUTOTESTE=1` o programa usa a si mesmo: clica, digita, salva e confere os arquivos. `DOCUMENTOS_FOTOS` diz em
que pasta guardar as fotos da janela.

O comportamento foi copiado do Documentos para Android no commit `d9c09de`.

## Licença

Copyright (C) 2026 Yago Roberto Reis Costa. O código deste repositório está sob a GNU GPL versão 3 ou posterior; ver
[`LICENSE`](LICENSE).

O programa inclui o MuPDF, a ligação dele para Rust (`mupdf`) e o decodificador `heic`, que são AGPL-3.0. Quem distribui o
programa, modificado ou não, precisa oferecer o código-fonte completo.
