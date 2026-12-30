# Prova dos motores: plano da etapa 1

**Objetivo:** mostrar, no Windows, que MuPDF, OCR, fotos HEIC e a janela FLTK funcionam no mesmo executável.

**Desenho:** `docs/superpowers/specs/2026-12-30-documentos-windows-design.md`. As etapas 2 a 5 ganham plano próprio depois desta,
porque dependem do resultado.

**Execução:** direto no `main`, uma tarefa por vez, com os testes rodando no Linux e no Windows pelo GitHub Actions.

## Restrições

- Windows 10 e 11 de 64 bits (`x86_64-pc-windows-msvc`), com o runtime do C ligado ao executável.
- Sem rede no programa. Telemetria do ONNX Runtime desligada.
- Código, comentários e mensagens em português. Licença GPL-3.0-or-later.

## Atenção especial

- Caminho com acento e espaço: abrir e salvar precisa funcionar.
- PDF com senha: abrir sem ela dá uma mensagem clara, e não uma falha.
- Arquivo danificado: vira erro, sem derrubar o programa.
- Tabela em HTML: o texto de cada célula aparece no PDF, sem sobrepor a vizinha.
- Folha escaneada deitada ou de ponta-cabeça: o OCR lê do mesmo jeito.

## Tarefa 1: PDF

Arquivos: `nucleo/src/pdf.rs`, `nucleo/tests/pdf.rs`.

- [x] `abrir(&Path) -> Result<Document, Erro>`, com `Erro::Senha` e `Erro::Danificado`.
- [x] `desenhar(&Document, pagina, escala) -> Result<Imagem, Erro>`, com `Imagem { w, h, rgb }`.
- [x] `html_para_pdf(html, saida, deitada) -> Result<(), Erro>`.
- [x] Testes: abrir num caminho com acento; marcar, escrever, salvar e reabrir; desfazer; tarja sem o texto no arquivo salvo;
      senha AES-256; arquivo danificado; tabela em HTML.

## Tarefa 2: Fotos

Arquivos: `nucleo/src/foto.rs`, `nucleo/tests/foto.rs`, amostras pequenas em `nucleo/tests/amostras/`.

- [x] `ler_heif(&[u8]) -> Result<Imagem, Erro>` para HEIC e AVIF.
- [x] Testes: as cores dos quatro cantos de uma amostra de cada formato.

## Tarefa 3: OCR

Arquivos: `nucleo/src/ocr.rs`, `nucleo/tests/ocr.rs`, `scripts/motores.sh`.

- [x] `Ocr::novo(biblioteca, detector, leitor)` e `Ocr::ler(&Imagem) -> PaginaOcr`, com o mesmo método do Android.
- [x] Testes: página desenhada pelo MuPDF lida em pé, deitada e de ponta-cabeça.

## Tarefa 4: Janela e Windows

Arquivos: `app/src/main.rs`, `.github/workflows/ci.yml`.

- [x] Janela que mostra a primeira página de um arquivo, com autoteste (`DOCUMENTOS_AUTOTESTE=1`).
- [x] GitHub Actions em Windows: compilar, rodar os testes, rodar o autoteste e confirmar que o `.exe` não pede o Visual C++.

**Pronto quando** as quatro tarefas passam no Windows. Se o MuPDF falhar, o trabalho para e o desenho é revisto.
