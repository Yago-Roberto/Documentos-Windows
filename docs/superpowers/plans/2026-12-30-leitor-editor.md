# Leitor e editor: plano da etapa 3

**Objetivo:** a janela do Documentos para Windows, com Recentes, abas, leitor e editor de PDF.

**Desenho:** `docs/superpowers/specs/2026-12-30-documentos-windows-design.md` e o concept das telas, aprovado em 30/12/2026.

**Arquitetura:** a janela é uma tela só, desenhada pelo programa a cada mudança; cada desenho anota as áreas de clique e a
ação de cada uma. Os campos de digitar são do FLTK. Cada documento aberto tem uma thread própria com o MuPDF: a janela manda
pedidos e recebe respostas, e nunca espera um desenho. Só o desenho mais recente que a janela quer é feito.

## Regras
- Tudo em português; mensagens dizem o que aconteceu e o que fazer.
- Nada usa a rede. Uma cópia do programa fala com a outra por arquivos em `%LOCALAPPDATA%\Documentos`.
- O tamanho da tela segue a escala do Windows; as imagens são desenhadas nos pontos reais do monitor.
- Ferramentas e Conversor só aparecem no menu na etapa 4: botão sem função não entra.

## Tarefas

### 1. O que falta no `nucleo`
`leitor.rs`: `abrir(caminho, senha) -> Aberto`, `tipo(nome, começo) -> Tipo`, `recorte(documento, página, escala, área)`,
`links(documento, página)`. `editor.rs`: `campos`, `caixa_da_anotacao`, `tarjado(áreas, destino)`. `assinatura.rs`: `de_tracos`.
- [x] Teste: cada formato do leitor abre; o arquivo não fica preso; o recorte é igual ao pedaço da página inteira.
- [x] Teste: `tarjado` grava outro arquivo sem o texto e o documento aberto não muda.

### 2. Base da janela
`app/src`: `win.rs` (tema, barra de título, abrir em outro programa), `guardado.rs` (recentes, preferências, assinatura, janela
única), `icones.rs`, `tela.rs` (cores, cantos redondos, texto, ícones), `motor.rs` (a thread do documento).
- [x] Teste: recentes sobrevivem a um arquivo estragado; o segundo programa entrega os arquivos ao primeiro.

### 3. Recentes, abas e leitor
- [x] Recentes com busca e filtro por tipo; soltar arquivo; Sobre.
- [x] Páginas, miniaturas, sumário, busca, ir para página, duas páginas, modo noturno, senha, zoom, seleção e links.
- [x] Leitor de texto; aviso para Office, DWG e DXF.

### 4. Editor
- [x] Marcar, caneta, texto, apagar, desfazer e refazer, formulário, assinatura e tarja.
- [x] Salvar, salvar como, arquivo mudado no disco, arquivo preso e fechar com mudanças.
- [x] Imprimir.

### 5. Prova
- [x] `DOCUMENTOS_AUTOTESTE=1` percorre as telas do executável pronto com cliques e teclas, confere o arquivo salvo e guarda
  fotos da janela, que o GitHub Actions publica como resultado.
- [ ] GitHub Actions verde no Linux e no Windows.

## Onde é mais fácil errar
- Fechar com mudanças em várias abas: pergunta uma por uma, e Cancelar para tudo.
- Prancha A0 com zoom alto: não pode estourar a memória nem travar a janela.
- Arquivo apagado ou movido depois de entrar nos recentes: avisa e oferece tirar da lista.
- Monitores com escalas diferentes.
