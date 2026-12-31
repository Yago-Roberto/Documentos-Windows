# Interface em Fluent Design: plano

**Objetivo:** todas as telas do Documentos para Windows em Fluent Design, com Mica, cor de destaque do Windows, escolha do tema,
ícones oficiais e ícone de programa novo.

**Desenho:** `docs/superpowers/specs/2026-12-31-interface-fluent-design.md`, aprovado em 31/12/2026. Ele tem as cores, as medidas e
o que não pode acontecer. O concept, com o endereço nele, manda na aparência.

**Arquitetura:** a janela continua desenhada pelo programa em cima do FLTK. `aparencia.rs` guarda as contas de cor e de
transparência, sem depender da janela, para os testes rodarem sem o FLTK. `win.rs` conversa com o Windows: moldura, Mica e destaque.
`pintura.rs` e `oficina.rs` desenham; as telas mudam de medida e de controle, mas as ações (`Acao`) continuam as mesmas.

**Execução:** direta, nesta sessão, uma tarefa e um commit de cada vez.

## Regras
- Tudo em português. Nenhum botão sem função. Texto com contraste de 4,5:1 ou mais.
- O `nucleo` não muda. Nenhuma dependência nova. Nada usa a rede, nem ao compilar.
- `cargo test --release --locked` passa em cada commit, e o autoteste passa no Windows.
- O GitHub Actions passa a rodar também nos branches `claude/**`: sem isso, a janela não é provada no Windows antes do merge.

## Atenção na revisão
Casos que o desenho não cita e que mais incomodariam quem usa. Cada um tem o teste na tarefa indicada.
1. Abrir e fechar o programa várias vezes: a janela não pode crescer a cada vez por causa da moldura (tarefa 1).
2. Muitas abas abertas: os botões da janela e um pedaço livre para arrastar continuam lá (tarefa 1).
3. Nome de arquivo muito longo: não passa por cima do ponto de mudança nem do botão de fechar (tarefa 1).
4. Ligar uma ferramenta no meio de um documento longo: a página fica parada (tarefa 4).
5. `preferencias.txt` da versão 0.1.1, sem as chaves novas: abre com o padrão e conserva as outras escolhas (tarefa 2).

## Tarefas

### 1. Moldura própria e Mica
**Arquivos:** cria `app/src/aparencia.rs` e `scripts/fotografar-janela.ps1`; muda `app/src/{guardado,win,janela,pintura,autoteste}.rs` e
`.github/workflows/ci.yml`.

**Oferece:**
- `aparencia::vidro(px: &mut [u8], larg: i32, opacas: &[[i32; 4]], raio: f32, fundo: u32)`, igual ao do FCE.
- `win::assumir_moldura(janela, w: i32, h: i32) -> bool`: tira a barra do Windows e deixa a área do programa com `w` por `h`.
- `win::zonas(janela, barra: i32, livres: Vec<[i32; 4]>, maximizar: [i32; 4])`: o que na barra é botão, em pontos reais; o resto arrasta.
- `win::vestir(janela, escuro: bool, mica: bool, fundo: u32) -> bool` e `win::passar_vidro(dc, w, h, opacas, raio, fundo)`.
- `win::botao(janela, Botao)`, com `Botao::{Minimizar, Maximizar, Fechar}`, e as ações `Acao::Janela(Botao)`.

- [ ] Testes do FCE para `vidro`: o desenho se conserva e passar duas vezes não muda nada. Ver falhar, trazer a função, ver passar.
- [ ] `win.rs`: a janela troca de procedimento (`SetWindowLongPtrW`) e responde `WM_NCCALCSIZE`, `WM_NCHITTEST`, e os cliques em
  `HTMAXBUTTON`. O resto segue para o FLTK.
- [ ] Barra de 40 com ícone, abas, abrir e os três botões. Sem a moldura própria, os três botões não aparecem.
- [ ] Autoteste no Windows: perguntar `WM_NCHITTEST` à janela no espaço livre (`HTCAPTION`), numa aba (`HTCLIENT`), na borda (`HTTOP`,
  `HTLEFT`) e no botão (`HTMAXBUTTON`); maximizar e restaurar; conferir que maximizada ela cabe na área útil; abrir doze abas e conferir que
  sobram 40 livres; conferir que o tamanho guardado é o pedido.
