# Documentos para Windows: desenho

Situação: aprovado em 30/12/2026, com Rust, FLTK e pacote portátil.

## Intenção

Levar o Documentos para o PC com Windows, como leitor, editor, conversor e caixa de ferramentas para PDF e para os
arquivos que o Microsoft Office e o AutoCAD não abrem. Quem usa já tem o Office completo e o AutoCAD instalados, então o
app não repete o que eles fazem.

## Objetivos

- Abrir, ler, anotar, preencher, assinar, proteger e imprimir PDF.
- Abrir livros, quadrinhos, XPS, imagens, texto, Markdown, HTML, CSV, JSON e legendas.
- Converter esses formatos entre si e tirar de um PDF um Word ou um Excel editável.
- Oferecer as ferramentas de PDF e o renomear em lote que já existem no Android.
- Funcionar sem internet.

## Fora do escopo

- Scanner, câmera e widgets.
- Abrir ou converter arquivos do Office (DOC, DOCX, XLS, XLSX, PPT, PPTX, RTF, OpenDocument). Gravar DOCX e XLSX continua.
- DWG, DXF e outros desenhos que hoje passam pelo LibreOffice (ODG, VSD, PUB, CDR).
- LibreOffice e LibreDWG, que não entram no pacote.
- Mudar qualquer coisa no repositório do app Android.
- Alterar o texto que já existe dentro de um PDF. O app do Android também não faz isso.
- Atualização automática, loja da Microsoft e versões para Mac ou Linux.

## O que seria um fracasso

- Perder ou estragar um arquivo original.
- Enviar qualquer arquivo ou dado pela rede.
- Ficar com cara de app de celular esticado.

## Caminhos considerados

1. **Repositório próprio em Rust, com janela em FLTK (escolhido).** A biblioteca `mupdf` para Rust é testada no Windows e
   cobre anotações, formulários, tarja e desfazer. O programa sai leve, sem Java, numa pasta portátil, como o FCE. Em troca,
   cerca de 4.000 linhas de Kotlin são reescritas, e uma correção no conversor precisa ser feita nos dois apps.
2. **Repositório próprio em Kotlin com Compose Desktop.** Copiaria o código do Android, mas exige manter a ligação do MuPDF com
   o Java no Windows e leva o Java dentro do pacote.
3. **Um repositório só, com um módulo comum.** Uma correção valeria para os dois apps, mas o projeto Android teria de ser
   reorganizado antes, com risco de quebrar o que já funciona.
4. **App novo em C# com WinUI.** Seria mais nativo, mas também reescreve tudo e não aproveita a experiência do FCE.

## Como a pessoa usa

```
+--------------------------------------------------------------------------+
| Documentos    [ Contrato.pdf  x ] [ Livro.epub  x ]  [+]                  |
+-------------+------------------------------------------------------------+
| Recentes    | Marca-texto  Caneta  Texto  Assinar  Tarjar | Buscar  100%  |
| Ferramentas +---------+--------------------------------------------------+
| Conversor   | [ p. 1 ]|                                                  |
|             | [ p. 2 ]|              página do documento                 |
|             | [ p. 3 ]|                                                  |
|             | [ p. 4 ]|                                                  |
| Sobre       |         |                                    página 2 de 14|
+-------------+---------+--------------------------------------------------+
```

### Janela
- Menu lateral recolhível: Recentes, Ferramentas, Conversor e Sobre.
- Cada documento abre numa aba. Abrir um arquivo que já está aberto leva à aba dele.
- Soltar um arquivo em Recentes ou no leitor abre; soltar no Conversor adiciona à lista; soltar numa ferramenta usa nela.
- Só existe uma janela do app. "Abrir com" no Explorador cria uma aba nela.
- Tema claro ou escuro conforme o Windows, com cores fixas do app (o Windows não tem as cores dinâmicas do Android).

### Leitor
- PDF, XPS, EPUB, MOBI, FB2, CBZ, CBT e imagens no leitor de páginas; texto, Markdown, CSV, JSON, HTML, legendas e código no
  leitor de texto, como no Android.
- Miniaturas, sumário, busca, ir para página, duas páginas, modo noturno, senha e zoom com Ctrl e a roda.
- Mantém os atalhos atuais (Ctrl com C, A, F, G, S, Z, Y, + e -, Page Up, Page Down, Esc) e acrescenta Ctrl+O para abrir,
  Ctrl+P para imprimir, Ctrl+W para fechar a aba e Ctrl+Tab para trocar de aba.
- Arrastar seleciona texto, dois cliques pegam a palavra e três o parágrafo.
- Um arquivo do Office, DWG ou DXF aberto aqui mostra um aviso com o botão "Abrir no programa padrão".

### Editor de PDF
- Marca-texto, caneta, caixa de texto, apagar anotação, desfazer e refazer.
- Assinatura desenhada ou importada de imagem, com o fundo apagado, que se arrasta até o lugar.
- Formulários: texto, caixas, opções e listas.
- Tarja, que apaga de verdade o que fica embaixo.

### Ferramentas
Juntar, dividir, organizar páginas, comprimir, fotos em PDF, reconhecer texto (OCR), assinar, preencher formulário, pôr e
tirar senha, tarjar e renomear em lote.

### Conversor