- [ ] Script que fotografa a tela, e o passo dele no GitHub Actions, com Mica nos dois temas. Olhar as fotos.

### 2. Tema, destaque, letras e ícones
**Arquivos:** muda `app/src/{aparencia,guardado,tela,icones,janela}.rs` e `scripts/licencas.py`; cria `app/icones/*.svg` e `app/icones/LICENSE`.

**Oferece:**
- `guardado::Preferencias` com `tema: Escolha` (`Sistema`, `Claro`, `Escuro`), `mica: Option<bool>` e `destaque: bool`.
  No arquivo: `tema=claro|escuro|sistema`, `mica=sim|nao` (ausente sem escolha) e `destaque=windows|framboesa`.
- `aparencia::destaque(tons: Option<[u32; 7]>, escuro: bool, cartao: u32) -> (u32, u32)`: a cor e a letra em cima dela.
- `tela::Tema` com os campos da tabela do desenho, e `Tela::icone(Icone, cx, cy, lado, cor)` mais `Tela::icone_cheio`.

- [ ] Testes: as três preferências vão e voltam; valor estragado e arquivo da 0.1.1 dão o padrão; contraste do destaque com azul,
  amarelo e preto; contraste de texto e de texto secundário em cada fundo da tabela, nos dois temas.
- [ ] Implementar. `conferir_monitor` compara tema e destaque com os do Windows.
- [ ] Ícones: um teste confere que todo `Icone` tem um SVG com caminho dentro. O da tarja é nosso.
- [ ] `licencas.py` inclui o `LICENSE` dos ícones.

### 3. Menu lateral, Recentes e Configurações
**Arquivos:** muda `app/src/{pintura,janela,autoteste}.rs`. `Lugar::Sobre` vira `Lugar::Configuracoes`.

- [ ] Menu de 220 ou 48, com marcador e ícone preenchido no item atual.
- [ ] Recentes em tabela, com filtros sublinhados e ícone por tipo.
- [ ] Configurações com as ações `Acao::EscolherTema`, `Acao::Tema(Escolha)`, `Acao::Mica` e `Acao::Destaque`. Gravam na hora.
- [ ] Autoteste: trocar o tema e o destaque pelos controles, conferir a cor de um ponto do fundo e do botão, e o arquivo gravado.

### 4. Documento
**Arquivos:** muda `app/src/{pintura,janela,aba,autoteste}.rs`.

- [ ] Barra de comandos de 48, linha de opções de 44 só com ferramenta ou assinatura, barra de status de 32.
- [ ] `aparencia::do_zoom(z: f32) -> f32` e `para_zoom(k: f32) -> f32`: posição de 0 a 1 no controle. Testes: 25% é 0, 100% é 0,5, 400% é
  1, fora disso encosta na ponta, e a ida e a volta dão o mesmo valor.
- [ ] A página fica parada quando a linha de opções aparece ou some. Autoteste: no meio do documento, o alto da página na tela é o mesmo
  antes e depois.
- [ ] Pesquisa suspensa, painéis de miniaturas e sumário, leitor de texto, senha e erro.

### 5. Ferramentas, Conversor, menus e diálogos
**Arquivos:** muda `app/src/{oficina,bancada,pintura,janela,autoteste}.rs`.

- [ ] Cartões em três, duas ou uma coluna. Listas de 48, opções em cartões, formatos em três colunas.
- [ ] Tirar o cartaz e a prévia: `Bancada::previa`, `bancada::previa`, `Novidade::Previa` e o que os usa.
- [ ] Menus com ícone e atalho; diálogos com botões iguais e o principal à esquerda; "Não salvar". Enter continua no principal.
- [ ] Janela de 720 por 480: nada fica fora do alcance. Fotos a 100% e a 150%.

### 6. Ícone do programa
**Arquivos:** troca `app/documentos.ico` e `app/documentos.png`; cria `app/documentos.svg`.

- [ ] Gerar do SVG os nove tamanhos e conferir cada um com os olhos nos dois fundos.

### 7. Prova final
- [ ] GitHub Actions verde no Linux e no Windows. Comparar as fotos com o concept nos dois temas.
- [ ] Revisar o branch inteiro. Atualizar o LEIA-ME no que mudou.