| De | Para |
|---|---|
| PDF, XPS | Word, Excel, CSV, JPEG, PNG, WebP, SVG, texto, Markdown, HTML, EPUB; e PDF, quando a origem é XPS |
| EPUB, MOBI, FB2, CBZ, CBT | PDF, Word, EPUB, HTML, Markdown, texto, JPEG, PNG |
| Markdown, HTML, texto | PDF, Word, EPUB e entre si |
| CSV, TSV, JSON | Excel, PDF, HTML, Word, Markdown e entre si |
| JPEG, PNG, WebP, GIF, BMP, TIFF, SVG, HEIC, AVIF | PDF, JPEG, PNG, WebP, Word, Excel, texto, Markdown |
| SRT, VTT | entre si, texto, PDF, Word |

ODT, RTF e ODS saem da lista de destinos porque dependem do LibreOffice; o Word e o Excel salvam nesses formatos.

## Regras que não podem quebrar

- Salvar por cima do original só com "Salvar" ou Ctrl+S. A gravação vai primeiro para um arquivo temporário na mesma pasta,
  que substitui o original só depois de completo.
- Tarja, senha, ferramentas e conversor geram sempre um arquivo novo e nunca põem um arquivo por cima de outro.
- Fechar uma aba ou a janela com mudanças pergunta: Salvar, Descartar ou Cancelar.
- Se outro programa está usando o arquivo ou a pasta não aceita gravação, o app avisa e oferece "Salvar como".
- Se o arquivo mudou no disco depois de aberto, o app pergunta antes de salvar por cima.
- Nenhuma parte do app usa a rede. A telemetria do ONNX Runtime fica desligada, como no Android.
- Erro num arquivo de um lote não para os outros; no fim aparece o que falhou e por quê.

## Como é feito

### Partes do projeto
- `nucleo/`: biblioteca em Rust, sem telas: PDF, conversor, OCR, fotos, seleção de texto e renomear.
- `app/`: a janela em FLTK, atrás da opção `gui`, como no FCE.

O README anota de qual commit do Documentos o comportamento foi copiado, para facilitar levar correções de um lado para o outro.
Os testes de unidade do Android são reescritos junto com cada parte e servem de conferência. Licença GPL-3.0-or-later.

### Motores
- **PDF, livros, XPS e quadrinhos:** MuPDF pela biblioteca `mupdf` para Rust, fixada num commit (MuPDF 1.27.2; o Android usa a 1.28.5).
- **OCR:** ONNX Runtime oficial da Microsoft, carregado pela biblioteca `ort`, com os mesmos modelos do Android, baixados por um
  script com SHA-256 conferido.
- **Texto, Markdown, HTML, CSV, JSON e legendas para PDF:** hoje passam por DOCX e LibreOffice. No PC, o `nucleo` grava HTML
  e o MuPDF o diagrama e grava o PDF. Tabela com mais de seis colunas usa a folha deitada. O resultado não será idêntico
  ao do Android.
- **HEIC e AVIF:** biblioteca `heic`, em Rust puro, sem depender de extensão da Microsoft Store.
- **Impressão:** diálogo de impressão do Windows, com as páginas e as anotações desenhadas pelo MuPDF.
- **Dados do app:** recentes e preferências em `%APPDATA%\Documentos`; temporários em `%LOCALAPPDATA%\Documentos`, limpos ao
  abrir.

### Pacote
- Uma pasta em `.zip` para Windows 10 e 11 de 64 bits, sem instalação e sem pedir administrador.
- Um instalador (Inno Setup), só para o usuário e também sem administrador, com atalho no menu Iniciar e remoção pelo Windows.
- Uma opção dentro do app acrescenta e retira o Documentos do "Abrir com" dos formatos que ele lê, só para o usuário.
- Sem certificado de assinatura, o Windows mostra o aviso do SmartScreen na primeira abertura.
- Inclui as licenças dos componentes e o endereço do código-fonte, como pede a AGPL do MuPDF.

## Etapas

1. **Prova dos motores no Windows.** Abrir, desenhar, anotar e salvar um PDF pelo MuPDF; reconhecer uma página com o OCR;
   gerar um PDF a partir de HTML com tabela; abrir uma foto HEIC. Se o MuPDF falhar, o trabalho para e o desenho é revisto.
2. **Montar o `nucleo`.** Reescrever o código aproveitado, com os testes dele passando.
3. **Leitor e editor.**
4. **Ferramentas e conversor.**
5. **Pacote portátil.**

## Como saber que está certo

- Os testes do conversor, do renomear e da seleção, reescritos em Rust, passam no `nucleo`.
- O GitHub Actions compila em Windows, roda os testes e gera o pacote.
- Testes novos para: gravação segura, arquivo bloqueado por outro programa, nomes repetidos, tarja sem texto recuperável,
  senha e cada linha da tabela do conversor.
- Quem usa abre no próprio PC e confere leitura, anotação, impressão e uma conversão para Word.

## Riscos

- A biblioteca do MuPDF vem de um commit, e não de uma versão publicada, porque desfazer ainda não saiu nela.
- A diagramação de tabelas em HTML pelo MuPDF pode ficar pobre. A alternativa é usar o Word instalado para gerar o PDF.
- Caminhos com acento e o C ligado ao executável precisam ser conferidos no Windows com o MuPDF.

## Decisões de quem escreveu, para conferir

- PDF para Word e Excel continua, mesmo sem o motor do Office, porque é código próprio.
- Arquivos do Office não entram no conversor; "Salvar como PDF" fica com o próprio Office.
- Uma janela com abas, em vez de uma janela por documento.
- Só para 64 bits.
- Pontos que ficam para quem constrói: nomes das classes, bibliotecas pequenas e detalhes visuais das telas.
